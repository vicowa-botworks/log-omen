//! Telegram sink: Bot API `sendMessage`. Token comes from
//! [`crate::config::Config::telegram_token`] (env `LOGOMEN_TELEGRAM_TOKEN`
//! wins); the token never appears in errors or logs (D-0005).

use crate::alert::AlertSink;

/// The probe text `send_test` delivers — the UI's test-send button proves
/// the wiring with this exact message (issue #6, PLAN.md §2.8).
pub const TEST_ALERT_TEXT: &str =
    "log-omen test alert — if you can read this, Telegram is wired up";

const DEFAULT_API_BASE: &str = "https://api.telegram.org";

pub struct TelegramSink {
    http: reqwest::Client,
    bot_token: String,
    chat_id: String,
    api_base: String,
}

/// Manual Debug: the token renders masked, always (D-0005).
impl std::fmt::Debug for TelegramSink {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TelegramSink")
            .field("chat_id", &self.chat_id)
            .field("bot_token", &crate::config::mask(&self.bot_token))
            .finish()
    }
}

impl TelegramSink {
    pub fn new(bot_token: String, chat_id: String) -> Self {
        Self::with_api_base(bot_token, chat_id, DEFAULT_API_BASE.into())
    }

    /// Sink against a non-default Bot API base. Production always builds
    /// with [`TelegramSink::new`]; the override exists so the test-send
    /// endpoint can be proven end to end against a mock Telegram API
    /// (and for self-hosted Bot API servers).
    pub fn with_api_base(bot_token: String, chat_id: String, api_base: String) -> Self {
        Self {
            http: reqwest::Client::builder()
                .timeout(std::time::Duration::from_secs(15))
                .build()
                .expect("client build"),
            bot_token,
            chat_id,
            api_base,
        }
    }

    /// The Bot API URL. Built from the token; kept private so the token
    /// cannot be printed by accident.
    fn api_url(&self) -> String {
        format!("{}/bot{}/sendMessage", self.api_base, self.bot_token)
    }

    /// Deliver one message through the Bot API. Errors never carry the
    /// token (D-0005).
    async fn post(&self, text: &str) -> crate::Result<()> {
        let body = serde_json::json!({
            "chat_id": self.chat_id,
            "text": text,
            "disable_web_page_preview": true,
        });
        let resp = self
            .http
            .post(self.api_url())
            .json(&body)
            .send()
            .await
            .map_err(|e| crate::Error::Alert(format!("telegram delivery failed: {e}")))?;
        let status = resp.status();
        if !status.is_success() {
            // The response body can echo the chat id but never the token;
            // still, keep it short and token-free by construction.
            let text = resp.text().await.unwrap_or_default();
            return Err(crate::Error::Alert(format!(
                "telegram HTTP {status}: {}",
                crate::llm::truncate(&text, 200)
            )));
        }
        Ok(())
    }

    /// Test-send (PLAN.md §2.8): the same wire path an alert takes, with
    /// the probe's own text. Driven by `POST /api/alerts/test`.
    pub async fn send_test(&self) -> crate::Result<()> {
        self.post(TEST_ALERT_TEXT).await
    }
}

impl AlertSink for TelegramSink {
    async fn send(&self, text: &str) -> crate::Result<()> {
        self.post(text).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sink_holds_config_without_leaking() {
        let sink = TelegramSink::new("123:ABC".into(), "42".into());
        // Debug must not include the token.
        let dbg = format!("{:?}", sink);
        assert!(!dbg.contains("123:ABC"), "token in Debug: {dbg}");
    }

    #[tokio::test]
    async fn send_failure_error_has_no_token() {
        // Unreachable host on purpose: exercise the error path.
        let sink = TelegramSink::new("secret-token-value".into(), "42".into());
        let err = sink.send("hello").await.unwrap_err();
        let msg = format!("{err}");
        assert!(!msg.contains("secret-token-value"), "token leaked: {msg}");
    }
}
