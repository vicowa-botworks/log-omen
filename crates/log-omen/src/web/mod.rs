//! Web server: axum, REST API + SSE, embedded UI (PLAN.md §2.9, D-0004).
//!
//! Loopback-first: a non-loopback bind requires an auth token and is refused
//! without one — enforced here at startup, not in the UI.

pub mod api;

use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::sync::Arc;

use axum::response::IntoResponse;
use axum::routing::get;
use axum::Router;
use rust_embed::RustEmbed;

use crate::config::Config;
use crate::state::State;

/// The UI is embedded into the binary: one artifact, no asset server,
/// versioned with the code (D-0004).
#[derive(RustEmbed)]
#[folder = "ui/"]
struct Ui;

pub struct WebState {
    pub config: Arc<Config>,
    pub state: Arc<State>,
    pub started_at: std::time::Instant,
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

/// Serve until shutdown.
pub async fn serve(config: Config, state: Arc<State>) -> crate::Result<()> {
    let addr = validate_listen(&config)?;
    let web = Arc::new(WebState {
        config: Arc::new(config),
        state,
        started_at: std::time::Instant::now(),
    });
    let app = router(web);
    let listener = tokio::net::TcpListener::bind(addr).await?;
    tracing::info!(%addr, "log-omen web server listening");
    axum::serve(listener, app)
        .with_graceful_shutdown(shutdown_signal())
        .await?;
    Ok(())
}

async fn shutdown_signal() {
    let ctrl_c = async {
        tokio::signal::ctrl_c().await.ok();
    };
    #[cfg(unix)]
    let terminate = async {
        match tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()) {
            Ok(mut s) => {
                s.recv().await;
            }
            Err(_) => std::future::pending().await,
        }
    };
    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();

    tokio::select! {
        _ = ctrl_c => {},
        _ = terminate => {},
    }
    tracing::info!("shutdown signal received");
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
