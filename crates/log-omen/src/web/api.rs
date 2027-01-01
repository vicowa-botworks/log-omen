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
