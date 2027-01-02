//! The noise pipeline: severity floor, dedup window, rule engine.
//!
//! Stages run in order and each is cheap and inspectable (PLAN.md §2.3).
//! Hard invariant (D-0006): a *learned* rule may never suppress a line whose
//! severity is at or above [`Severity::NOISE_FLOOR`] — noise suppression can
//! not swallow error-and-above evidence, whatever a model proposed.

use std::collections::HashMap;
use std::time::{Duration, Instant};

use regex::Regex;

use crate::model::{LogLine, Severity};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RuleKind {
    Regex,
    Contains,
}

impl RuleKind {
    pub fn as_str(self) -> &'static str {
        match self {
            RuleKind::Regex => "regex",
            RuleKind::Contains => "contains",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RuleStatus {
    Proposed,
    Active,
    Retired,
}

impl RuleStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            RuleStatus::Proposed => "proposed",
            RuleStatus::Active => "active",
            RuleStatus::Retired => "retired",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "proposed" => Some(RuleStatus::Proposed),
            "active" => Some(RuleStatus::Active),
            "retired" => Some(RuleStatus::Retired),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RuleAuthor {
    Builtin,
    Learned,
    Operator,
}

impl RuleAuthor {
    pub fn as_str(self) -> &'static str {
        match self {
            RuleAuthor::Builtin => "builtin",
            RuleAuthor::Learned => "learned",
            RuleAuthor::Operator => "operator",
        }
    }
}

#[derive(Debug, Clone)]
pub struct FilterRule {
    pub id: Option<i64>,
    pub source: Option<String>,
    pub kind: RuleKind,
    pub pattern: String,
    pub compiled: Option<Regex>,
    pub status: RuleStatus,
    pub author: RuleAuthor,
    pub hits: u64,
    pub justification: Option<String>,
}

impl FilterRule {
    /// Compile a rule; invalid regexes are rejected here, never at match time.
    pub fn build(
        source: Option<String>,
        kind: RuleKind,
        pattern: impl Into<String>,
        status: RuleStatus,
        author: RuleAuthor,
        justification: Option<&str>,
    ) -> crate::Result<Self> {
        let pattern = pattern.into();
        let compiled = match kind {
            RuleKind::Regex => Some(
                Regex::new(&pattern)
                    .map_err(|e| crate::Error::Config(format!("invalid regex {pattern:?}: {e}")))?,
            ),
            RuleKind::Contains => None,
        };
        Ok(Self {
            id: None,
            source,
            kind,
            pattern,
            compiled,
            status,
            author,
            hits: 0,
            justification: justification.map(|s| s.to_string()),
        })
    }

    fn matches(&self, line: &LogLine) -> bool {
        if self.status != RuleStatus::Active {
            return false;
        }
        if let Some(src) = &self.source {
            if &line.source != src {
                return false;
            }
        }
        match self.kind {
            RuleKind::Contains => line.raw.contains(&self.pattern),
            RuleKind::Regex => self
                .compiled
                .as_ref()
                .is_some_and(|re| re.is_match(&line.raw)),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Verdict {
    /// The line survives the pipeline: hand it to the analysis agent.
    Keep,
    /// An active rule matched; the line is noise. Carries the rule's index
    /// (as inserted into the engine) so hits can be counted.
    Suppressed { rule: usize },
    /// Identical message inside the dedup window: counted, not re-analyzed.
    Deduped,
}

#[derive(Clone)]
struct DedupEntry {
    last_seen: Instant,
    count: u32,
}

pub struct FilterEngine {
    rules: Vec<FilterRule>,
    dedup_window: Duration,
    dedup: HashMap<String, DedupEntry>,
}

impl FilterEngine {
    pub fn new(rules: Vec<FilterRule>, dedup_window: Duration) -> Self {
        Self {
            rules,
            dedup_window,
            dedup: HashMap::new(),
        }
    }

    pub fn rule_count(&self) -> usize {
        self.rules.len()
    }

    pub fn rules(&self) -> &[FilterRule] {
        &self.rules
    }

    /// Fingerprint for dedup: severity + source + message with digits and
    /// whitespace-run normalized, so "17 sessions opened" and "3 sessions
    /// opened" collapse to one fingerprint.
    fn fingerprint(line: &LogLine) -> String {
        let mut out = String::new();
        out.push_str(line.severity.map(|s| s.as_str()).unwrap_or("none"));
        out.push('\u{1f}');
        out.push_str(&line.source);
        out.push('\u{1f}');
        let mut prev_space = false;
        for ch in line.raw.chars() {
            if ch.is_ascii_digit() {
                out.push('#');
            } else if ch.is_whitespace() {
                if !prev_space {
                    out.push(' ');
                }
                prev_space = true;
            } else {
                out.push(ch.to_ascii_lowercase());
                prev_space = false;
            }
        }
        out
    }

    /// Run the pipeline over one line. `floor` is the source's severity
    /// floor: lines below it are dropped by the caller before reaching here
    /// (they never produce a verdict); this function assumes the line passed.
    pub fn evaluate(&mut self, line: &LogLine) -> Verdict {
        let severity = line.severity.unwrap_or(Severity::Info);

        // D-0006: learned rules never suppress error-and-above.
        let above_noise_floor = severity >= Severity::NOISE_FLOOR;

        for (idx, rule) in self.rules.iter().enumerate() {
            if above_noise_floor && rule.author == RuleAuthor::Learned {
                continue;
            }
            if rule.matches(line) {
                return Verdict::Suppressed { rule: idx };
            }
        }

        // Dedup window.
        let fp = Self::fingerprint(line);
        let now = Instant::now();
        if let Some(entry) = self.dedup.get_mut(&fp) {
            if now.duration_since(entry.last_seen) < self.dedup_window {
                entry.count += 1;
                entry.last_seen = now;
                return Verdict::Deduped;
            }
        }
        self.dedup.insert(
            fp,
            DedupEntry {
                last_seen: now,
                count: 1,
            },
        );
        Verdict::Keep
    }
}

/// An opaque snapshot of the dedup state, taken before a cycle's pipeline
/// runs.
///
/// The durability contract (D-0008) requires an uncommitted cycle to be
/// fully replayable: if the detection stage fails after the pipeline ran,
/// the lines the pipeline consumed must be re-processable exactly as if the
/// cycle never happened. The dedup map is the pipeline's only mutable state
/// (rules are immutable during `evaluate`), so rolling it back is what makes
/// replay faithful. Without it, a re-read range collapses as "already seen"
/// and checkpoints un-analyzed — silent loss on the outage path (D-0018).
#[derive(Clone)]
pub struct DedupMark {
    entries: HashMap<String, DedupEntry>,
}

impl FilterEngine {
    /// Snapshot the dedup state before running a cycle's pipeline.
    pub fn mark_dedup(&self) -> DedupMark {
        DedupMark {
            entries: self.dedup.clone(),
        }
    }

    /// Roll the dedup state back to a mark: the cycle that took it committed
    /// nothing, so its dedup insertions are undone and its lines re-process.
    pub fn rollback_dedup(&mut self, mark: DedupMark) {
        self.dedup = mark.entries;
    }
}

/// Built-in starter rules: deliberately few and boring. The point of M2 is a
/// corpus test that proves ≥90% noise suppression without losing an error.
pub fn builtin_rules() -> crate::Result<Vec<FilterRule>> {
    Ok(vec![
        FilterRule::build(
            None,
            RuleKind::Regex,
            // No `^` anchor: real syslog lines carry a `Mon dd hh:mm:ss host`
            // header ahead of `systemd[1]:`, and the anchored form only ever
            // matched the headerless fixture shape — it suppressed no real
            // systemd unit noise (surfaced by the noise-corpus benchmark,
            // D-0011). The match surface stays narrow: the literal app label
            // plus unit-lifecycle verbs only.
            r"(?i)systemd\[1\]: (Started|Stopped|Reached target) ",
            RuleStatus::Active,
            RuleAuthor::Builtin,
            Some("unit lifecycle chatter; state changes surface via unit failures instead"),
        )?,
        FilterRule::build(
            None,
            RuleKind::Regex,
            r"(?i)CRON\[\d+\]: \(root\) CMD \(",
            RuleStatus::Active,
            RuleAuthor::Builtin,
            Some("routine cron execution lines"),
        )?,
        // The preauth churn of scanners and reconnects: a connection that
        // closes or drops before authentication carries no session content.
        // The `[preauth]` marker is what makes a close/drop line preauth, so
        // the pattern requires it — the post-auth disconnect form
        // (`Connection closed by <peer> port <n>`) is outside the family's
        // declared scope and survives (D-0016). Brute-force evidence lives
        // in "Failed password"/"Invalid user" lines, which this deliberately
        // does not match.
        FilterRule::build(
            None,
            RuleKind::Regex,
            r"sshd\[\d+\]: (Connection (closed|reset) by|Disconnected from) .* \[preauth\]",
            RuleStatus::Active,
            RuleAuthor::Builtin,
            Some("ssh preauth connect/close churn; no session content"),
        )?,
        // pam session open/close bookkeeping. Same reason: the interesting
        // auth events are failures and new sessions from new users, not the
        // open/close of sessions that already surfaced elsewhere.
        FilterRule::build(
            None,
            RuleKind::Regex,
            r"pam_unix\([^)]*\): session (opened|closed) for user ",
            RuleStatus::Active,
            RuleAuthor::Builtin,
            Some("pam session open/close bookkeeping"),
        )?,
    ])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(raw: &str, severity: Option<Severity>) -> LogLine {
        LogLine {
            source: "syslog".into(),
            raw: raw.into(),
            severity,
            timestamp: None,
            label: None,
        }
    }

    fn engine(rules: Vec<FilterRule>) -> FilterEngine {
        FilterEngine::new(rules, Duration::from_secs(300))
    }

    #[test]
    fn contains_rule_suppresses_matching_noise() {
        let rules = vec![FilterRule::build(
            None,
            RuleKind::Contains,
            "session opened for user",
            RuleStatus::Active,
            RuleAuthor::Builtin,
            None,
        )
        .unwrap()];
        let mut eng = engine(rules);
        assert_eq!(
            eng.evaluate(&line(
                "pam_unix(session): session opened for user aibot",
                None
            )),
            Verdict::Suppressed { rule: 0 }
        );
        assert_eq!(
            eng.evaluate(&line("pam_unix(session): authentication failure", None)),
            Verdict::Keep
        );
    }

    #[test]
    fn proposed_and_retired_rules_never_suppress() {
        for status in [RuleStatus::Proposed, RuleStatus::Retired] {
            let rules = vec![FilterRule::build(
                None,
                RuleKind::Contains,
                "noise",
                status,
                RuleAuthor::Builtin,
                None,
            )
            .unwrap()];
            let mut eng = engine(rules);
            assert_eq!(eng.evaluate(&line("total noise here", None)), Verdict::Keep);
        }
    }

    #[test]
    fn learned_rule_cannot_suppress_error_and_above() {
        // D-0006, the invariant the whole learned-filter loop is safe under.
        let rules = vec![FilterRule::build(
            None,
            RuleKind::Regex,
            "disk",
            RuleStatus::Active,
            RuleAuthor::Learned,
            None,
        )
        .unwrap()];
        let mut eng = engine(rules);
        assert_eq!(
            eng.evaluate(&line("kernel: I/O error on disk sda", Some(Severity::Err))),
            Verdict::Keep
        );
        // ...but warning-level chatter the same rule matched is fair game.
        assert_eq!(
            eng.evaluate(&line(
                "smartd: disk temperature nominal",
                Some(Severity::Warning)
            )),
            Verdict::Suppressed { rule: 0 }
        );
    }

    #[test]
    fn dedup_window_collapses_identical_lines() {
        let mut eng = engine(vec![]);
        let l1 = line(
            "Failed password for invalid user test from 10.0.0.1 port 22",
            None,
        );
        assert_eq!(eng.evaluate(&l1), Verdict::Keep);
        // same message, different digits → same fingerprint → deduped
        let l2 = line(
            "Failed password for invalid user test from 10.0.0.2 port 23",
            None,
        );
        assert_eq!(eng.evaluate(&l2), Verdict::Deduped);
        // a different message passes
        assert_eq!(
            eng.evaluate(&line("sshd: accepted publickey for root", None)),
            Verdict::Keep
        );
    }

    #[test]
    fn rollback_makes_an_uncommitted_cycle_replayable() {
        // The outage path (D-0018): the pipeline ran, the detection stage
        // failed, the cycle committed nothing — the mark rolls the dedup
        // state back so the re-read range keeps again instead of collapsing
        // as "already seen".
        let mut eng = engine(vec![]);
        let mark = eng.mark_dedup();
        let l1 = line("kernel: Out of memory: Killed process 9246", None);
        assert_eq!(eng.evaluate(&l1), Verdict::Keep);
        // Within the cycle a repeat would dedup...
        assert_eq!(eng.evaluate(&l1), Verdict::Deduped);
        // ...but the rollback undoes both insertions.
        eng.rollback_dedup(mark);
        assert_eq!(eng.evaluate(&l1), Verdict::Keep);
    }

    #[test]
    fn source_scoped_rule_only_matches_its_source() {
        let rules = vec![FilterRule::build(
            Some("auth".into()),
            RuleKind::Contains,
            "noise",
            RuleStatus::Active,
            RuleAuthor::Operator,
            None,
        )
        .unwrap()];
        let mut eng = engine(rules);
        let mut other = line("noise here", None);
        other.source = "syslog".into();
        assert_eq!(eng.evaluate(&other), Verdict::Keep);
        let mut mine = line("noise here", None);
        mine.source = "auth".into();
        assert_eq!(eng.evaluate(&mine), Verdict::Suppressed { rule: 0 });
    }

    #[test]
    fn invalid_regex_is_rejected_at_build() {
        assert!(FilterRule::build(
            None,
            RuleKind::Regex,
            "([",
            RuleStatus::Active,
            RuleAuthor::Builtin,
            None
        )
        .is_err());
    }

    #[test]
    fn builtin_rules_compile() {
        assert!(builtin_rules().unwrap().len() >= 2);
    }

    #[test]
    fn builtin_ssh_rule_requires_the_preauth_marker() {
        // D-0016: the family's declared surface is preauth churn, and the
        // [preauth] marker is what makes a close/drop line preauth. The
        // post-auth disconnect form is not declared noise and must survive.
        let mut eng = engine(builtin_rules().unwrap());
        assert_eq!(
            eng.evaluate(&line(
                "sshd[1001]: Connection closed by authenticating user root 10.0.0.1 port 52301 [preauth]",
                None
            )),
            Verdict::Suppressed { rule: 2 }
        );
        assert_eq!(
            eng.evaluate(&line(
                "sshd[1002]: Connection closed by 10.0.0.5 port 22",
                None
            )),
            Verdict::Keep
        );
    }
}
