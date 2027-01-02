//! The redaction boundary (D-0029, issue #8 scope 1), proven over the wire:
//! what a provider *actually receives* in the request body, not just what the
//! helper does to a string. Pattern per `tests/telegram_alerts.rs`: mockito,
//! exact-path matchers (mockito answers 501 to an unmatched request, so a
//! wrong path or body fails the test loudly instead of passing quietly).
//!
//! Coverage and its honest limit: the wire drives a loopback provider (the
//! only kind CI can serve), proving (a) the absent default redacts even on
//! loopback — a forgotten field is not a leak — and (b) `redact = false` is
//! honoured as a local opt-out. The remote-default decision
//! (`redaction_applies` on a non-loopback URL, and the load-time refusal of
//! `redact = false` there) is proven by the unit matrix and the refusal test
//! below — there is no non-loopback endpoint to serve in CI, and the entry
//! says so rather than pretending otherwise.

use log_omen::config::ProviderConfig;
use log_omen::llm::openai::OpenAiClient;

/// Credential-shaped, and long enough that the OpenAI-style and key=value
/// patterns in `llm::redact_secrets` both match it — if redaction runs, this
/// is gone.
const SECRET: &str = "sk-keepme123456789abcde";
/// A line a log would plausibly carry: a credential in a key=value form.
fn line() -> String {
    format!("db password = \"{SECRET}\"")
}

fn provider(base_url: String, redact: Option<bool>) -> ProviderConfig {
    ProviderConfig {
        name: "wire".into(),
        base_url,
        model: "m".into(),
        api_key: None,
        timeout_secs: Some(5),
        max_batch_tokens: None,
        redact,
    }
}

/// The exact body the client must send: model, both prompt halves, and the
/// temperature — all of it, structurally compared. Exactness is what makes
/// the assertion strong: if the client redacted when it should not have (or
/// the reverse), the bodies differ, the mock does not match, mockito answers
/// 501, and the test fails — a secret surviving where it must not is
/// structurally impossible to wave through.
fn expected_body(user_content: &str) -> serde_json::Value {
    serde_json::json!({
        "model": "m",
        "messages": [
            {"role": "system", "content": log_omen::agent::SYSTEM_PROMPT},
            {"role": "user", "content": user_content},
        ],
        "temperature": 0.0,
    })
}

async fn mock_chat(api: &mut mockito::Server, body: &serde_json::Value) -> mockito::Mock {
    api.mock("POST", "/v1/chat/completions")
        .match_body(mockito::Matcher::Json(body.clone()))
        .with_status(200)
        .with_header("content-type", "application/json")
        .with_body(r#"{"choices":[{"message":{"content":"ok"}}]}"#)
        .create_async()
        .await
}

#[tokio::test]
async fn absent_redacts_even_on_loopback() {
    let mut api = mockito::Server::new_async().await;
    // The knob absent — the shape every existing config has — takes the
    // safe side even for a loopback provider: a forgotten field is not a
    // leak (the tie-break D-0013 set, adopted by D-0029).
    let m = mock_chat(
        &mut api,
        &expected_body(&log_omen::llm::redact_secrets(&line())),
    )
    .await;

    let client = OpenAiClient::new(provider(format!("{}/v1", api.url()), None), None);
    let reply = client
        .chat(log_omen::agent::SYSTEM_PROMPT, &line())
        .await
        .unwrap();
    assert_eq!(reply, "ok");
    m.assert_async().await;
}

#[tokio::test]
async fn a_local_opt_out_keeps_the_line() {
    let mut api = mockito::Server::new_async().await;
    // The expected body carries the secret verbatim: `redact = false` on a
    // loopback provider is the one configuration that keeps, and the wire
    // proves the client honours it (keeps on a remote provider are refused
    // at load — see the test below).
    let m = mock_chat(&mut api, &expected_body(&line())).await;

    let client = OpenAiClient::new(provider(format!("{}/v1", api.url()), Some(false)), None);
    let reply = client
        .chat(log_omen::agent::SYSTEM_PROMPT, &line())
        .await
        .unwrap();
    assert_eq!(reply, "ok");
    m.assert_async().await;
}

#[tokio::test]
async fn a_refused_configuration_never_reaches_the_wire() {
    // The load-time refusal (config.rs) is the first half of the boundary:
    // redact = false on a remote provider is not a configuration the client
    // can even be built from a loaded config. The client-side coercion
    // (llm::redaction_applies) is the second half; both are unit-proven —
    // this test pins that the two halves agree on the remote URL shape.
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("config.toml");
    std::fs::write(
        &path,
        r#"
[[llm.provider]]
name = "remote"
base_url = "https://api.example.com/v1"
model = "gpt-4o"
redact = false
"#,
    )
    .unwrap();
    assert!(log_omen::config::Config::load(&path).is_err());
    // ...and the coercion agrees: a remote provider redacts whatever the knob says.
    let p = provider("https://api.example.com/v1".into(), Some(false));
    assert!(log_omen::llm::redaction_applies(&p));
}
