//! REST + SSE handlers. Keys are write-only by construction: no handler
//! here ever returns a secret, and provider listing shows masks only (D-0005).

use axum::extract::State;
use axum::response::sse::{Event, KeepAlive, Sse};
use axum::Json;
use futures::stream::Stream;
use std::convert::Infallible;
use std::sync::Arc;

use crate::config::mask_opt;
use crate::web::WebState;

pub async fn health() -> Json<serde_json::Value> {
    Json(serde_json::json!({"status": "ok"}))
}

pub async fn status(State(web): State<Arc<WebState>>) -> Json<serde_json::Value> {
    let cfg = &web.config;
    Json(serde_json::json!({
        "version": crate::VERSION,
        "uptime_secs": web.started_at.elapsed().as_secs(),
        "listen": cfg.server.listen,
        "sources": cfg.source.iter().map(|s| &s.name).collect::<Vec<_>>(),
        "providers": cfg.llm.provider.iter().map(|p| serde_json::json!({
            "name": p.name,
            "base_url": p.base_url,
            "model": p.model,
            "api_key": mask_opt(cfg.provider_key(p).as_deref()),
        })).collect::<Vec<_>>(),
        "telegram_configured": cfg.telegram_token().is_some() && cfg.telegram.chat_id.is_some(),
        "filter_rules": cfg.filter.dedup_window_secs,
    }))
}

/// Findings list (newest first). Real data from the state store.
pub async fn findings(State(web): State<Arc<WebState>>) -> Json<serde_json::Value> {
    match web.state.list_findings(200) {
        Ok(list) => Json(serde_json::json!({"findings": list})),
        Err(e) => Json(serde_json::json!({"error": format!("{e}")})),
    }
}

/// Filter rules listing — the store is the source of truth once M2 lands;
/// M0 reports the engine's builtin count from config defaults.
pub async fn filters(State(web): State<Arc<WebState>>) -> Json<serde_json::Value> {
    Json(serde_json::json!({
        "rules": [],
        "note": "rule management lands with M2 (PLAN.md §4)",
        "dedup_window_secs": web.config.filter.dedup_window_secs,
    }))
}

/// Server-Sent Events: the UI's live wire (PLAN.md §2.9). M0 ships a
/// heartbeat so the UI can prove the channel; findings/rules events land
/// with M4.
pub async fn events() -> Sse<impl Stream<Item = Result<Event, Infallible>>> {
    let stream = futures::stream::unfold((), |()| async {
        tokio::time::sleep(std::time::Duration::from_secs(15)).await;
        Some((
            Ok::<_, Infallible>(
                Event::default()
                    .event("heartbeat")
                    .data(serde_json::json!({"ts": chrono::Utc::now().to_rfc3339()}).to_string()),
            ),
            (),
        ))
    });
    Sse::new(stream).keep_alive(KeepAlive::default())
}

/// Test-send (PLAN.md §2.8): deliver a probe message through the configured
/// Telegram sink, proving the bot token and chat id end to end — the path
/// the UI's test-send button drives. Refused with 503 when no sink is
/// configured: proceeding would "succeed" without delivering anything. A
/// delivery failure is 502 carrying the sink's error (token-free by
/// construction, D-0005).
pub async fn test_alert(
    State(web): State<Arc<WebState>>,
) -> (axum::http::StatusCode, Json<serde_json::Value>) {
    let Some(sink) = web.telegram.as_ref() else {
        return (
            axum::http::StatusCode::SERVICE_UNAVAILABLE,
            Json(serde_json::json!({
                "ok": false,
                "error": "no Telegram sink configured: set [telegram] chat_id and bot_token (or LOGOMEN_TELEGRAM_TOKEN)"
            })),
        );
    };
    match sink.send_test().await {
        Ok(()) => (
            axum::http::StatusCode::OK,
            Json(serde_json::json!({"ok": true})),
        ),
        Err(e) => (
            axum::http::StatusCode::BAD_GATEWAY,
            Json(serde_json::json!({"ok": false, "error": format!("{e}")})),
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::alert::TelegramSink;

    fn web_state(telegram: Option<TelegramSink>) -> Arc<WebState> {
        Arc::new(WebState {
            config: Arc::new(crate::config::Config::default()),
            state: Arc::new(crate::state::State::open(None).unwrap()),
            started_at: std::time::Instant::now(),
            telegram: telegram.map(Arc::new),
        })
    }

    #[tokio::test]
    async fn test_alert_without_sink_is_refused() {
        let (status, body) = test_alert(State(web_state(None))).await;
        assert_eq!(status, axum::http::StatusCode::SERVICE_UNAVAILABLE);
        assert_eq!(body.0["ok"], serde_json::json!(false));
    }

    #[tokio::test]
    async fn test_alert_delivers_the_probe_and_reports_ok() {
        let mut api = mockito::Server::new_async().await;
        let m = api
            .mock("POST", "/botprobe:token/sendMessage")
            .with_status(200)
            .create_async()
            .await;
        let sink = TelegramSink::with_api_base("probe:token".into(), "42".into(), api.url());
        let (status, body) = test_alert(State(web_state(Some(sink)))).await;
        assert_eq!(status, axum::http::StatusCode::OK);
        assert_eq!(body.0["ok"], serde_json::json!(true));
        m.assert_async().await;
    }

    #[tokio::test]
    async fn test_alert_sink_failure_is_reported_as_bad_gateway() {
        let mut api = mockito::Server::new_async().await;
        let _m = api
            .mock("POST", "/botprobe:token/sendMessage")
            .with_status(400)
            .with_body("bad request")
            .create_async()
            .await;
        let sink = TelegramSink::with_api_base("probe:token".into(), "42".into(), api.url());
        let (status, body) = test_alert(State(web_state(Some(sink)))).await;
        assert_eq!(status, axum::http::StatusCode::BAD_GATEWAY);
        assert_eq!(body.0["ok"], serde_json::json!(false));
        let err = body.0["error"].as_str().unwrap();
        assert!(err.contains("400"), "error lacks the status: {err}");
        assert!(!err.contains("probe:token"), "token leaked: {err}");
    }
}
