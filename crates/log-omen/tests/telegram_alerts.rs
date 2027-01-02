//! M5's wire proof (issue #6): `POST /api/alerts/test` through the real
//! router, the real handler, and the real [`TelegramSink`] — with the Bot
//! API mocked, because tests never touch the real network (D-0004's
//! egress discipline). This proves the endpoint is wired to the sink end
//! to end: the path the UI's test-send button drives. The routing decision
//! and the per-finding cooldown are proven in `alert::router`'s unit
//! tests (D-0024); this file proves the wire.

use std::sync::Arc;

use log_omen::alert::{telegram::TEST_ALERT_TEXT, TelegramSink};
use log_omen::config::Config;
use log_omen::state::State;
use log_omen::web::{self, WebState};

#[tokio::test]
async fn test_send_endpoint_reaches_the_bot_api_over_the_wire() {
    // The Bot API, mocked: exactly one sendMessage, carrying the probe.
    let mut api = mockito::Server::new_async().await;
    let m = api
        .mock("POST", "/botprobe:token/sendMessage")
        .match_body(mockito::Matcher::Json(serde_json::json!({
            "chat_id": "42",
            "text": TEST_ALERT_TEXT,
            "disable_web_page_preview": true,
        })))
        .with_status(200)
        .create_async()
        .await;

    let sink = TelegramSink::with_api_base("probe:token".into(), "42".into(), api.url());
    let web = Arc::new(WebState {
        config: Arc::new(Config::default()),
        state: Arc::new(State::open(None).unwrap()),
        events: log_omen::events::EventBus::new(4),
        started_at: std::time::Instant::now(),
        telegram: Some(Arc::new(sink)),
    });
    let app = web::router(web);

    // Port 0: the OS picks a free port, so no fixed-port collision with
    // tests running in parallel on the same machine.
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        axum::serve(listener, app).await.unwrap();
    });

    let resp = reqwest::Client::new()
        .post(format!("http://{addr}/api/alerts/test"))
        .send()
        .await
        .unwrap();
    assert!(resp.status().is_success(), "status: {}", resp.status());
    let body: serde_json::Value = resp.json().await.unwrap();
    assert_eq!(body["ok"], serde_json::json!(true));
    // The probe really went out — once, with the exact wire shape.
    m.assert_async().await;
}
