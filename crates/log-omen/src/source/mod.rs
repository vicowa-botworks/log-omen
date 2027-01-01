//! Log sources: what the monitor reads and how lines get normalized.
//!
//! Two kinds ship first (PLAN.md §2.1): `file` (classic syslog-style files,
//! rotation-aware) and `journald` (via `journalctl`, portable — no libsystemd
//! bindings; see PLAN.md §7 for the revisit).

pub mod file;
pub mod journald;

use crate::config::SourceConfig;
use crate::model::{LogLine, Severity};

/// Parse a syslog-style line ("Mon dd hh:mm:ss host app[pid]: message") into a
/// LogLine. Best-effort: anything unparseable keeps `severity: None` and the
/// raw text intact — the pipeline must never lose a line to a parse failure.
pub fn parse_syslog_line(source: &str, raw: &str) -> LogLine {
    let mut severity = None;
    let mut label = None;
    let mut timestamp = None;

    // Priority digit, if the line starts with one (kern.log style: "<6>message").
    let mut rest = raw;
    if let Some(stripped) = raw.strip_prefix('<') {
        if let Some((pri, msg)) = stripped.split_once('>') {
            if let Ok(p) = pri.parse::<u8>() {
                severity = Some(syslog_priority_to_severity(p));
                rest = msg;
            }
        }
    }

    // Classic syslog front, token-wise: "[Www] Mmm d hh:mm:ss host app[pid]: msg".
    // We locate the time token, take everything up to it as the timestamp, and
    // the first token after the host that ends in ':' as the app label.
    let tokens: Vec<&str> = rest.split_whitespace().collect();
    if let Some(time_idx) = tokens.iter().position(|t| is_time_token(t)) {
        timestamp = Some(tokens[..=time_idx].join(" "));
        // Scan the tokens after the time for the app label: the first one that
        // ends in ':' (e.g. "sshd[4242]:"); the host token precedes it.
        for tok in &tokens[time_idx + 1..] {
            if let Some(app) = tok.strip_suffix(':') {
                if !app.is_empty() {
                    label = Some(app.to_string());
                }
                break;
            }
        }
    }

    // Severity words embedded in the text (some daemons write them).
    if severity.is_none() {
        let lower = rest.to_ascii_lowercase();
        severity = if lower.contains("crit") {
            Some(Severity::Crit)
        } else if lower.contains("error") || lower.contains("fail") {
            Some(Severity::Err)
        } else if lower.contains("warn") {
            Some(Severity::Warning)
        } else {
            None
        };
    }

    LogLine {
        source: source.to_string(),
        raw: raw.to_string(),
        severity,
        timestamp,
        label,
    }
}

/// A time token looks like `hh:mm:ss`: two colons, leading digit.
fn is_time_token(t: &str) -> bool {
    t.matches(':').count() == 2 && t.chars().next().is_some_and(|c| c.is_ascii_digit())
}

fn syslog_priority_to_severity(p: u8) -> Severity {
    match p {
        0..=2 => Severity::Emergency, // emerg, alert, crit
        3 => Severity::Err,           // err
        4 => Severity::Warning,       // warning
        5 => Severity::Notice,        // notice
        _ => Severity::Info,          // info, debug
    }
}

/// Validate a source config before it is scheduled.
pub fn validate(cfg: &SourceConfig) -> crate::Result<()> {
    if cfg.name.is_empty() {
        return Err(crate::Error::source("config", "source has no name"));
    }
    match cfg.kind {
        crate::config::SourceKind::File => {
            if cfg.path.is_none() {
                return Err(crate::Error::source(&cfg.name, "file source without path"));
            }
        }
        crate::config::SourceKind::Journald => {}
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_classic_syslog_header() {
        let l = parse_syslog_line(
            "auth",
            "Mon Jan  5 12:34:56 host sshd[4242]: Failed password for root",
        );
        assert_eq!(l.severity, Some(Severity::Err));
        assert!(l.timestamp.is_some());
        assert_eq!(l.label.as_deref(), Some("sshd[4242]"));
    }

    #[test]
    fn parses_kernel_priority_prefix() {
        let l = parse_syslog_line("kern", "<3>I/O error, dev sda, sector 1234");
        assert_eq!(l.severity, Some(Severity::Err));
        assert_eq!(l.raw, "<3>I/O error, dev sda, sector 1234");
    }

    #[test]
    fn severity_words_in_text() {
        let l = parse_syslog_line("app", "something CRITICAL happened");
        assert_eq!(l.severity, Some(Severity::Crit));
        let l2 = parse_syslog_line("app", "just a warning: disk nearly full");
        assert_eq!(l2.severity, Some(Severity::Warning));
        let l3 = parse_syslog_line("app", "plain info line");
        assert_eq!(l3.severity, None);
    }

    #[test]
    fn garbage_line_is_kept_not_lost() {
        let l = parse_syslog_line("app", "\u{0001}\u{0002}binary-ish");
        assert_eq!(l.raw, "\u{0001}\u{0002}binary-ish");
    }

    #[test]
    fn validation_catches_missing_path() {
        let mut cfg = SourceConfig {
            name: "x".into(),
            kind: crate::config::SourceKind::File,
            ..Default::default()
        };
        assert!(validate(&cfg).is_err());
        cfg.path = Some("/var/log/syslog".into());
        assert!(validate(&cfg).is_ok());
    }
}
