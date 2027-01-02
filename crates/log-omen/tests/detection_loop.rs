//! M3's end-to-end proof (issue #4's exit criterion): a fixture log with a
//! known anomaly pattern yields the expected Finding, persisted in the
//! store with its full evidence chain, against a fixture provider — the
//! provider is mocked, tests never touch the network (D-0004's egress
//! discipline).
//!
//! The loop driven here is the daemon's: `scheduler::poll_once` over a real
//! `State`, with the M3 `AgentDetector` in the seam the M1 stub occupied.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use log_omen::agent::{AgentDetector, AlertProducer, SourceAgent};
use log_omen::alert::telegram::TelegramSink;
use log_omen::config::{FilterConfig, ProviderConfig, SourceConfig, SourceKind};
use log_omen::llm::openai::OpenAiClient;
use log_omen::model::{Category, FindingStatus, Impact, Severity};
use log_omen::scheduler;
use log_omen::state::State;

/// The one signal line in the fixture: the anomaly the provider will name.
const OOM_LINE: &str = "Jan  1 00:00:09 host kernel: Out of memory: Killed process 9246 (postgres) total-vm:1048576kB, anon-rss:921600kB";

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(name)
}

/// Copy a fixture log into the tempdir; tests mutate the copy, never the
/// fixture, so every test starts from the same bytes.
fn working_copy(dir: &tempfile::TempDir, name: &str) -> PathBuf {
    let dest = dir.path().join(name);
    std::fs::copy(fixture(name), &dest).unwrap();
    dest
}

fn file_source(name: &str, path: &Path) -> SourceConfig {
    SourceConfig {
        name: name.into(),
        kind: SourceKind::File,
        path: Some(path.into()),
        ..Default::default()
    }
}

fn provider_at(base_url: &str) -> ProviderConfig {
    ProviderConfig {
        name: "fixture".into(),
        base_url: base_url.to_string(),
        model: "fixture-model".into(),
        timeout_secs: Some(5),
        ..Default::default()
    }
}

/// The verdict the fixture provider answers with: the anomaly the fixture
/// log carries, categorized the way the prompt contract asks.
fn verdict_json() -> serde_json::Value {
    serde_json::json!({
        "is_anomaly": true,
        "category": "hardware",
        "severity": "crit",
        "summary": "OOM killer terminated postgres (pid 9246)",
        "evidence": [OOM_LINE],
        "impact": "downtime",
        "recommended_action": "raise the memory limit or reduce postgres's work",
        "confidence": 0.93,
    })
}

/// The wire envelope the OpenAI-compatible client reads, carrying `content`
/// verbatim (the client parses the verdict out of it itself).
fn chat_envelope(content: &str) -> String {
    serde_json::json!({"choices": [{"message": {"content": content}}]}).to_string()
}

fn detector_for(
    server_url: &str,
    cfg: &SourceConfig,
    state: Arc<State>,
    producer: AlertProducer,
) -> AgentDetector {
    let provider = provider_at(&format!("{server_url}/v1"));
    let client = OpenAiClient::new(provider.clone(), None);
    let engine = scheduler::engine_for(cfg, &FilterConfig::default());
    let agent = SourceAgent::new(cfg.clone(), client, provider, engine);
    AgentDetector::new(agent, state, 4096, producer)
}

/// A producer with no sink: routing is a no-op, so tests that only care
/// about the detection loop stay independent of the alert path.
fn producer_without_sink(state: Arc<State>) -> AlertProducer {
    AlertProducer::new(state, None, Severity::Crit)
}

#[tokio::test]
async fn fixture_anomaly_yields_the_expected_finding_end_to_end() {
    // The provider, mocked: exactly one chat completion, answering with the
    // fixture verdict.
    let mut server = mockito::Server::new_async().await;
    let m = server
        .mock("POST", "/v1/chat/completions")
        .with_status(200)
        .with_header("content-type", "application/json")
        .with_body(chat_envelope(&verdict_json().to_string()))
        .create_async()
        .await;

    let dir = tempfile::tempdir().unwrap();
    let path = working_copy(&dir, "anomaly-sample.log");
    let state = Arc::new(State::open(None).unwrap());
    let cfg = file_source("kern", &path);
    let mut engine = scheduler::engine_for(&cfg, &FilterConfig::default());
    let mut det = detector_for(
        &server.url(),
        &cfg,
        state.clone(),
        producer_without_sink(state.clone()),
    );

    // The fixture's two noise lines are builtin-suppressed (routine cron,
    // pam session bookkeeping); the OOM line survives to the detector.
    let report = scheduler::poll_once(&cfg, &state, &mut engine, &mut det)
        .await
        .unwrap();
    assert_eq!(report.lines_read, 3);
    assert_eq!(report.suppressed, 2);
    assert_eq!(report.kept, 1);
    assert!(report.checkpointed);

    // The exit criterion: the expected Finding, persisted, with its full
    // evidence chain.
    let findings = state.list_findings(10).unwrap();
    assert_eq!(findings.len(), 1);
    let f = &findings[0];
    assert_eq!(f.source, "kern");
    assert_eq!(f.category, Category::Hardware);
    assert_eq!(f.severity, Severity::Crit);
    assert_eq!(f.impact, Impact::Downtime);
    assert_eq!(f.summary, "OOM killer terminated postgres (pid 9246)");
    assert_eq!(f.evidence, vec![OOM_LINE.to_string()]);
    assert_eq!(f.status, FindingStatus::Open);
    assert!((f.confidence - 0.93).abs() < 1e-9);
    assert!(!f.recommended_action.is_empty());

    // The provider was called exactly once for the one batch.
    m.assert_async().await;

    // A second poll is idle: the checkpoint advanced, nothing re-analyzed.
    let r2 = scheduler::poll_once(&cfg, &state, &mut engine, &mut det)
        .await
        .unwrap();
    assert_eq!(r2.lines_read, 0);
    assert!(!r2.checkpointed);
}

#[tokio::test]
async fn malformed_answer_is_quarantined_with_both_replies() {
    // The provider answers wrongly, twice: the retry-once policy (D-0013)
    // fires, then the batch is quarantined — never guessed at.
    let mut server = mockito::Server::new_async().await;
    let m = server
        .mock("POST", "/v1/chat/completions")
        .with_status(200)
        .with_header("content-type", "application/json")
        .with_body(chat_envelope("Sorry, I cannot analyze that log line."))
        .expect(2) // the call and its single retry
        .create_async()
        .await;

    let dir = tempfile::tempdir().unwrap();
    let path = working_copy(&dir, "anomaly-sample.log");
    let state = Arc::new(State::open(None).unwrap());
    let cfg = file_source("kern", &path);
    let mut engine = scheduler::engine_for(&cfg, &FilterConfig::default());
    let mut det = detector_for(
        &server.url(),
        &cfg,
        state.clone(),
        producer_without_sink(state.clone()),
    );

    // A malformed answer is durably handled: the cycle is Ok, the
    // checkpoint may advance.
    let report = scheduler::poll_once(&cfg, &state, &mut engine, &mut det)
        .await
        .unwrap();
    assert!(report.checkpointed);

    assert!(state.list_findings(10).unwrap().is_empty());
    let q = state.list_quarantine().unwrap();
    assert_eq!(q.len(), 1);
    assert_eq!(q[0].source, "kern");
    assert_eq!(q[0].lines, vec![OOM_LINE.to_string()]);
    assert_eq!(
        q[0].replies,
        vec![
            "Sorry, I cannot analyze that log line.".to_string(),
            "Sorry, I cannot analyze that log line.".to_string()
        ]
    );
    assert!(q[0].reviewed_at.is_none());

    // Exactly two provider calls: the original and the one retry.
    m.assert_async().await;
}

#[tokio::test]
async fn provider_outage_buffers_the_range_and_recovers_without_a_storm() {
    // Two failed polls' worth of 500s, then the recovered provider — and
    // a telegram sink watching the episode's alerts (PLAN.md §2.5:
    // "buffer + alert once", never a retry storm).
    let mut server = mockito::Server::new_async().await;
    let down = server
        .mock("POST", "/v1/chat/completions")
        .with_status(500)
        .with_body("upstream exploded")
        .expect(2)
        .create_async()
        .await;
    let up = server
        .mock("POST", "/v1/chat/completions")
        .with_status(200)
        .with_header("content-type", "application/json")
        .with_body(chat_envelope(&verdict_json().to_string()))
        .expect(1)
        .create_async()
        .await;

    let mut api = mockito::Server::new_async().await;
    // The episode alert: one per episode, whatever the probe count.
    let tm_episode = api
        .mock("POST", "/bottok/sendMessage")
        .with_status(200)
        .with_body("{\"ok\":true}")
        .match_body(mockito::Matcher::Regex("unreachable".into()))
        .expect(1)
        .create_async()
        .await;
    // The recovery's birth alert.
    let tm_birth = api
        .mock("POST", "/bottok/sendMessage")
        .with_status(200)
        .with_body("{\"ok\":true}")
        .match_body(mockito::Matcher::Regex("OOM killer terminated".into()))
        .expect(1)
        .create_async()
        .await;

    let dir = tempfile::tempdir().unwrap();
    let path = working_copy(&dir, "anomaly-sample.log");
    let state = Arc::new(State::open(None).unwrap());
    let cfg = file_source("kern", &path);
    let mut engine = scheduler::engine_for(&cfg, &FilterConfig::default());
    let sink = Arc::new(TelegramSink::with_api_base(
        "tok".into(),
        "123".into(),
        api.url(),
    ));
    let producer = AlertProducer::new(state.clone(), Some(sink), Severity::Crit);
    let mut det = detector_for(&server.url(), &cfg, state.clone(), producer);

    // Poll 1: the provider is down. The poll fails; the checkpoint is NOT
    // written — the source's unread delta is the buffer. The episode's
    // alert fires.
    let e1 = scheduler::poll_once(&cfg, &state, &mut engine, &mut det)
        .await
        .unwrap_err();
    assert!(
        format!("{e1}").contains("500"),
        "error names the status: {e1}"
    );
    assert!(state.get_checkpoint("kern").unwrap().is_none());
    assert!(det.in_outage());
    assert!(tm_episode.matched());

    // Poll 2: the same range re-read (checkpoint untouched), one probe —
    // a probe per cadence, never a storm. The episode's alert is already
    // delivered: no second send.
    let _e2 = scheduler::poll_once(&cfg, &state, &mut engine, &mut det)
        .await
        .unwrap_err();
    assert!(state.get_checkpoint("kern").unwrap().is_none());
    assert!(det.in_outage());
    assert!(tm_episode.matched());

    // Poll 3: the provider recovered. The buffered range is analyzed, the
    // finding lands, its birth alert routes, the checkpoint advances, the
    // episode closes.
    let r3 = scheduler::poll_once(&cfg, &state, &mut engine, &mut det)
        .await
        .unwrap();
    assert!(r3.checkpointed);
    assert!(!det.in_outage());
    assert_eq!(state.list_findings(10).unwrap().len(), 1);
    assert!(state.get_checkpoint("kern").unwrap().is_some());
    assert!(tm_birth.matched());

    // Exactly two probes during the outage, exactly one recovery call,
    // exactly one episode alert, exactly one birth alert.
    down.assert_async().await;
    up.assert_async().await;
    tm_episode.assert_async().await;
    tm_birth.assert_async().await;
}

#[tokio::test]
async fn critical_finding_alerts_at_birth_over_the_wire() {
    // The provider's verdict clears the routing threshold (crit ≥ the
    // configured minimum): the finding's birth must deliver one message.
    let mut server = mockito::Server::new_async().await;
    let m = server
        .mock("POST", "/v1/chat/completions")
        .with_status(200)
        .with_header("content-type", "application/json")
        .with_body(chat_envelope(&verdict_json().to_string()))
        .expect(1)
        .create_async()
        .await;

    let mut api = mockito::Server::new_async().await;
    let tm = api
        .mock("POST", "/bottok/sendMessage")
        .with_status(200)
        .with_body("{\"ok\":true}")
        .match_body(mockito::Matcher::Regex(
            "OOM killer terminated postgres \\(pid 9246\\)".into(),
        ))
        .expect(1)
        .create_async()
        .await;

    let dir = tempfile::tempdir().unwrap();
    let path = working_copy(&dir, "anomaly-sample.log");
    let state = Arc::new(State::open(None).unwrap());
    let cfg = file_source("kern", &path);
    let mut engine = scheduler::engine_for(&cfg, &FilterConfig::default());
    let sink = Arc::new(TelegramSink::with_api_base(
        "tok".into(),
        "123".into(),
        api.url(),
    ));
    let producer = AlertProducer::new(state.clone(), Some(sink), Severity::Crit);
    let mut det = detector_for(&server.url(), &cfg, state.clone(), producer);

    let report = scheduler::poll_once(&cfg, &state, &mut engine, &mut det)
        .await
        .unwrap();
    assert!(report.checkpointed);
    assert_eq!(state.list_findings(10).unwrap().len(), 1);

    // The birth alert landed on the wire — route_birth is awaited inline,
    // so by the time the poll returned the send had completed.
    tm.assert_async().await;
    m.assert_async().await;
}

#[tokio::test]
async fn below_threshold_finding_stays_in_the_ui() {
    // A verdict below the routing threshold with a non-alerting impact:
    // the finding persists for the UI, and no message is ever sent.
    let mut server = mockito::Server::new_async().await;
    let quiet_verdict = serde_json::json!({
        "is_anomaly": true,
        "category": "software",
        "severity": "info",
        "summary": "routine restart recorded",
        "evidence": [OOM_LINE],
        "impact": "none",
        "recommended_action": "none needed",
        "confidence": 0.4,
    });
    let m = server
        .mock("POST", "/v1/chat/completions")
        .with_status(200)
        .with_header("content-type", "application/json")
        .with_body(chat_envelope(&quiet_verdict.to_string()))
        .expect(1)
        .create_async()
        .await;

    let mut api = mockito::Server::new_async().await;
    // Created so any send would land here — and must not.
    let tm = api
        .mock("POST", "/bottok/sendMessage")
        .with_status(200)
        .with_body("{\"ok\":true}")
        .expect(1)
        .create_async()
        .await;

    let dir = tempfile::tempdir().unwrap();
    let path = working_copy(&dir, "anomaly-sample.log");
    let state = Arc::new(State::open(None).unwrap());
    let cfg = file_source("kern", &path);
    let mut engine = scheduler::engine_for(&cfg, &FilterConfig::default());
    let sink = Arc::new(TelegramSink::with_api_base(
        "tok".into(),
        "123".into(),
        api.url(),
    ));
    let producer = AlertProducer::new(state.clone(), Some(sink), Severity::Crit);
    let mut det = detector_for(&server.url(), &cfg, state.clone(), producer);

    let report = scheduler::poll_once(&cfg, &state, &mut engine, &mut det)
        .await
        .unwrap();
    assert!(report.checkpointed);
    assert_eq!(state.list_findings(10).unwrap().len(), 1);

    // route_birth was awaited inside the poll: any send would have landed
    // by now. None did — the finding stays in the UI.
    assert!(!tm.matched());
    m.assert_async().await;
}
