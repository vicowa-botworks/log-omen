//! M5's producer-side proof (issue #6): a lifecycle transition through the
//! real store fires alert routing. A critical fixture finding reaches the
//! Bot API — mocked, because tests never touch the real network — with the
//! exact alert text, exactly once; the finding's next transition is
//! suppressed by the durable cooldown; a below-threshold finding never pages
//! and never claims. This is the exit criterion's CI-verifiable half — a
//! critical fixture finding arriving "in the test chat", against a mocked
//! Telegram API (the live send stays the operator's smoke step).

use std::sync::Arc;
use std::time::Duration;

use log_omen::alert::{AlertHook, TelegramSink};
use log_omen::detect::format_alert;
use log_omen::model::{Category, Finding, FindingStatus, Impact, Severity};
use log_omen::state::State;

const TOKEN: &str = "m5:token";
const CHAT: &str = "42";

/// The window a delivered — or wrongly delivered — message needs to land on
/// the mocked API. The routing runs on a spawned task (the hook contract is
/// synchronous), and localhost round-trips to the mock measure in single
/// digits of milliseconds; this is two orders of magnitude above that, and
/// an assertion that misses its window fails rather than passing quietly.
const DELIVERY_WINDOW: Duration = Duration::from_millis(250);

fn fixture(id: &str, severity: Severity, impact: Impact, summary: &str) -> Finding {
    Finding {
        id: id.into(),
        source: "auth".into(),
        category: Category::Intrusion,
        severity,
        impact,
        summary: summary.into(),
        evidence: vec!["evidence line".into()],
        recommended_action: "r".into(),
        confidence: 0.9,
        status: FindingStatus::Open,
        created_at: String::new(),
        updated_at: String::new(),
    }
}

fn hook_for(state: &Arc<State>, api_url: &str) -> AlertHook {
    AlertHook::new(
        Arc::clone(state),
        TelegramSink::with_api_base(TOKEN.into(), CHAT.into(), api_url.into()),
        Severity::Crit,
    )
}

/// Wait for the spawned routing to land its request on the mock, bounded:
/// the mock's default expectation is exactly one hit, so `matched()` flips
/// true when the alert arrives and stays false forever if it never does.
async fn wait_for_delivery(m: &mockito::Mock) {
    let deadline = tokio::time::Instant::now() + Duration::from_secs(5);
    while !m.matched() {
        assert!(
            tokio::time::Instant::now() < deadline,
            "the alert never reached the Bot API"
        );
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
}

#[tokio::test]
async fn critical_transition_pages_once_and_the_next_transition_is_cooled_down() {
    let state = Arc::new(State::open(None).unwrap());
    let f = fixture(
        "f-crit",
        Severity::Crit,
        Impact::None,
        "brute force success",
    );
    state.insert_finding(&f).unwrap();
    // The expected wire text is read back from the store, so the assertion
    // cannot drift from what routing actually formats for the stored row.
    let stored = state.get_finding(f.id.as_str()).unwrap().unwrap();
    let expected_text = format_alert(&stored);

    let mut api = mockito::Server::new_async().await;
    let m = api
        .mock("POST", format!("/bot{TOKEN}/sendMessage").as_str())
        .match_body(mockito::Matcher::Json(serde_json::json!({
            "chat_id": CHAT,
            "text": expected_text,
            "disable_web_page_preview": true,
        })))
        .with_status(200)
        .create_async()
        .await;

    let hook = hook_for(&state, &api.url());
    state
        .transition_finding(f.id.as_str(), FindingStatus::Acknowledged, Some(&hook))
        .unwrap();

    // The transition fired the routing, and the alert arrived: exactly one
    // request, carrying the exact alert text.
    wait_for_delivery(&m).await;
    m.assert_async().await;

    // One incident is one message: the next transition spawns routing
    // again, the durable claim refuses it, and nothing new lands. The
    // default expectation is exactly 1, so a second request would fail the
    // assert below.
    state
        .transition_finding(f.id.as_str(), FindingStatus::Resolved, Some(&hook))
        .unwrap();
    tokio::time::sleep(DELIVERY_WINDOW).await;
    m.assert_async().await;
}

#[tokio::test]
async fn below_threshold_transition_never_pages_and_never_claims() {
    let state = Arc::new(State::open(None).unwrap());
    let f = fixture(
        "f-quiet",
        Severity::Warning,
        Impact::None,
        "ssh reconnect noise",
    );
    state.insert_finding(&f).unwrap();

    let mut api = mockito::Server::new_async().await;
    let m = api
        .mock("POST", format!("/bot{TOKEN}/sendMessage").as_str())
        .with_status(200)
        .create_async()
        .await;

    let hook = hook_for(&state, &api.url());
    state
        .transition_finding(f.id.as_str(), FindingStatus::Acknowledged, Some(&hook))
        .unwrap();

    // The window a delivery would need: none arrives. (The rule refuses
    // before the claim, so nothing was claimed either — that half is pinned
    // by the router's own unit test, and `alert_claimed` is a test-only
    // helper the integration target cannot see.)
    tokio::time::sleep(DELIVERY_WINDOW).await;
    assert!(!m.matched(), "a below-threshold finding must never page");
}
