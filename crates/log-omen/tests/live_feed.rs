//! Live-feed integration tests (M4, issue #5): the wire contract between
//! the state store, the event bus, and the browser, proven over real HTTP.
//!
//! The runtime path is driven at the seams the later milestones fill:
//! findings are persisted through the store exactly as the M3 detection
//! loop (issue #4) will persist them, and the SSE stream is read off the
//! wire exactly as the embedded UI reads it.

use std::sync::Arc;
use std::time::Duration;

use log_omen::config::Config;
use log_omen::events::EventBus;
use log_omen::model::{Category, Finding, FindingStatus, Impact, Severity};
use log_omen::state::State;
use log_omen::web::{self, WebState};
use tokio::io::{AsyncReadExt, AsyncWriteExt};

fn finding(id: &str, summary: &str) -> Finding {
    Finding {
        id: id.into(),
        source: "syslog".into(),
        category: Category::Intrusion,
        severity: Severity::Err,
        impact: Impact::None,
        summary: summary.into(),
        evidence: vec![],
        recommended_action: String::new(),
        confidence: 0.5,
        status: FindingStatus::Open,
        created_at: "2027-01-01T00:00:00Z".into(),
        updated_at: "2027-01-01T00:00:00Z".into(),
    }
}

/// Boot the router on an ephemeral loopback port; returns the base URL.
async fn spawn_web(state: Arc<State>, events: EventBus, config: Config) -> String {
    let web = Arc::new(WebState {
        config: Arc::new(config),
        state,
        events,
        started_at: std::time::Instant::now(),
        telegram: None,
    });
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        axum::serve(listener, web::router(web)).await.unwrap();
    });
    format!("http://{addr}")
}

async fn get_json(base: &str, path: &str) -> serde_json::Value {
    reqwest::get(format!("{base}{path}"))
        .await
        .unwrap()
        .json()
        .await
        .unwrap()
}

#[tokio::test]
async fn persisted_finding_streams_as_sse_finding_new() {
    // The production wiring (main.rs): one bus shared by the store and the
    // web server, so a persisted finding reaches the stream.
    let bus = EventBus::new(8);
    let state = Arc::new(State::open_with_events(None, bus.clone()).unwrap());
    let base = spawn_web(state.clone(), bus, Config::default()).await;

    // Connect the SSE stream before persisting: broadcast does not replay
    // to late subscribers, so the wire proof must be listening when the
    // event fires.
    let addr = base.trim_start_matches("http://");
    let mut stream = tokio::net::TcpStream::connect(addr).await.unwrap();
    stream
        .write_all(
            format!(
                "GET /api/events HTTP/1.1\r\nHost: {addr}\r\nAccept: text/event-stream\r\nConnection: close\r\n\r\n"
            )
            .as_bytes(),
        )
        .await
        .unwrap();

    // Wait for the response headers: the handler subscribes to the bus
    // before it builds the response, so headers are the signal that the
    // subscription exists. Inserting without this could race the
    // subscription, and broadcast would not replay the event.
    let head = tokio::time::timeout(Duration::from_secs(10), async {
        let mut head = Vec::new();
        loop {
            let mut b = [0u8; 1];
            let n = stream.read(&mut b).await.unwrap();
            assert!(n > 0, "connection closed before headers arrived");
            head.push(b[0]);
            if head.ends_with(b"\r\n\r\n") {
                break;
            }
        }
        head
    })
    .await
    .expect("no response headers within 10s");
    let head = String::from_utf8_lossy(&head);
    assert!(head.starts_with("HTTP/1.1 200"), "got: {head}");

    // Persist a finding the way the detection loop will (issue #4):
    // through the store, which publishes on the bus (D-0021).
    state
        .insert_finding(&finding("f-1", "ssh failure burst"))
        .unwrap();

    // Read until the finding_new frame arrives (or the deadline hits).
    let mut buf = String::new();
    let result = tokio::time::timeout(Duration::from_secs(10), async {
        let mut chunk = [0u8; 4096];
        loop {
            let n = stream.read(&mut chunk).await.unwrap();
            if n == 0 {
                break;
            }
            buf.push_str(&String::from_utf8_lossy(&chunk[..n]));
            if buf.contains("event: finding_new") && buf.contains("ssh failure burst") {
                break;
            }
        }
    })
    .await;
    assert!(
        result.is_ok(),
        "no finding_new frame within 10s; got: {buf}"
    );
    assert!(buf.contains("event: finding_new"), "got: {buf}");
    assert!(buf.contains("ssh failure burst"), "got: {buf}");

    // The findings API reflects the same row the stream announced.
    let body: serde_json::Value = reqwest::get(format!("{base}/api/findings"))
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(body["findings"][0]["id"], "f-1");
    assert_eq!(body["findings"][0]["source"], "syslog");
}

#[tokio::test]
async fn read_endpoints_report_live_state() {
    use log_omen::config::{ProviderConfig, SourceConfig, SourceKind};
    use log_omen::state::Checkpoint;

    let mut config = Config::default();
    config.source.push(SourceConfig {
        name: "syslog".into(),
        kind: SourceKind::File,
        path: Some("/var/log/syslog".into()),
        ..Default::default()
    });
    let provider = ProviderConfig {
        name: "local".into(),
        base_url: "http://127.0.0.1:11434/v1".into(),
        model: "llama3".into(),
        api_key: Some("super-secret".into()),
        ..Default::default()
    };
    config.llm.provider.push(provider);

    let bus = EventBus::new(8);
    let state = Arc::new(State::open_with_events(None, bus.clone()).unwrap());
    let base = spawn_web(state.clone(), bus, config).await;

    // sources: config shapes them; nothing polled yet → reading: null.
    let body = get_json(&base, "/api/sources").await;
    let src = &body["sources"][0];
    assert_eq!(src["name"], "syslog");
    assert_eq!(src["kind"], "file");
    assert!(src["reading"].is_null());

    // once a checkpoint exists, the read state shows up.
    state
        .save_checkpoint(&Checkpoint {
            source: "syslog".into(),
            inode: 7,
            offset: 4096,
            cursor: None,
            last_ts: None,
        })
        .unwrap();
    let body = get_json(&base, "/api/sources").await;
    assert_eq!(body["sources"][0]["reading"]["offset"], 4096);

    // providers: keys are write-only — mask only (D-0005).
    let body = get_json(&base, "/api/providers").await;
    let key = body["providers"][0]["api_key"].as_str().unwrap();
    assert_ne!(key, "super-secret", "secret leaked unmasked");
    assert!(key != "(not set)");

    // filters: builtin rules from code plus stored rows, as one list.
    let body = get_json(&base, "/api/filters").await;
    let rules = body["rules"].as_array().unwrap();
    assert!(
        rules
            .iter()
            .any(|r| r["author"] == "builtin" && r["id"].is_null()),
        "builtin rules missing: {rules:?}"
    );

    // findings: ?status= filters the lifecycle state.
    state.insert_finding(&finding("f-1", "ssh burst")).unwrap();
    let body = get_json(&base, "/api/findings?status=open").await;
    assert_eq!(body["findings"].as_array().unwrap().len(), 1);
    let body = get_json(&base, "/api/findings?status=resolved").await;
    assert_eq!(body["findings"].as_array().unwrap().len(), 0);
}
