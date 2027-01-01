//! Detection contract: the LLM's JSON verdict parsed into a [`Finding`],
//! and the alert-routing decision (PLAN.md §2.7, §2.8).

use crate::model::{Category, Finding, FindingStatus, Impact, Severity};

/// The JSON shape agents are asked to return. `deny_unknown_fields` is
/// deliberately off: models add fields, and a stray field must not cost us
/// the verdict.
#[derive(Debug, serde::Deserialize)]
pub struct Verdict {
    pub is_anomaly: bool,
    pub category: Category,
    pub severity: Severity,
    pub summary: String,
    #[serde(default)]
    pub evidence: Vec<String>,
    #[serde(default)]
    pub impact: Impact,
    #[serde(default)]
    pub recommended_action: String,
    #[serde(default)]
    pub confidence: f64,
}

/// Parse a model reply into a verdict. Models wrap JSON in prose or fences
/// sometimes; we extract the first balanced-looking object rather than
/// failing the whole batch on decoration.
pub fn parse_verdict(text: &str) -> Option<Verdict> {
    let trimmed = text.trim();
    if let Ok(v) = serde_json::from_str(trimmed) {
        return Some(v);
    }
    // fall back: scan for the first '{' and try progressively longer prefixes
    let start = trimmed.find('{')?;
    let bytes = trimmed.as_bytes();
    let mut depth = 0i32;
    for (i, &b) in bytes.iter().enumerate().skip(start) {
        match b {
            b'{' => depth += 1,
            b'}' => {
                depth -= 1;
                if depth == 0 {
                    if let Ok(v) = serde_json::from_str::<Verdict>(&trimmed[start..=i]) {
                        return Some(v);
                    }
                    break;
                }
            }
            _ => {}
        }
    }
    None
}

/// Turn a verdict into a finding ready for storage.
pub fn into_finding(source: &str, verdict: Verdict) -> Finding {
    let now = chrono::Utc::now().to_rfc3339();
    Finding {
        id: uuid::Uuid::new_v4().to_string(),
        source: source.to_string(),
        category: verdict.category,
        severity: verdict.severity,
        impact: verdict.impact,
        summary: verdict.summary,
        evidence: verdict.evidence,
        recommended_action: verdict.recommended_action,
        confidence: verdict.confidence,
        status: FindingStatus::Open,
        created_at: now.clone(),
        updated_at: now,
    }
}

/// The routing decision (PLAN.md §2.8): alert when severity is at or above
/// the configured minimum **or** the impact is one of the three that matter
/// (data loss, exposure, downtime) regardless of how politely the model
/// phrased it.
pub fn should_alert(finding: &Finding, min_severity: Severity) -> bool {
    finding.severity >= min_severity
        || matches!(
            finding.impact,
            Impact::DataLoss | Impact::Exposure | Impact::Downtime
        )
}

/// Format a finding for a chat sink (Telegram Markdown-ish, kept dumb on
/// purpose: the sink sanitizes what it must).
pub fn format_alert(finding: &Finding) -> String {
    format!(
        "🚨 *{}* — `{}`\n{}\n_impact:_ {} · _confidence:_ {:.0}%",
        finding.severity,
        finding.category,
        finding.summary,
        impact_label(finding.impact),
        finding.confidence * 100.0
    )
}

fn impact_label(i: Impact) -> &'static str {
    match i {
        Impact::DataLoss => "data loss",
        Impact::Exposure => "data exposure",
        Impact::Downtime => "downtime",
        Impact::None => "none",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn verdict_json(anomaly: bool, severity: &str, impact: &str) -> String {
        format!(
            r#"{{"is_anomaly":{anomaly},"category":"software","severity":"{severity}","summary":"s","evidence":["e"],"impact":"{impact}","recommended_action":"r","confidence":0.8}}"#
        )
    }

    #[test]
    fn parses_clean_json() {
        let v = parse_verdict(&verdict_json(true, "critical", "downtime")).unwrap();
        assert!(v.is_anomaly);
        assert_eq!(v.severity, Severity::Crit);
        assert_eq!(v.impact, Impact::Downtime);
    }

    #[test]
    fn parses_json_wrapped_in_prose_and_fences() {
        let wrapped = format!(
            "Sure, here it is:\n```json\n{}\n```\nHope that helps.",
            verdict_json(true, "warning", "none")
        );
        let v = parse_verdict(&wrapped).unwrap();
        assert_eq!(v.severity, Severity::Warning);
    }

    #[test]
    fn garbage_yields_none() {
        assert!(parse_verdict("no json here").is_none());
        assert!(parse_verdict("{broken").is_none());
    }

    #[test]
    fn finding_gets_identity_and_lifecycle() {
        let v = parse_verdict(&verdict_json(true, "critical", "data-loss")).unwrap();
        let f = into_finding("auth", v);
        assert!(!f.id.is_empty());
        assert_eq!(f.status, FindingStatus::Open);
        assert_eq!(f.source, "auth");
    }

    #[test]
    fn routing_table() {
        let mk = |sev: Severity, impact: Impact| Finding {
            id: "x".into(),
            source: "s".into(),
            category: Category::Software,
            severity: sev,
            impact,
            summary: String::new(),
            evidence: vec![],
            recommended_action: String::new(),
            confidence: 1.0,
            status: FindingStatus::Open,
            created_at: String::new(),
            updated_at: String::new(),
        };
        // min severity critical
        assert!(should_alert(
            &mk(Severity::Crit, Impact::None),
            Severity::Crit
        ));
        assert!(should_alert(
            &mk(Severity::Emergency, Impact::None),
            Severity::Crit
        ));
        assert!(!should_alert(
            &mk(Severity::Warning, Impact::None),
            Severity::Crit
        ));
        // impact overrides severity
        assert!(should_alert(
            &mk(Severity::Info, Impact::DataLoss),
            Severity::Crit
        ));
        assert!(should_alert(
            &mk(Severity::Info, Impact::Exposure),
            Severity::Crit
        ));
        assert!(should_alert(
            &mk(Severity::Info, Impact::Downtime),
            Severity::Crit
        ));
        assert!(!should_alert(
            &mk(Severity::Info, Impact::None),
            Severity::Crit
        ));
    }

    #[test]
    fn alert_format_carries_the_essentials() {
        let v = parse_verdict(&verdict_json(true, "critical", "downtime")).unwrap();
        let f = into_finding("auth", v);
        let msg = format_alert(&f);
        assert!(msg.contains("crit"));
        assert!(msg.contains("downtime"));
        assert!(msg.contains("80%"));
    }
}
