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
    let counts = web.state.count_findings_by_status().unwrap_or_default();
    let total: i64 = counts.values().sum();
    Json(serde_json::json!({
        "version": crate::VERSION,
        "uptime_secs": web.started_at.elapsed().as_secs(),
        "listen": cfg.server.listen,
        "token_enabled": cfg.server.auth_token.is_some(),
        "sources": cfg.source.iter().map(|s| &s.name).collect::<Vec<_>>(),
        "findings": {
            "total": total,
            "open": counts.get("open").copied().unwrap_or(0),
            "acknowledged": counts.get("acknowledged").copied().unwrap_or(0),
            "resolved": counts.get("resolved").copied().unwrap_or(0),
            "dismissed": counts.get("dismissed").copied().unwrap_or(0),
        },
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

/// Source listing with live read state: config shapes each source, the
/// checkpoint shows how far the runtime has read it (`reading: null` = not
/// polled yet) (D-0022).
pub async fn sources(State(web): State<Arc<WebState>>) -> Json<serde_json::Value> {
    let cfg = &web.config;
    let checkpoints = web.state.list_checkpoints().unwrap_or_default();
    Json(serde_json::json!({
        "sources": cfg.source.iter().map(|s| {
            let cp = checkpoints.iter().find(|c| c.source == s.name);
            serde_json::json!({
                "name": s.name,
                "kind": format!("{:?}", s.kind).to_lowercase(),
                "path": s.path,
                "units": s.units,
                "severity_floor": s.severity_floor.map(|sev| sev.as_str()),
                "provider": s.provider,
                "auto_promote": s.auto_promote,
                "reading": cp.map(|c| serde_json::json!({
                    "inode": c.inode,
                    "offset": c.offset,
                    "cursor": c.cursor,
                    "last_ts": c.last_ts,
                })),
            })
        }).collect::<Vec<_>>(),
    }))
}

/// Provider listing, masks only: a key is write-only by construction (D-0005).
/// `used_by` names the sources routed to each provider.
pub async fn providers(State(web): State<Arc<WebState>>) -> Json<serde_json::Value> {
    let cfg = &web.config;
    Json(serde_json::json!({
        "default_provider": cfg.llm.default_provider,
        "providers": cfg.llm.provider.iter().map(|p| serde_json::json!({
            "name": p.name,
            "base_url": p.base_url,
            "model": p.model,
            "api_key": mask_opt(cfg.provider_key(p).as_deref()),
            "timeout_secs": p.timeout_secs,
            "max_batch_tokens": p.max_batch_tokens,
            "used_by": cfg.source.iter()
                .filter(|s| s.provider.as_deref() == Some(p.name.as_str()))
                .map(|s| &s.name)
                .collect::<Vec<_>>(),
        })).collect::<Vec<_>>(),
    }))
}

/// Findings list (newest first), optionally `?status=`-filtered. Real data
/// from the state store.
pub async fn findings(
    State(web): State<Arc<WebState>>,
    axum::extract::Query(params): axum::extract::Query<std::collections::HashMap<String, String>>,
) -> Json<serde_json::Value> {
    let limit = params
        .get("limit")
        .and_then(|v| v.parse().ok())
        .unwrap_or(200)
        .min(1000);
    match web
        .state
        .list_findings_filtered(params.get("status").map(String::as_str), limit)
    {
        Ok(list) => Json(serde_json::json!({"findings": list})),
        Err(e) => Json(serde_json::json!({"error": format!("{e}")})),
    }
}

/// Filter rules as one list: builtin rules (from code, `id: null`) plus
/// stored rows (learned/operator). M2 made the store the source of truth for
/// anything not builtin (D-0022).
pub async fn filters(State(web): State<Arc<WebState>>) -> Json<serde_json::Value> {
    let builtin: Vec<serde_json::Value> = crate::filter::builtin_rules()
        .unwrap_or_default()
        .iter()
        .map(|r| {
            serde_json::json!({
                "id": null,
                "source": r.source,
                "kind": format!("{:?}", r.kind).to_lowercase(),
                "pattern": r.pattern,
                "status": format!("{:?}", r.status).to_lowercase(),
                "author": format!("{:?}", r.author).to_lowercase(),
                "hits": r.hits,
                "justification": r.justification,
            })
        })
        .collect();
    let stored: Vec<serde_json::Value> = web
        .state
        .list_filters()
        .unwrap_or_default()
        .iter()
        .map(|r| {
            serde_json::json!({
                "id": r.id,
                "source": r.source,
                "kind": r.kind,
                "pattern": r.pattern,
                "status": r.status,
                "author": r.author,
                "hits": r.hits,
                "justification": r.justification,
            })
        })
        .collect();
    Json(serde_json::json!({
        "rules": builtin.into_iter().chain(stored).collect::<Vec<_>>(),
        "dedup_window_secs": web.config.filter.dedup_window_secs,
        "auto_promote_threshold": web.config.filter.auto_promote_threshold,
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

    fn web_state(telegram: Option<TelegramSink>) -> Arc<WebState> {
        Arc::new(WebState {
            config: Arc::new(crate::config::Config::default()),
            state: Arc::new(crate::state::State::open(None).unwrap()),
            events: EventBus::new(4),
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
