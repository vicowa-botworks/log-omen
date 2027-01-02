//! LLM providers: OpenAI-compatible HTTP only (D-0003), plus egress
//! redaction so the monitor never becomes a credential leak (D-0005).

pub mod openai;

use crate::config::ProviderConfig;

/// Mask credential-shaped strings in text before it leaves the process for a
/// *remote* provider. Deliberately conservative: better to over-mask a log
/// line than to ship a token. Local providers may opt out (config, M3).
pub fn redact_secrets(text: &str) -> String {
    let mut out = text.to_string();
    for re in secret_patterns() {
        out = re.replace_all(&out, "[redacted]").to_string();
    }
    out
}

fn secret_patterns() -> Vec<regex::Regex> {
    use std::sync::OnceLock;
    static PATTERNS: OnceLock<Vec<regex::Regex>> = OnceLock::new();
    PATTERNS
        .get_or_init(|| {
            [
                // OpenAI-style keys
                r"sk-[A-Za-z0-9_-]{16,}",
                // bearer tokens in headers/urls
                r"(?i)bearer\s+[A-Za-z0-9._~+/=-]{16,}",
                // aws access key ids
                r"AKIA[0-9A-Z]{16}",
                // github tokens
                r"gh[pousr]_[A-Za-z0-9]{20,}",
                // telegram bot tokens: 123456:ABC-DEF...
                r"\d{8,10}:[A-Za-z0-9_-]{30,}",
                // generic key=value assignments
                r#"(?i)(api[_-]?key|secret|token|password)\s*[=:]\s*["']?[A-Za-z0-9._~+/=-]{12,}"#,
            ]
            .iter()
            .map(|p| regex::Regex::new(p).expect("redaction pattern must compile"))
            .collect()
        })
        .clone()
}

/// Truncate for error messages: bounded, so a verbose provider cannot
/// flood our logs (or an attacker's payload our terminal).
pub(crate) fn truncate(s: &str, max: usize) -> String {
    if s.len() <= max {
        s.to_string()
    } else {
        format!("{}…", &s[..max])
    }
}

/// The endpoint a provider's chat calls go to.
pub fn chat_url(provider: &ProviderConfig) -> String {
    let base = provider.base_url.trim_end_matches('/');
    format!("{base}/chat/completions")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn redacts_openai_style_keys() {
        let out = redact_secrets("use sk-abcdefghijklmnopqrstuvwx now");
        assert!(!out.contains("sk-abcdefghijklmnopqrstuvwx"));
        assert!(out.contains("[redacted]"));
    }

    #[test]
    fn redacts_bearer_and_aws() {
        let out =
            redact_secrets("Authorization: Bearer abcdefghijklmnopqrst and AKIAIOSFODNN7EXAMPLE");
        assert!(!out.contains("AKIAIOSFODNN7EXAMPLE"));
        assert!(out.contains("[redacted]"));
    }

    #[test]
    fn redacts_key_value_pairs() {
        let out = redact_secrets("api_key = \"supersecretvalue123\"");
        assert!(!out.contains("supersecretvalue123"));
    }

    #[test]
    fn leaves_benign_text_alone() {
        let benign = "kernel: I/O error on sda, sector 12345";
        assert_eq!(redact_secrets(benign), benign);
    }

    #[test]
    fn chat_url_joins_cleanly() {
        let p = ProviderConfig {
            name: "x".into(),
            base_url: "http://127.0.0.1:11434/v1/".into(),
            model: "m".into(),
            api_key: None,
            timeout_secs: None,
            max_batch_tokens: None,
            redact: None,
        };
        assert_eq!(chat_url(&p), "http://127.0.0.1:11434/v1/chat/completions");
    }
}
