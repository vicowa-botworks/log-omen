//! REST + SSE handlers. Keys are write-only by construction: no handler
//! here ever returns a secret, and provider listing shows masks only (D-0005).

use axum::extract::State;
use axum::response::sse::{Event, Sse};
use axum::Json;
use futures::stream::Stream;
use std::convert::Infallible;
use std::sync::Arc;

use tokio::sync::broadcast::error::RecvError;

use crate::config::mask_opt;
use crate::events::RtEvent;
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

/// Server-Sent Events: the UI's live wire (PLAN.md §2.9). Streams runtime
/// events off the bus (findings today; status changes and rule proposals
/// follow with #4 and M6) plus a heartbeat so an idle channel still proves
/// liveness (D-0021).
pub async fn events(
    State(web): State<Arc<WebState>>,
) -> Sse<impl Stream<Item = Result<Event, Infallible>>> {
    let rx = web.events.subscribe();
    let heartbeat = tokio::time::interval(std::time::Duration::from_secs(15));
    let stream = futures::stream::unfold((rx, heartbeat), |(mut rx, mut hb)| async move {
        next_frame(&mut rx, &mut hb).await.map(|(name, data)| {
            (
                Ok::<_, Infallible>(Event::default().event(name).data(data)),
                (rx, hb),
            )
        })
    });
    Sse::new(stream)
}

/// The next SSE frame for one connection, as `(event_name, data)`, or `None`
/// when the stream ends (bus closed). A subscriber that fell behind the bus
/// gets a `resync` frame instead of a silent gap, so the UI can re-fetch
/// instead of rendering a stale list (D-0021). Runtime events are raced
/// against the heartbeat; a queued event never waits on the timer in
/// practice, and either frame is meaningful when both are due.
async fn next_frame(
    rx: &mut tokio::sync::broadcast::Receiver<RtEvent>,
    heartbeat: &mut tokio::time::Interval,
) -> Option<(String, String)> {
    tokio::select! {
        recv = rx.recv() => match recv {
            Ok(event) => Some((
                event.event_name().to_string(),
                serde_json::to_string(&event)
                    .unwrap_or_else(|e| format!("{{\"error\":\"{e}\"}}")),
            )),
            Err(RecvError::Lagged(skipped)) => Some((
                "resync".to_string(),
                serde_json::json!({"skipped": skipped, "ts": chrono::Utc::now().to_rfc3339()})
                    .to_string(),
            )),
            Err(RecvError::Closed) => None,
        },
        _ = heartbeat.tick() => Some((
            "heartbeat".to_string(),
            serde_json::json!({"ts": chrono::Utc::now().to_rfc3339()}).to_string(),
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::events::EventBus;
    use crate::model::{Category, Finding, FindingStatus, Impact, Severity};
    use std::time::Duration;

    fn event(n: u64) -> RtEvent {
        RtEvent::FindingNew {
            finding: Finding {
                id: format!("f-{n}"),
                source: "syslog".into(),
                category: Category::Other,
                severity: Severity::Info,
                impact: Impact::None,
                summary: format!("event {n}"),
                evidence: vec![],
                recommended_action: String::new(),
                confidence: 0.5,
                status: FindingStatus::Open,
                created_at: "2027-01-01T00:00:00Z".into(),
                updated_at: "2027-01-01T00:00:00Z".into(),
            },
        }
    }

    fn conn(
        bus: &EventBus,
    ) -> (
        tokio::sync::broadcast::Receiver<RtEvent>,
        tokio::time::Interval,
    ) {
        (
            bus.subscribe(),
            // Long enough that a stray heartbeat cannot race the assertions.
            tokio::time::interval(Duration::from_secs(3600)),
        )
    }

    #[tokio::test]
    async fn streams_events_in_order() {
        let bus = EventBus::new(4);
        let (mut rx, mut hb) = conn(&bus);
        bus.publish(event(1));
        bus.publish(event(2));
        let (name, data) =
            tokio::time::timeout(Duration::from_secs(5), next_frame(&mut rx, &mut hb))
                .await
                .unwrap()
                .unwrap();
        assert_eq!(name, "finding_new");
        let data: serde_json::Value = serde_json::from_str(&data).unwrap();
        assert_eq!(data["finding"]["id"], "f-1");
        let (name, _) = tokio::time::timeout(Duration::from_secs(5), next_frame(&mut rx, &mut hb))
            .await
            .unwrap()
            .unwrap();
        assert_eq!(name, "finding_new");
    }

    #[tokio::test]
    async fn lagged_subscriber_gets_resync_instead_of_silent_gaps() {
        // Backlog of 1, three publishes, nothing read: the subscriber must
        // be told it missed events (resync) rather than silently skip them.
        let bus = EventBus::new(1);
        let (mut rx, mut hb) = conn(&bus); // subscribe before publishing
        for n in 0..3 {
            bus.publish(event(n));
        }
        let (name, data) =
            tokio::time::timeout(Duration::from_secs(5), next_frame(&mut rx, &mut hb))
                .await
                .unwrap()
                .unwrap();
        assert_eq!(name, "resync");
        let data: serde_json::Value = serde_json::from_str(&data).unwrap();
        assert_eq!(data["skipped"], 2);
        let (name, data) =
            tokio::time::timeout(Duration::from_secs(5), next_frame(&mut rx, &mut hb))
                .await
                .unwrap()
                .unwrap();
        assert_eq!(name, "finding_new");
        let data: serde_json::Value = serde_json::from_str(&data).unwrap();
        assert_eq!(data["finding"]["id"], "f-2");
    }

    #[tokio::test]
    async fn closed_bus_ends_the_stream() {
        let bus = EventBus::new(4);
        let (mut rx, mut hb) = conn(&bus);
        drop(bus); // last sender gone: recv resolves Closed
        assert!(
            tokio::time::timeout(Duration::from_secs(5), next_frame(&mut rx, &mut hb))
                .await
                .unwrap()
                .is_none()
        );
    }
}
