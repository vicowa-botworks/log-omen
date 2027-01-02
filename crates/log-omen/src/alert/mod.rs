//! Alert routing and sinks. The routing decision is made in
//! [`crate::detect::should_alert`] and applied with the per-finding cooldown
//! in [`router::route`]; sinks only deliver (PLAN.md §2.8). Telegram first
//! (the requirement). The producer side — the [`FindingHook`] that fires
//! `route` on lifecycle transitions — is [`hook::AlertHook`].

pub mod hook;
pub mod router;
pub mod telegram;

pub use hook::AlertHook;
pub use router::{route, Routed};
pub use telegram::TelegramSink;

/// A sink that can deliver one formatted alert. Implementations must never
/// panic on provider errors — an alert failure is logged and retried by the
/// scheduler, not fatal to the monitor.
pub trait AlertSink {
    fn send(&self, text: &str) -> impl std::future::Future<Output = crate::Result<()>> + Send;
}

/// Deliver one alert through any sink.
pub async fn dispatch<T: AlertSink + ?Sized>(sink: &T, text: &str) -> crate::Result<()> {
    sink.send(text).await
}
