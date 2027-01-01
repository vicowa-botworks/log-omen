//! Shared domain types: severity, log lines, findings, categories, impacts.

use std::fmt;

use serde::{Deserialize, Serialize};

/// Log severity, ordered; `Ord` is the comparison order (Info < ... < Emergency).
/// Serde accepts the canonical names plus common aliases (warn, error,
/// critical, emerg) so configs and model output read naturally.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Severity {
    #[serde(alias = "debug")]
    Info,
    Notice,
    #[serde(alias = "warn")]
    Warning,
    #[serde(alias = "error")]
    Err,
    #[serde(alias = "critical")]
    Crit,
    #[serde(alias = "emerg", alias = "panic")]
    Emergency,
}

impl Severity {
    /// Severity at and above which learned noise filters may never suppress.
    pub const NOISE_FLOOR: Severity = Severity::Err;

    pub fn as_str(self) -> &'static str {
        match self {
            Severity::Info => "info",
            Severity::Notice => "notice",
            Severity::Warning => "warning",
            Severity::Err => "err",
            Severity::Crit => "crit",
            Severity::Emergency => "emergency",
        }
    }
}

impl fmt::Display for Severity {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl std::str::FromStr for Severity {
    type Err = crate::model::ModelError;

    fn from_str(s: &str) -> Result<Self, ModelError> {
        match s.to_ascii_lowercase().as_str() {
            "info" | "debug" => Ok(Severity::Info),
            "notice" => Ok(Severity::Notice),
            "warning" | "warn" => Ok(Severity::Warning),
            "err" | "error" => Ok(Severity::Err),
            "crit" | "critical" => Ok(Severity::Crit),
            "emergency" | "emerg" | "panic" => Ok(Severity::Emergency),
            other => Err(ModelError::UnknownSeverity(other.to_string())),
        }
    }
}

/// What a finding says is at stake — drives alert routing independently of severity.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Impact {
    DataLoss,
    Exposure,
    Downtime,
    #[default]
    None,
}

/// Threat class of a finding.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Category {
    Software,
    Hardware,
    Misconfig,
    Malware,
    Intrusion,
    Other,
}

impl fmt::Display for Category {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let s = match self {
            Category::Software => "software",
            Category::Hardware => "hardware",
            Category::Misconfig => "misconfig",
            Category::Malware => "malware",
            Category::Intrusion => "intrusion",
            Category::Other => "other",
        };
        f.write_str(s)
    }
}

/// Lifecycle of a finding; alerts fire on transitions, not on re-analysis.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum FindingStatus {
    Open,
    Acknowledged,
    Resolved,
    Dismissed,
}

/// One parsed line from a source, normalized where the source allows it.
#[derive(Debug, Clone)]
pub struct LogLine {
    /// Source name this line came from.
    pub source: String,
    /// Raw line as read from the log.
    pub raw: String,
    /// Parsed severity, if the source provides one.
    pub severity: Option<Severity>,
    /// Parsed timestamp text, if the source provides one.
    pub timestamp: Option<String>,
    /// Unit / process / facility label, if available.
    pub label: Option<String>,
}

impl LogLine {
    pub fn severity_or(self, fallback: Severity) -> (Severity, LogLine) {
        (self.severity.unwrap_or(fallback), self)
    }
}

/// A finding: the unit of everything the monitor decides to remember or report.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Finding {
    pub id: String,
    pub source: String,
    pub category: Category,
    pub severity: Severity,
    pub impact: Impact,
    pub summary: String,
    pub evidence: Vec<String>,
    pub recommended_action: String,
    pub confidence: f64,
    pub status: FindingStatus,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, thiserror::Error)]
pub enum ModelError {
    #[error("unknown severity: {0}")]
    UnknownSeverity(String),
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn severity_orders_and_parses() {
        assert!(Severity::Warning < Severity::Err);
        assert!(Severity::Err < Severity::Emergency);
        assert_eq!("warning".parse::<Severity>().unwrap(), Severity::Warning);
        assert_eq!("error".parse::<Severity>().unwrap(), Severity::Err);
        assert_eq!("emerg".parse::<Severity>().unwrap(), Severity::Emergency);
        assert!("nonsense".parse::<Severity>().is_err());
        // the noise floor is error-and-above, per D-0006
        assert_eq!(Severity::NOISE_FLOOR, Severity::Err);
    }
}
