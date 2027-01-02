//! The OpenAI-compatible chat client. One code path for local (Ollama,
//! llama.cpp, vLLM) and remote providers (PLAN.md §2.6, D-0003).

use std::borrow::Cow;

use crate::config::{mask_opt, ProviderConfig};
use crate::llm::{
    chat_url, estimate_tokens, redact_secrets, redaction_applies, DEFAULT_MAX_BATCH_TOKENS,
};

pub struct OpenAiClient {
    http: reqwest::Client,
    provider: ProviderConfig,
    api_key: Option<String>,
}

impl OpenAiClient {
    /// `api_key` is the *resolved* secret (env already preferred by the
    /// caller, see [`crate::config::Config::provider_key`]).
    pub fn new(provider: ProviderConfig, api_key: Option<String>) -> Self {
        let timeout = std::time::Duration::from_secs(provider.timeout_secs.unwrap_or(120));
        let http = reqwest::Client::builder()
            .timeout(timeout)
            .build()
            .expect("client build");
        Self {
            http,
            provider,
            api_key,
        }
    }

    pub fn provider_name(&self) -> &str {
        &self.provider.name
    }

    /// One chat completion. `system` and `user` are the prompt halves.
    ///
    /// This is the egress boundary (D-0029, D-0031): credential-shaped
    /// strings are masked here — the one point every prompt passes through —
    /// per the provider's locality and the `redact` knob, and the redacted
    /// batch is measured against the provider's `max_batch_tokens` budget
    /// before any HTTP: over budget is refused, never truncated. Callers do
    /// not redact or budget themselves, and no caller can skip the pass.
    pub async fn chat(&self, system: &str, user: &str) -> crate::Result<String> {
        let (system, user) = if redaction_applies(&self.provider) {
            (
                Cow::Owned(redact_secrets(system)),
                Cow::Owned(redact_secrets(user)),
            )
        } else {
            (Cow::Borrowed(system), Cow::Borrowed(user))
        };
        // The batch budget (D-0031): measure what actually leaves — after
        // redaction — and refuse before any HTTP when it is over the
        // provider's budget. Refusing, never truncating: silently dropping
        // lines to fit is how a filter hides an incident (D-0006's lesson);
        // splitting the batch is the caller's job. An omitted budget decodes
        // to the default, never to unlimited (an omitted key is not "off").
        let budget = u64::from(
            self.provider
                .max_batch_tokens
                .unwrap_or(DEFAULT_MAX_BATCH_TOKENS),
        );
        let estimated = estimate_tokens(&system) + estimate_tokens(&user);
        if estimated > budget {
            return Err(crate::Error::llm(
                &self.provider.name,
                format!(
                    "batch of ~{estimated} tokens exceeds the budget of {budget} \
                     (max_batch_tokens); split the batch — the boundary refuses \
                     rather than dropping lines to fit"
                ),
            ));
        }
        let body = serde_json::json!({
            "model": self.provider.model,
            "messages": [
                {"role": "system", "content": system},
                {"role": "user", "content": user},
            ],
            "temperature": 0.0,
        });

        let mut req = self
            .http
            .post(chat_url(&self.provider))
            .header("content-type", "application/json");
        if let Some(key) = &self.api_key {
            req = req.bearer_auth(key);
        }

        let resp = req.json(&body).send().await.map_err(|e| {
            // Never include the request body or headers in the error: they may
            // carry the key or log content (D-0005).
            crate::Error::llm(
                &self.provider.name,
                format!(
                    "request failed (key {}): {e}",
                    mask_opt(self.api_key.as_deref())
                ),
            )
        })?;

        let status = resp.status();
        let text = resp.text().await.unwrap_or_default();
        if !status.is_success() {
            return Err(crate::Error::llm(
                &self.provider.name,
                format!("HTTP {status}: {}", truncate(&text, 400)),
            ));
        }

        let value: serde_json::Value = serde_json::from_str(&text).map_err(|e| {
            crate::Error::llm(&self.provider.name, format!("non-JSON response: {e}"))
        })?;
        value
            .pointer("/choices/0/message/content")
            .and_then(|v| v.as_str())
            .map(|s| s.to_string())
            .ok_or_else(|| {
                crate::Error::llm(
                    &self.provider.name,
                    format!(
                        "response lacks choices[0].message.content: {}",
                        truncate(&text, 200)
                    ),
                )
            })
    }
}

fn truncate(s: &str, max: usize) -> String {
    if s.len() <= max {
        s.to_string()
    } else {
        format!("{}…", &s[..max])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn provider() -> ProviderConfig {
        ProviderConfig {
            name: "test".into(),
            base_url: "http://127.0.0.1:1/v1".into(),
            model: "m".into(),
            api_key: None,
            timeout_secs: Some(1),
            max_batch_tokens: None,
            redact: None,
        }
    }

    #[test]
    fn client_builds_and_names_provider() {
        let c = OpenAiClient::new(provider(), Some("sk-test".into()));
        assert_eq!(c.provider_name(), "test");
    }

    #[tokio::test]
    async fn unreachable_provider_errors_without_leaking_key() {
        let c = OpenAiClient::new(provider(), Some("sk-supersecretvalue".into()));
        let err = c.chat("sys", "user").await.unwrap_err();
        let msg = format!("{err}");
        assert!(
            !msg.contains("sk-supersecretvalue"),
            "key leaked in error: {msg}"
        );
        assert!(msg.contains("test"), "provider name missing: {msg}");
        // The omitted budget decoded to the default (D-0031): a small batch
        // passes the boundary and fails at the connection, not at the budget.
        assert!(
            msg.contains("request failed"),
            "small batch did not reach the wire stage: {msg}"
        );
    }

    #[tokio::test]
    async fn over_budget_batch_is_refused_before_egress() {
        // Budget of one token: anything over ~4 chars is refused. The URL is
        // unreachable on purpose — a refusal must happen before any HTTP, so
        // the error is the budget refusal, not a connection failure.
        let mut p = provider();
        p.max_batch_tokens = Some(1);
        let c = OpenAiClient::new(p, None);
        let secret_prompt = "kernel: disk failure on sda with password=supersecretvalue123";
        let err = c.chat("sys", secret_prompt).await.unwrap_err();
        let msg = format!("{err}");
        assert!(msg.contains("max_batch_tokens"), "unhelpful error: {msg}");
        assert!(msg.contains("budget"), "unhelpful error: {msg}");
        // D-0005: the refusal counts tokens, it does not echo content.
        assert!(
            !msg.contains("supersecretvalue123"),
            "refusal echoed the batch: {msg}"
        );
        assert!(
            !msg.contains("request failed"),
            "refusal took the connection path instead: {msg}"
        );
    }

    #[tokio::test]
    async fn explicit_budget_admits_what_fits() {
        let mut p = provider();
        p.max_batch_tokens = Some(4096);
        let c = OpenAiClient::new(p, None);
        let err = c.chat("sys", "user").await.unwrap_err();
        let msg = format!("{err}");
        assert!(msg.contains("request failed"), "unexpected error: {msg}");
    }
}
