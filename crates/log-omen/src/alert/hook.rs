//! The producer side of alert routing (issue #6, PLAN.md §2.7/§2.8): the M5
//! [`FindingHook`] implementation that fires [`route`] on every lifecycle
//! transition.
//!
//! The store fires hooks exactly once per transition, after the write is
//! durable, and never for a refused transition or a re-read (D-0017) — so
//! "routing fires on the lifecycle transitions, not on re-analysis" stays a
//! property of the store, and this hook is the implementation it drives.
//!
//! [`FindingHook::on_transition`] is synchronous by contract while routing
//! is async — the sink's send is I/O — so the hook clones the finding and
//! spawns the routing onto the current runtime. A failed delivery stays a
//! log line: [`route`] releases the claim on failure (D-0024), so a later
//! transition retries, and "one incident is one message" keeps counting
//! deliveries. With no runtime to spawn onto, the hook logs and drops —
//! the trait demands implementations never panic, and a transition that
//! stands must not take the process with it.

use std::sync::Arc;

use crate::alert::{route, TelegramSink};
use crate::model::{Finding, FindingStatus, Severity};
use crate::state::{FindingHook, State};

/// Routes every lifecycle transition through [`route`]: the routing rule
/// ([`crate::detect::should_alert`]) decides what pages, the durable
/// per-finding claim (D-0024) decides what already paged, and the sink
/// delivers. Built from the pieces every consumer already has: the state
/// store, the sink from `Config::telegram_sink` (the one construction path,
/// D-0025), and the floor from `telegram.min_severity`.
pub struct AlertHook {
    state: Arc<State>,
    sink: Arc<TelegramSink>,
    min_severity: Severity,
}

impl AlertHook {
    pub fn new(state: Arc<State>, sink: TelegramSink, min_severity: Severity) -> Self {
        Self {
            state,
            sink: Arc::new(sink),
            min_severity,
        }
    }
}

impl FindingHook for AlertHook {
    fn on_transition(&self, finding: &Finding, _from: FindingStatus) {
        // Every transition routes; the rule and the claim decide the outcome.
        // `from` is deliberately unused: the cooldown is per finding, not
        // per edge, so one incident pages once no matter how many moves it
        // makes through the lifecycle.
        if tokio::runtime::Handle::try_current().is_err() {
            tracing::warn!(
                finding_id = %finding.id,
                "no tokio runtime at transition; alert not routed"
            );
            return;
        }
        let finding = finding.clone();
        let state = Arc::clone(&self.state);
        let sink = Arc::clone(&self.sink);
        let min_severity = self.min_severity;
        tokio::spawn(async move {
            // route logs the outcome itself — delivery at info, suppression
            // at debug — so only the failure path needs a voice here.
            if let Err(e) = route(&state, &*sink, &finding, min_severity).await {
                tracing::warn!(finding_id = %finding.id, "alert routing failed: {e}");
            }
        });
    }
}
