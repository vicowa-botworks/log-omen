//! Journald source: reads the journal via `journalctl` (PLAN.md §2.1, D-0001).
//!
//! Why shell-out instead of sd-journal bindings: portability and a closed
//! attack surface — the command is a fixed binary with array-built arguments,
//! never a shell string (PLAN.md §3). The trade (a process per poll) is fine
//! at our cadence; PLAN.md §7 tracks the revisit.

use std::process::Stdio;

use crate::config::SourceConfig;
use crate::model::{LogLine, Severity};

/// Build the journalctl argv for a source. Fixed binary, array args, no shell.
/// Unit/priority filters become `--unit=`/`-p` args; values are passed as
/// single argv elements, so nothing can be interpolated.
pub fn build_argv(cfg: &SourceConfig, since_cursor: Option<&str>) -> Vec<String> {
    let mut argv = vec![
        "journalctl".to_string(),
        "--no-pager".to_string(),
        "--output=json".to_string(),
    ];
    for unit in &cfg.units {
        argv.push("--unit".to_string());
        argv.push(unit.clone());
    }
    if let Some(p) = &cfg.priority {
        argv.push("--priority".to_string());
        argv.push(p.clone());
    }
    // Resume cursor when we have one; otherwise start at the tail so first
    // run does not replay history (the checkpoint model owns the past).
    match since_cursor {
        Some(c) => {
            argv.push("--after-cursor".to_string());
            argv.push(c.to_string());
        }
        None => {
            argv.push("--since".to_string());
            argv.push("1min".to_string());
        }
    }
    argv
}

/// One journal entry, the fields we keep. `__REALTIME_TIMESTAMP` is microseconds
/// since epoch as a string; `PRIORITY` is the syslog numeric level.
#[derive(Debug, serde::Deserialize)]
struct JournalEntry {
    #[serde(rename = "__REALTIME_TIMESTAMP")]
    ts: Option<String>,
    #[serde(rename = "PRIORITY")]
    priority: Option<String>,
    #[serde(rename = "MESSAGE")]
    message: Option<serde_json::Value>,
    #[serde(rename = "_SYSTEMD_UNIT")]
    unit: Option<String>,
    #[serde(rename = "SYSLOG_IDENTIFIER")]
    identifier: Option<String>,
}

/// Parse one `journalctl --output=json` line into a LogLine. Messages may be
/// plain strings or byte arrays (some daemons emit non-UTF8); both are handled,
/// lossy-converted at worst — a line is never dropped for being odd.
pub fn parse_entry(source: &str, json_line: &str) -> Option<LogLine> {
    let entry: JournalEntry = serde_json::from_str(json_line).ok()?;
    let raw = match entry.message {
        Some(serde_json::Value::String(s)) => s,
        Some(other) => other.to_string(),
        None => return None,
    };
    let severity = entry
        .priority
        .as_deref()
        .and_then(|p| p.parse::<u8>().ok())
        .map(journal_priority_to_severity);
    let label = entry
        .unit
        .or_else(|| entry.identifier.map(|i| format!("{i}.service")));
    Some(LogLine {
        source: source.to_string(),
        raw,
        severity,
        timestamp: entry.ts.map(|t| t.to_string()),
        label,
    })
}

fn journal_priority_to_severity(p: u8) -> Severity {
    match p {
        0..=2 => Severity::Emergency,
        3 => Severity::Err,
        4 => Severity::Warning,
        5 => Severity::Notice,
        _ => Severity::Info,
    }
}

/// Poll the journal once: run journalctl, return the new lines and the
/// last cursor seen (persist it as the source's checkpoint cursor).
pub async fn poll(
    cfg: &SourceConfig,
    since_cursor: Option<&str>,
) -> crate::Result<(Vec<LogLine>, Option<String>)> {
    let argv = build_argv(cfg, since_cursor);
    let program = &argv[0];
    let args = &argv[1..];

    let output = tokio::process::Command::new(program)
        .args(args)
        .stdin(Stdio::null())
        .output()
        .await
        .map_err(|e| crate::Error::source(&cfg.name, format!("cannot run {program}: {e}")))?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(crate::Error::source(
            &cfg.name,
            format!("journalctl exited {}: {}", output.status, stderr.trim()),
        ));
    }

    let text = String::from_utf8_lossy(&output.stdout);
    let mut lines = Vec::new();
    let mut last_cursor = since_cursor.map(|s| s.to_string());
    for json_line in text.lines() {
        if json_line.trim().is_empty() {
            continue;
        }
        // capture cursor before parse consumes the line
        if let Ok(v) = serde_json::from_str::<serde_json::Value>(json_line) {
            if let Some(c) = v.get("__CURSOR").and_then(|c| c.as_str()) {
                last_cursor = Some(c.to_string());
            }
        }
        if let Some(l) = parse_entry(&cfg.name, json_line) {
            lines.push(l);
        }
    }
    Ok((lines, last_cursor))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cfg() -> SourceConfig {
        SourceConfig {
            name: "journal".into(),
            kind: crate::config::SourceKind::Journald,
            units: vec!["ssh.service".into()],
            priority: Some("info".into()),
            ..Default::default()
        }
    }

    #[test]
    fn argv_is_built_as_fixed_array() {
        let argv = build_argv(&cfg(), None);
        assert_eq!(argv[0], "journalctl");
        assert!(argv.contains(&"--output=json".to_string()));
        assert!(argv.contains(&"--unit".to_string()));
        assert!(argv.contains(&"ssh.service".to_string()));
        assert!(argv.contains(&"--priority".to_string()));
        assert!(argv.contains(&"info".to_string()));
        // no cursor yet => bounded first read
        assert!(argv.contains(&"--since".to_string()));
    }

    #[test]
    fn argv_resumes_from_cursor() {
        let argv = build_argv(&cfg(), Some("s=abc;i=17"));
        assert!(argv.contains(&"--after-cursor".to_string()));
        assert!(argv.contains(&"s=abc;i=17".to_string()));
        assert!(!argv.contains(&"--since".to_string()));
    }

    #[test]
    fn parses_json_entry() {
        let l = parse_entry(
            "journal",
            r#"{"__CURSOR":"s=1;i=2","__REALTIME_TIMESTAMP":"1735689600000000","PRIORITY":"3","MESSAGE":"sshd: failed","_SYSTEMD_UNIT":"ssh.service"}"#,
        )
        .unwrap();
        assert_eq!(l.severity, Some(Severity::Err));
        assert_eq!(l.raw, "sshd: failed");
        assert_eq!(l.label.as_deref(), Some("ssh.service"));
    }

    #[test]
    fn parses_array_message_lossily() {
        let l = parse_entry("journal", r#"{"PRIORITY":"6","MESSAGE":["h","e","y"]}"#).unwrap();
        assert!(!l.raw.is_empty());
    }

    #[test]
    fn garbage_line_is_none_not_panic() {
        assert!(parse_entry("journal", "not json").is_none());
        assert!(parse_entry("journal", "{}").is_none());
    }
}
