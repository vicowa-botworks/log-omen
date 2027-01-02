//! The OpenAI-compatible chat client. One code path for local (Ollama,
//! llama.cpp, vLLM) and remote providers (PLAN.md §2.6, D-0003).

use crate::config::{mask_opt, ProviderConfig};
use crate::llm::chat_url;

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

    /// One chat completion. `system` and `user` are the prompt halves;
    /// callers pass already-redacted text for remote providers.
    pub async fn chat(&self, system: &str, user: &str) -> crate::Result<String> {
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
    }
}
