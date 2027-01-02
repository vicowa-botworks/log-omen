//! LLM providers: OpenAI-compatible HTTP only (D-0003), plus egress
//! redaction so the monitor never becomes a credential leak (D-0005).

pub mod openai;

use crate::config::ProviderConfig;

/// Mask credential-shaped strings before they leave the process.
/// Deliberately conservative: better to over-mask a log line than to ship a
/// token. Whether a provider's prompts get this pass is [`redaction_applies`]
/// — absent means redact, the safe side; the enforcement point is
/// [`openai::OpenAiClient::chat`], so no caller can skip the pass (D-0029).
pub fn redact_secrets(text: &str) -> String {
    let mut out = text.to_string();
    for re in secret_patterns() {
        out = re.replace_all(&out, "[redacted]").to_string();
    }
    out
}

/// Whether a provider's base URL points at a *local* provider. Only literal
/// loopback destinations count: `127.0.0.0/8`, `::1`, and the hostname
/// `localhost`. Everything else — including an empty or unparseable URL — is
/// remote, and remote means redaction: a URL that cannot be parsed cannot
/// prove locality, so it takes the locking direction (D-0029).
pub fn is_local_provider(base_url: &str) -> bool {
    let rest = base_url.split_once("://").map_or(base_url, |(_, r)| r);
    // The authority runs to the first '/', '?' or '#'.
    let authority = rest.split(['/', '?', '#']).next().unwrap_or_default();
    // Strip userinfo (user:pass@): the host is what decides locality.
    let authority = authority.rsplit_once('@').map_or(authority, |(_, h)| h);
    let host = if let Some(bracketed) = authority.strip_prefix('[') {
        // IPv6 literal: the host runs to the closing bracket.
        bracketed.split(']').next().unwrap_or_default()
    } else {
        authority.split(':').next().unwrap_or_default()
    };
    let host = host.to_ascii_lowercase();
    host == "localhost"
        || host
            .parse::<std::net::IpAddr>()
            .is_ok_and(|ip| ip.is_loopback())
}

/// The redaction decision for one provider (D-0029). The `redact` config
/// knob:
/// - absent: redact — always. A forgotten field must not become a leak
///   (the tie-break D-0013 set for the agent-side wiring on the M3 branch;
///   this decision adopts it for the boundary);
/// - `true`: redact, local or remote;
/// - `false`: a local-provider opt-out — honoured for local providers only.
///   `redact = false` on a remote provider is refused at config load; if one
///   somehow reaches the client anyway, this returns `true`: the egress
///   boundary never leaks, whatever the config said.
pub fn redaction_applies(provider: &ProviderConfig) -> bool {
    let remote = !is_local_provider(&provider.base_url);
    match provider.redact {
        Some(false) => remote, // local opt-out honoured; remote coerced to redact
        Some(true) | None => true,
    }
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

/// The batch budget a provider gets when its config omits `max_batch_tokens`
/// (D-0031). An omitted key must never mean "unlimited": absent decodes to
/// this default, the same value the struct default carries.
pub const DEFAULT_MAX_BATCH_TOKENS: u32 = 4096;

/// Rough token estimate for the egress budget (D-0031): ~4 chars per token,
/// the usual rule of thumb for English-ish text; log lines are ASCII-heavy.
/// Deliberately not a tokenizer — no new dependency — because the budget is
/// a spend guard, and the boundary refuses what it measures over rather
/// than pretending to count exactly. Characters, not bytes: a multi-byte
/// character is one character, and counting bytes would overestimate it.
pub fn estimate_tokens(text: &str) -> u64 {
    let chars = text.chars().count() as u64;
    chars.div_ceil(4)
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
    fn estimate_tokens_is_chars_over_four_ceil() {
        assert_eq!(estimate_tokens(""), 0);
        assert_eq!(estimate_tokens("abcd"), 1);
        assert_eq!(estimate_tokens("abcde"), 2);
        assert_eq!(estimate_tokens("abcdé"), 2); // chars, not bytes
        assert_eq!(DEFAULT_MAX_BATCH_TOKENS, 4096);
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

    fn prov(base_url: &str, redact: Option<bool>) -> ProviderConfig {
        ProviderConfig {
            name: "p".into(),
            base_url: base_url.into(),
            model: "m".into(),
            api_key: None,
            timeout_secs: None,
            max_batch_tokens: None,
            redact,
        }
    }

    #[test]
    fn locality_is_literal_loopback_only() {
        // local: every literal loopback form + the localhost name
        for url in [
            "http://127.0.0.1:11434/v1",
            "http://127.5.5.5/v1", // 127.0.0.0/8, not just .0.1
            "http://localhost:8080/v1",
            "http://LOCALHOST/v1",
            "http://[::1]:11434/v1",
            "https://user:pass@127.0.0.1:8443/v1/chat", // userinfo stripped
        ] {
            assert!(is_local_provider(url), "expected local: {url}");
        }
        // remote: everything else, including the unparseable (locking side)
        for url in [
            "https://api.openai.com/v1",
            "http://10.0.0.5:8080/v1",
            "http://192.168.1.1/v1",
            "http://[fe80::1]/v1",
            "http://127.0.0.1.evil.example/v1",
            "not a url",
            "",
        ] {
            assert!(!is_local_provider(url), "expected remote: {url}");
        }
    }

    #[test]
    fn redaction_decision_matrix() {
        let local = "http://127.0.0.1:11434/v1";
        let remote = "https://api.example.com/v1";
        // absent: redact everywhere — a forgotten field is not a leak
        assert!(redaction_applies(&prov(local, None)));
        assert!(redaction_applies(&prov(remote, None)));
        // true: always
        assert!(redaction_applies(&prov(local, Some(true))));
        assert!(redaction_applies(&prov(remote, Some(true))));
        // false: a local opt-out, honoured locally; refused at load for
        // remote, and coerced to redact if one arrives anyway
        assert!(!redaction_applies(&prov(local, Some(false))));
        assert!(redaction_applies(&prov(remote, Some(false))));
    }

    #[test]
    fn the_default_redacts_and_only_a_local_opt_out_keeps() {
        // The decision composes with the helper: with the knob absent (the
        // shape every existing config has), credential-shaped text gets the
        // redaction pass on any provider; `redact = false` keeps it, and
        // only for a loopback destination. The wire proof lives in
        // tests/redaction.rs; the remote half is untestable over the wire
        // because CI has no non-loopback endpoint to serve.
        let line = "db password = \"supersecretvalue123\"";
        assert!(!redact_secrets(line).contains("supersecretvalue123"));
        // absent: redact, local or remote
        assert!(redaction_applies(&prov("http://127.0.0.1:11434/v1", None)));
        assert!(redaction_applies(&prov("https://api.example.com/v1", None)));
        // local opt-out: the client skips the pass entirely
        assert!(!redaction_applies(&prov(
            "http://127.0.0.1:11434/v1",
            Some(false)
        )));
        // remote opt-out: refused at load; coerced to redact here regardless
        assert!(redaction_applies(&prov(
            "https://api.example.com/v1",
            Some(false)
        )));
    }
}
