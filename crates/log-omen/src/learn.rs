//! Noise learning: the proposal loop over the store (PLAN.md §2.4, issue #7,
//! D-0028).
//!
//! The loop's shape comes from the plan's §2.4 sketch — group recurring lines
//! into candidate templates, have the model turn the families it judges
//! low-value into proposals, land every accepted proposal as a
//! `proposed`-status rule with its evidence attached, and promote on measured
//! hit counts — with one structural addition this crate needs: the noise-floor
//! shield (D-0006) is checked here, at proposal time, not only at evaluation
//! time. A proposal that would mask an evidence line is rejected and the
//! rejection is journaled under the `filter_id = -1` sentinel, so the audit
//! trail carries refusals, not just landings.
//!
//! The loop refuses rather than proceeds when its input is missing: with no
//! provider configured no heuristic stands in for the model — clustering still
//! runs (it is free and measurable) but nothing is proposed, and the ticket's
//! shrinking-spend criterion is still demonstrable on fixtures through hit
//! accounting and promotion.

use std::str::FromStr;

use crate::config::SourceConfig;
use crate::error::Result;
use crate::filter::{FilterEngine, FilterRule, RuleAuthor, RuleKind, RuleStatus};
use crate::llm::{self, openai::OpenAiClient};
use crate::model::{LogLine, Severity};
use crate::state::{NewFilter, State};

/// Lines of one template family must repeat at least this often in a window
/// to become a proposal candidate: a line seen once is not noise, it is an
/// event.
pub const MIN_REPEATS: u32 = 3;

/// How many candidate families one cadence sends to the model, most frequent
/// first. Bounds the prompt against a window full of one-off noise.
pub const MAX_CANDIDATES: usize = 20;

/// Raw samples kept per candidate family, for the model to pattern against.
const SAMPLES_PER_FAMILY: usize = 3;

/// The contract the proposal reply must satisfy: bare JSON, the schema the
/// parser reads. One source of truth shared by the prompt, the parser's docs
/// and the tests (the same discipline as `llm::VERDICT_SYSTEM_PROMPT`).
pub const PROPOSALS_SYSTEM_PROMPT: &str = "\
You are the noise-learning agent for a Linux log monitor. You receive \
recurring log-line templates from one source, each with how many times it \
repeated in the window and a few raw samples. Decide which families are \
routine low-value noise and propose filter rules for them. \
Answer with ONLY a JSON object, no prose and no code fences: \
{\"proposals\": [{\"kind\": \"regex\"|\"contains\", \"pattern\": string, \
\"justification\": string, \"expected_hit_rate\": number, \
\"samples\": [string]}]}. \
Propose at most one rule per family. A pattern must be narrow: it may match \
noise only, never evidence of an error or worse — a rule that would hide a \
line at severity err or higher is rejected. expected_hit_rate is the share \
of window lines the pattern would match, between 0.0 and 1.0. \
If no family is noise, answer {\"proposals\": []}.";

/// One rule the model proposed, before any gate ran.
#[derive(Debug, Clone)]
pub struct RuleProposal {
    pub kind: RuleKind,
    pub pattern: String,
    pub justification: String,
    /// Projected share of window lines the rule would match; clamped to
    /// 0.0..=1.0 when parsed from the reply.
    pub expected_hit_rate: f64,
    /// Raw lines the proposal claims it would hide.
    pub samples: Vec<String>,
}

/// What one proposal turned into after the gates ran.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProposalOutcome {
    /// Landed as a `proposed` row; the id names it in the journal.
    Proposed(i64),
    /// Refused: the reason is already on the journal under the sentinel id.
    Rejected { reason: String },
}

/// One cadence tick's account of itself, for the report and the tests.
#[derive(Debug, Default, Clone)]
pub struct CadenceReport {
    /// Candidate families (repeats >= MIN_REPEATS) found in the window.
    pub candidates: usize,
    /// Whether the model was consulted (false = no provider configured).
    pub consulted: bool,
    /// Ids of rules the cadence landed as `proposed`.
    pub proposed: Vec<i64>,
    /// Rejections with their reasons, journaled under the sentinel.
    pub rejected: Vec<String>,
    /// Hits accumulated on already-`proposed` rules this tick.
    pub hits_bumped: Vec<(i64, u64)>,
    /// Ids auto-promoted to `active` (only when the source allows it).
    pub promoted: Vec<i64>,
}

/// A template family: the dedup fingerprint the window already computes,
/// with its repeat count and the raw lines behind it.
#[derive(Debug, Clone)]
pub struct Family {
    pub fingerprint: String,
    pub count: u32,
    pub samples: Vec<String>,
}

/// Group window lines into recurring template families (the dedup
/// fingerprint is the family identity — the same grouping the window uses,
/// so "recurring" means the same thing in both places).
pub fn cluster(window: &[LogLine]) -> Vec<Family> {
    let mut families: Vec<Family> = Vec::new();
    for line in window {
        let fp = FilterEngine::fingerprint(line);
        match families.iter_mut().find(|f| f.fingerprint == fp) {
            Some(fam) => {
                fam.count += 1;
                if fam.samples.len() < SAMPLES_PER_FAMILY {
                    fam.samples.push(line.raw.clone());
                }
            }
            None => families.push(Family {
                fingerprint: fp,
                count: 1,
                samples: vec![line.raw.clone()],
            }),
        }
    }
    families.sort_by_key(|f| std::cmp::Reverse(f.count));
    families
}

/// D-0006's shield, applied where it is cheapest: a proposal whose pattern
/// matches any line at or above the noise floor in the window is refused.
/// `None` means the gate passed; `Some(reason)` is the refusal, and the
/// reason is journal-bound by the caller.
pub fn gate_check(
    proposal: &RuleProposal,
    source: Option<&str>,
    window: &[LogLine],
) -> Option<String> {
    let rule = match build_rule(proposal, source) {
        Ok(r) => r,
        // An unbuildable pattern is refused too; the caller journals it.
        Err(e) => return Some(format!("pattern does not compile: {e}")),
    };
    for line in window {
        let severity = line.severity.unwrap_or(Severity::Info);
        if severity >= Severity::NOISE_FLOOR && rule.matches_line(line) {
            return Some(format!(
                "pattern matches a severity >= err line: {}",
                truncate(line.raw.as_str(), 120)
            ));
        }
    }
    None
}

/// Build the `FilterRule` a proposal describes. Status `proposed` and author
/// `learned` are what a landing rule carries; matching here ignores status
/// by design (`matches_line`), since the gate and the hit counting run
/// before the rule is active.
fn build_rule(proposal: &RuleProposal, source: Option<&str>) -> crate::Result<FilterRule> {
    FilterRule::build(
        source.map(str::to_string),
        proposal.kind,
        proposal.pattern.clone(),
        RuleStatus::Proposed,
        RuleAuthor::Learned,
        Some(&proposal.justification),
    )
}

/// Land one gated proposal: run the gates against the window, insert as
/// `proposed` with its evidence on pass, or journal the refusal under the
/// sentinel on fail. The store journals landings itself (D-0027); only
/// refusals — which have no row to hang on — are journaled here.
pub fn propose(
    state: &State,
    source: Option<&str>,
    proposal: &RuleProposal,
    window: &[LogLine],
) -> Result<ProposalOutcome> {
    if let Some(reason) = gate_check(proposal, source, window) {
        state.journal_rule_event(-1, "rejected", Some(&reason))?;
        return Ok(ProposalOutcome::Rejected { reason });
    }
    let id = state.insert_filter(&NewFilter {
        source: source.map(str::to_string),
        kind: proposal.kind.as_str().to_string(),
        pattern: proposal.pattern.clone(),
        status: "proposed".into(),
        author: "learned".into(),
        justification: Some(proposal.justification.clone()),
        samples: proposal.samples.clone(),
        expected_hit_rate: Some(proposal.expected_hit_rate),
    })?;
    Ok(ProposalOutcome::Proposed(id))
}

/// Parse the model's proposals reply. Lenient the same way `parse_verdict`
/// is: prose wrappers and code fences are tolerated, garbage is `None` (the
/// caller refuses rather than proceeding on a guess).
pub fn parse_proposals(text: &str) -> Option<Vec<RuleProposal>> {
    let reply = extract_json_object(text)?;
    let value: serde_json::Value = serde_json::from_str(&reply).ok()?;
    let arr = value.get("proposals")?.as_array()?;
    let mut out = Vec::new();
    for item in arr {
        let kind = match item.get("kind").and_then(|v| v.as_str()) {
            Some("regex") => RuleKind::Regex,
            Some("contains") => RuleKind::Contains,
            _ => continue,
        };
        let pattern = item.get("pattern").and_then(|v| v.as_str())?.trim();
        if pattern.is_empty() {
            continue;
        }
        let justification = item
            .get("justification")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim()
            .to_string();
        let expected_hit_rate = item
            .get("expected_hit_rate")
            .and_then(|v| v.as_f64())
            .unwrap_or(0.0)
            .clamp(0.0, 1.0);
        let samples = item
            .get("samples")
            .and_then(|v| v.as_array())
            .map(|a| {
                a.iter()
                    .filter_map(|v| v.as_str())
                    .map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty())
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default();
        out.push(RuleProposal {
            kind,
            pattern: pattern.to_string(),
            justification,
            expected_hit_rate,
            samples,
        });
    }
    Some(out)
}

/// Find the first complete `{...}` in a possibly-wrapped reply (the same
/// balanced scan `llm::parse_verdict` uses; duplicated here so the two
/// parsers can evolve independently without a shared helper that neither
/// contract fully owns).
fn extract_json_object(text: &str) -> Option<String> {
    let start = text.find('{')?;
    let bytes = text.as_bytes();
    let mut depth = 0usize;
    let mut in_string = false;
    let mut escape = false;
    for (i, b) in bytes.iter().enumerate().skip(start) {
        if escape {
            escape = false;
            continue;
        }
        match b {
            b'\\' if in_string => escape = true,
            b'"' => in_string = !in_string,
            b'{' if !in_string => depth += 1,
            b'}' if !in_string => {
                depth -= 1;
                if depth == 0 {
                    return Some(text[start..=i].to_string());
                }
            }
            _ => {}
        }
    }
    None
}

/// Build the cadence's user prompt: the candidate families with counts and
/// samples, so the model patterns against real lines.
fn cadence_prompt(source: &str, families: &[Family], window: &[LogLine]) -> String {
    let mut s = format!(
        "Source: {source}\nWindow: {} lines.\nRecurring families \
         (count | sample lines):\n",
        window.len()
    );
    for fam in families.iter().take(MAX_CANDIDATES) {
        s.push_str(&format!("  {}x {}", fam.count, fam.samples.join(" || ")));
        s.push('\n');
    }
    s.push_str(
        "Propose filter rules for the families that are routine noise. \
         Remember: a pattern matching any line at severity err or higher \
         is rejected.",
    );
    s
}

/// One cadence tick for one source (PLAN.md §2.4). `window` is the source's
/// current dedup window — the same lines the engine would evaluate.
///
/// With a provider: cluster → ask → gate → land proposals. Without one: no
/// proposals (a heuristic never stands in for the model) — but hit
/// accounting and auto-promotion still run, so the promotion mechanism stays
/// honest and demonstrable on fixtures with the model absent.
pub async fn run_cadence(
    state: &State,
    source: &SourceConfig,
    window: &[LogLine],
    client: Option<&OpenAiClient>,
    promote_threshold: u32,
) -> Result<CadenceReport> {
    let mut report = CadenceReport::default();

    // 1. Candidate families.
    let families = cluster(window);
    let candidates: Vec<Family> = families
        .into_iter()
        .filter(|f| f.count >= MIN_REPEATS)
        .take(MAX_CANDIDATES)
        .collect();
    report.candidates = candidates.len();

    // Hit accounting runs on rules proposed BEFORE this tick: a rule landed
    // this tick is measured from the next window on, so the proposal window's
    // own lines are not counted twice toward promotion (hits mean "measured
    // over time", not "guessed once").
    let prior = state.list_filters()?;

    // 2. Ask the model, land gated proposals.
    if let Some(client) = client {
        report.consulted = true;
        let prompt = cadence_prompt(&source.name, &candidates, window);
        // Egress discipline (D-0005): the prompt carries raw log lines, so
        // it is redacted before it leaves the process — same contract as
        // the detection loop's callers.
        let reply = client
            .chat(PROPOSALS_SYSTEM_PROMPT, &llm::redact_secrets(&prompt))
            .await?;
        match parse_proposals(&reply) {
            Some(proposals) => {
                for proposal in proposals {
                    land_one(state, source, &proposal, window, &mut report)?;
                }
            }
            None => {
                // Refuse rather than proceed on an unreadable reply; the
                // refusal is on the books like every other outcome.
                let reason = "model reply contained no parsable proposals object";
                state.journal_rule_event(-1, "rejected", Some(reason))?;
                report.rejected.push(reason.to_string());
            }
        }
    }

    // 3. Hit accounting on the pre-existing `proposed` rules for this
    //    source, then auto-promotion where the source allows it.
    for row in prior {
        if row.status != "proposed" {
            continue;
        }
        if let Some(src) = &row.source {
            if src != &source.name {
                continue;
            }
        }
        let rule = match FilterRule::build(
            row.source.clone(),
            RuleKind::from_str(&row.kind)?,
            row.pattern.clone(),
            RuleStatus::Proposed,
            RuleAuthor::Learned,
            row.justification.as_deref(),
        ) {
            Ok(r) => r,
            Err(_) => continue,
        };
        let hits = window.iter().filter(|l| rule.matches_line(l)).count() as i64;
        if hits == 0 {
            continue;
        }
        state.bump_filter_hits(row.id, hits)?;
        report.hits_bumped.push((row.id, hits as u64));
        let total = row.hits + hits;
        if source.auto_promote && total >= promote_threshold as i64 {
            // set_filter_status journals the move with its actor; the hit
            // count lives in the rule's own counter.
            state.set_filter_status(row.id, "active", "auto-promote")?;
            report.promoted.push(row.id);
        }
    }

    Ok(report)
}

/// Gate one proposal against the window and land or journal it, recording
/// the outcome on the report.
fn land_one(
    state: &State,
    source: &SourceConfig,
    proposal: &RuleProposal,
    window: &[LogLine],
    report: &mut CadenceReport,
) -> Result<()> {
    match propose(state, Some(&source.name), proposal, window)? {
        ProposalOutcome::Proposed(id) => report.proposed.push(id),
        ProposalOutcome::Rejected { reason } => report.rejected.push(reason),
    }
    Ok(())
}

fn truncate(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        s.to_string()
    } else {
        let cut: String = s.chars().take(max).collect();
        format!("{cut}…")
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::ProviderConfig;
    use crate::filter::{builtin_rules, Verdict};
    use crate::source::parse_syslog_line;
    use crate::state::State;
    use std::time::Duration;

    /// n lines of the same template family, differing only in a digit (the
    /// fingerprint collapses digits, so they cluster as one family).
    fn noise_window(n: u32) -> Vec<LogLine> {
        (0..n)
            .map(|i| {
                parse_syslog_line(
                    "auth",
                    &format!(
                        "Jan  2 10:00:0{i} host pam_unix(session): session opened for user {i}"
                    ),
                )
            })
            .collect()
    }

    /// A noise family OUTSIDE the builtin rules' coverage (the builtins
    /// suppress pam session bookkeeping), so a shrinking-spend test on top
    /// of `builtin_rules()` measures the learned loop's contribution and not
    /// the starter stack's.
    fn dhclient_window(n: u32) -> Vec<LogLine> {
        (0..n)
            .map(|i| {
                parse_syslog_line(
                    "auth",
                    &format!("Jan  2 10:00:1{i} host dhclient[{i}]: bound to 10.0.0.{i} on eth0"),
                )
            })
            .collect()
    }

    fn evidence() -> LogLine {
        parse_syslog_line(
            "auth",
            "Jan  2 10:00:09 host kernel: I/O error on sda, sector 42",
        )
    }

    fn src(auto_promote: bool) -> SourceConfig {
        SourceConfig {
            name: "auth".into(),
            auto_promote,
            ..Default::default()
        }
    }

    fn proposal(pattern: &str) -> RuleProposal {
        RuleProposal {
            kind: RuleKind::Contains,
            pattern: pattern.into(),
            justification: "routine pam session chatter".into(),
            expected_hit_rate: 0.5,
            samples: vec!["pam_unix(session): session opened for user 7".into()],
        }
    }

    fn mock_client(server: &mockito::Server) -> OpenAiClient {
        OpenAiClient::new(
            ProviderConfig {
                name: "test".into(),
                base_url: format!("{}/v1", server.url()),
                model: "m".into(),
                api_key: None,
                timeout_secs: Some(5),
                max_batch_tokens: None,
                redact: None,
            },
            None,
        )
    }

    fn proposals_reply(pattern: &str) -> String {
        serde_json::json!({"choices": [{"message": {"content": serde_json::json!({
            "proposals": [{
                "kind": "contains",
                "pattern": pattern,
                "justification": "routine pam session chatter",
                "expected_hit_rate": 0.5,
                "samples": ["pam_unix(session): session opened for user 7"]
            }]
        }).to_string()}}]})
        .to_string()
    }

    #[test]
    fn cluster_counts_repeated_templates() {
        let families = cluster(&noise_window(5));
        assert_eq!(families.len(), 1);
        assert_eq!(families[0].count, 5);
        // samples cap at SAMPLES_PER_FAMILY
        assert_eq!(families[0].samples.len(), SAMPLES_PER_FAMILY);
    }

    #[test]
    fn gate_refuses_patterns_that_would_mask_evidence() {
        let st = State::open(None).unwrap();
        let mut w = noise_window(3);
        w.push(evidence());
        let mut p = proposal("x");
        p.pattern = "I/O error".into();
        let out = propose(&st, Some("auth"), &p, &w).unwrap();
        assert!(matches!(out, ProposalOutcome::Rejected { .. }));
        // nothing landed, but the refusal is on the books (D-0006 audit)
        assert!(st.list_filters().unwrap().is_empty());
        let events = st.list_rule_events(5).unwrap();
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].filter_id, -1);
        let detail = events[0].detail.clone().unwrap();
        assert!(detail.contains("severity >= err"), "{detail}");
    }

    #[test]
    fn gate_lets_noise_land_with_evidence() {
        let st = State::open(None).unwrap();
        let out = propose(
            &st,
            Some("auth"),
            &proposal("session opened for user"),
            &noise_window(4),
        )
        .unwrap();
        let id = match out {
            ProposalOutcome::Proposed(id) => id,
            other => panic!("expected a landing, got {other:?}"),
        };
        let row = st.get_filter(id).unwrap().unwrap();
        assert_eq!(row.status, "proposed");
        assert_eq!(row.author, "learned");
        assert_eq!(row.source.as_deref(), Some("auth"));
        assert_eq!(row.kind, "contains");
        assert_eq!(
            row.samples,
            vec!["pam_unix(session): session opened for user 7".to_string()]
        );
        assert_eq!(row.expected_hit_rate, Some(0.5));
        // the landing itself is journaled by the store (D-0027)
        assert_eq!(st.rule_event_count().unwrap(), 1);
    }

    #[test]
    fn invalid_regex_is_refused_not_landed() {
        let st = State::open(None).unwrap();
        let mut p = proposal("x");
        p.kind = RuleKind::Regex;
        p.pattern = "[".into();
        let out = propose(&st, Some("auth"), &p, &noise_window(2)).unwrap();
        assert!(matches!(out, ProposalOutcome::Rejected { .. }));
        assert!(st.list_filters().unwrap().is_empty());
        let events = st.list_rule_events(5).unwrap();
        assert_eq!(events.len(), 1);
        assert!(events[0]
            .detail
            .clone()
            .unwrap()
            .contains("does not compile"));
    }

    #[test]
    fn parses_clean_wrapped_and_fenced_replies() {
        let clean = r#"{"proposals":[{"kind":"contains","pattern":"x","justification":"j","expected_hit_rate":0.2,"samples":["a"]}]}"#;
        let got = parse_proposals(clean).unwrap();
        assert_eq!(got.len(), 1);
        assert_eq!(got[0].pattern, "x");
        assert_eq!(got[0].expected_hit_rate, 0.2);

        assert!(parse_proposals(&format!("```json\n{clean}\n```")).is_some());
        assert!(parse_proposals(&format!("Sure:\n{clean}\nDone.")).is_some());
        assert!(parse_proposals("no json here").is_none());

        // unknown kinds are skipped; out-of-range hit rates clamp
        let weird = r#"{"proposals":[{"kind":"glob","pattern":"x"},{"kind":"regex","pattern":"y","expected_hit_rate":5.0}]}"#;
        let got = parse_proposals(weird).unwrap();
        assert_eq!(got.len(), 1);
        assert_eq!(got[0].expected_hit_rate, 1.0);
    }

    #[tokio::test]
    async fn cadence_without_provider_lands_nothing_but_counts_hits() {
        let st = State::open(None).unwrap();
        // a rule proposed before this tick
        let out = propose(&st, Some("auth"), &proposal("session opened for user"), &[]).unwrap();
        let id = match out {
            ProposalOutcome::Proposed(id) => id,
            other => panic!("{other:?}"),
        };

        let report = run_cadence(&st, &src(false), &noise_window(4), None, 2)
            .await
            .unwrap();
        assert!(!report.consulted);
        assert!(report.proposed.is_empty());
        assert_eq!(report.hits_bumped, vec![(id, 4)]);
        let row = st.get_filter(id).unwrap().unwrap();
        assert_eq!(row.hits, 4);
        // the source says no auto-promote: hits counted, rule stays proposed
        assert!(report.promoted.is_empty());
        assert_eq!(row.status, "proposed");
    }

    #[tokio::test]
    async fn cadence_proposes_then_auto_promotes_on_measured_hits() {
        let mut server = mockito::Server::new_async().await;
        let m = server
            .mock("POST", "/v1/chat/completions")
            .with_status(200)
            .with_body(proposals_reply("session opened for user"))
            .create();
        let client = mock_client(&server);

        let st = State::open(None).unwrap();
        let w = noise_window(5);

        // Tick 1: the rule lands. It is NOT promoted on the proposal window's
        // own lines — hits mean "measured over time", not "guessed once".
        let r1 = run_cadence(&st, &src(true), &w, Some(&client), 2)
            .await
            .unwrap();
        assert!(r1.consulted);
        assert_eq!(r1.proposed.len(), 1);
        assert!(r1.promoted.is_empty());
        let id = r1.proposed[0];
        let row = st.get_filter(id).unwrap().unwrap();
        assert_eq!(row.status, "proposed");
        assert_eq!(row.hits, 0);

        // Tick 2: five hits measured against the window, threshold 2 → the
        // source's auto-promote fires.
        let r2 = run_cadence(&st, &src(true), &w, None, 2).await.unwrap();
        assert_eq!(r2.hits_bumped, vec![(id, 5)]);
        assert_eq!(r2.promoted, vec![id]);
        let row = st.get_filter(id).unwrap().unwrap();
        assert_eq!(row.status, "active");
        assert_eq!(row.hits, 5);
        // the promotion is on the journal with its actor
        let events = st.list_rule_events(10).unwrap();
        assert!(events
            .iter()
            .any(|e| e.event == "promoted" && e.detail.as_deref() == Some("auto-promote")));
        m.assert();
    }

    #[tokio::test]
    async fn shrinking_spend_across_cadences() {
        // The ticket's exit criterion: a shrinking-spend trend demonstrable on
        // fixtures. Before promotion the noise reaches analysis; after it, the
        // learned rule suppresses the noise and only the evidence line is
        // left to analyze — on top of the builtin starter rules, which do not
        // cover this family.
        let mut server = mockito::Server::new_async().await;
        let m = server
            .mock("POST", "/v1/chat/completions")
            .with_status(200)
            .with_body(proposals_reply("bound to 10.0.0."))
            .create();
        let client = mock_client(&server);

        let st = State::open(None).unwrap();
        let mut w = dhclient_window(5);
        w.push(evidence());

        let spend = |st: &State| -> crate::Result<usize> {
            let mut rules = builtin_rules()?;
            for row in st.list_filters()? {
                if row.status == "active" {
                    rules.push(FilterRule::build(
                        row.source.clone(),
                        row.kind.parse()?,
                        row.pattern.clone(),
                        RuleStatus::Active,
                        if row.author == "learned" {
                            RuleAuthor::Learned
                        } else {
                            RuleAuthor::Operator
                        },
                        row.justification.as_deref(),
                    )?);
                }
            }
            let mut engine = FilterEngine::new(rules, Duration::from_secs(60));
            Ok(w.iter()
                .filter(|l| engine.evaluate(l) == Verdict::Keep)
                .count())
        };

        let before = spend(&st).unwrap();

        run_cadence(&st, &src(true), &w, Some(&client), 2)
            .await
            .unwrap();
        run_cadence(&st, &src(true), &w, None, 2).await.unwrap();
        m.assert();

        let after = spend(&st).unwrap();
        // Before: the first noise line + the evidence line reach analysis
        // (the rest dedup). After: only the evidence line does.
        assert_eq!(before, 2);
        assert_eq!(after, 1);
        assert!(after < before);
    }
}
