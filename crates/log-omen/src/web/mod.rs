//! Web server: axum, REST API + SSE, embedded UI (PLAN.md §2.9, D-0004).
//!
//! Loopback-first: a non-loopback bind requires an auth token and is refused
//! without one — enforced here at startup, not in the UI.

pub mod api;

use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::sync::Arc;

use axum::response::IntoResponse;
use axum::routing::{get, post};
use axum::Router;
use rust_embed::RustEmbed;
use tokio::sync::broadcast;

use crate::alert::TelegramSink;
use crate::config::Config;
use crate::events::EventBus;
use crate::state::State;

/// The UI is embedded into the binary: one artifact, no asset server,
/// versioned with the code (D-0004).
#[derive(RustEmbed)]
#[folder = "ui/"]
struct Ui;

pub struct WebState {
    pub config: Arc<Config>,
    pub state: Arc<State>,
    /// Runtime event bus behind `/api/events` (D-0021). The same bus the
    /// state store publishes through, so a persisted finding reaches every
    /// connected UI without a refresh.
    pub events: EventBus,
    pub started_at: std::time::Instant,
    /// The configured Telegram sink, if any: `None` when no chat id or no
    /// token is set, and `/api/alerts/test` refuses in that case rather
    /// than pretending to deliver.
    pub telegram: Option<Arc<TelegramSink>>,
}

/// Build the router. `config` drives the bind/token checks at serve time;
/// the routes themselves are pure.
pub fn router(web: Arc<WebState>) -> Router {
    Router::new()
        .route("/api/health", get(api::health))
        .route("/api/status", get(api::status))
        .route("/api/events", get(api::events))
        .route("/api/findings", get(api::findings))
        .route("/api/filters", get(api::filters))
        .route("/api/sources", get(api::sources))
        .route("/api/providers", get(api::providers))
        .route("/api/alerts/test", post(api::test_alert))
        .route("/ui/{*path}", get(ui_asset))
        .route("/", get(ui_index))
        .with_state(web)
}

/// Refuse unsafe binds before anything listens: non-loopback without a token
/// is a hard startup error, not a warning (PLAN.md §3).
pub fn validate_listen(config: &Config) -> crate::Result<SocketAddr> {
    let addr: SocketAddr = config
        .server
        .listen
        .parse()
        .map_err(|e| crate::Error::Web(format!("invalid listen address: {e}")))?;
    if !addr.ip().is_loopback() && config.server.auth_token.is_none() {
        return Err(crate::Error::Web(
            "refusing to bind a non-loopback address without server.auth_token".into(),
        ));
    }
    Ok(addr)
}

async fn ui_index() -> axum::response::Response {
    match Ui::get("index.html") {
        Some(f) => (
            [(axum::http::header::CONTENT_TYPE, "text/html; charset=utf-8")],
            f.data.into_owned(),
        )
            .into_response(),
        None => axum::http::StatusCode::NOT_FOUND.into_response(),
    }
}

async fn ui_asset(
    axum::extract::Path(asset): axum::extract::Path<String>,
) -> axum::response::Response {
    // Serve only from the embedded folder; no filesystem traversal by design.
    match Ui::get(&asset) {
        Some(f) => {
            let mime = match asset.rsplit('.').next() {
                Some("js") => "text/javascript; charset=utf-8",
                Some("css") => "text/css; charset=utf-8",
                _ => "application/octet-stream",
            };
            (
                [(axum::http::header::CONTENT_TYPE, mime)],
                f.data.into_owned(),
            )
                .into_response()
        }
        None => axum::http::StatusCode::NOT_FOUND.into_response(),
    }
}

/// Serve until the shutdown broadcast fires. The signal watching itself
/// lives in [`crate::scheduler::spawn_shutdown_watch`]: one signal path for
/// the whole process, so the source tasks' final flush and this server's
/// graceful drain are driven by the same event (D-0007).
pub async fn serve(
    config: Config,
    state: Arc<State>,
    events: EventBus,
    mut shutdown: broadcast::Receiver<()>,
) -> crate::Result<()> {
    let addr = validate_listen(&config)?;
    let telegram = config.telegram_sink().map(Arc::new);
    let web = Arc::new(WebState {
        config: Arc::new(config),
        state,
        events,
        started_at: std::time::Instant::now(),
        telegram,
    });
    let app = router(web);
    let listener = tokio::net::TcpListener::bind(addr).await?;
    tracing::info!(%addr, "log-omen web server listening");
    axum::serve(listener, app)
        .with_graceful_shutdown(async move {
            let _ = shutdown.recv().await;
            tracing::info!("web server draining connections");
        })
        .await?;
    Ok(())
}

/// Is this address safe to expose without a token? Used by tests and the
/// startup check.
pub fn is_loopback(addr: SocketAddr) -> bool {
    match addr.ip() {
        IpAddr::V4(v4) => v4 == Ipv4Addr::LOCALHOST || v4.is_loopback(),
        IpAddr::V6(v6) => v6.is_loopback(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loopback_bind_ok_without_token() {
        let mut cfg = Config::default();
        cfg.server.listen = "127.0.0.1:8787".into();
        assert!(validate_listen(&cfg).is_ok());
    }

    #[test]
    fn non_loopback_without_token_is_refused() {
        let mut cfg = Config::default();
        cfg.server.listen = "0.0.0.0:8787".into();
        assert!(validate_listen(&cfg).is_err());
    }

    #[test]
    fn non_loopback_with_token_ok() {
        let mut cfg = Config::default();
        cfg.server.listen = "192.168.1.50:8787".into();
        cfg.server.auth_token = Some("t".into());
        assert!(validate_listen(&cfg).is_ok());
    }

    #[test]
    fn invalid_listen_address_errors() {
        let mut cfg = Config::default();
        cfg.server.listen = "not-an-address".into();
        assert!(validate_listen(&cfg).is_err());
    }

    #[test]
    fn ui_is_embedded() {
        assert!(Ui::get("index.html").is_some(), "ui/index.html missing");
        assert!(Ui::get("app.js").is_some(), "ui/app.js missing");
    }

    #[test]
    fn is_loopback_classification() {
        assert!(is_loopback("127.0.0.1:1".parse().unwrap()));
        assert!(!is_loopback("192.168.1.2:1".parse().unwrap()));
    }
}
