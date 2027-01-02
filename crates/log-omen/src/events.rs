//! Runtime event bus for the web live feed (M4, issue #5).
//!
//! The SSE endpoint at `/api/events` is the only consumer; producers are
//! state-mutation points. Emission lives with the mutator
//! ([`crate::state::State::insert_finding`]) rather than with callers, so no
//! caller can forget to emit: when the M3 detection loop (issue #4) persists
//! findings, they surface live with no additional wiring on this side.
//!
//! `tokio::sync::broadcast` is the right shape here: `send` is synchronous
//! and non-blocking — which fits [`crate::state::State`], a sync mutex-held
//! store — and a subscriber that falls behind gets `RecvError::Lagged`
//! instead of stalling the producer. The SSE handler turns lag into a
//! `resync` event so the UI re-fetches instead of silently missing events.

use serde::Serialize;
use tokio::sync::broadcast::{Receiver, Sender};

use crate::model::Finding;

/// One runtime state change, streamed to every connected UI.
///
/// The event name rides in the SSE `event:` field (see [`RtEvent::event_name`]);
/// the payload carries the data. `FindingNew` has a live producer today; the
/// other two fix the event contract now so the UI and the producers that land
/// later (issue #4's lifecycle mutator, M6's rule proposals) agree on shapes.
#[derive(Debug, Clone, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum RtEvent {
    /// A finding was durably persisted. Producer: `State::insert_finding`.
    FindingNew { finding: Finding },
    /// A finding's lifecycle status changed. Contract fixed here; the
    /// producer arrives with the M3 lifecycle mutator (issue #4).
    FindingStatusChanged {
        id: String,
        source: String,
        from: String,
        to: String,
    },
    /// The detection loop proposed a new filter rule. Contract fixed here;
    /// the producer arrives with M6.
    RuleProposed {
        source: Option<String>,
        kind: String,
        pattern: String,
        justification: Option<String>,
    },
}

impl RtEvent {
    /// SSE event name; the UI switches on this.
    pub fn event_name(&self) -> &'static str {
        match self {
            RtEvent::FindingNew { .. } => "finding_new",
            RtEvent::FindingStatusChanged { .. } => "finding_status_changed",
            RtEvent::RuleProposed { .. } => "rule_proposed",
        }
    }
}

/// Cloneable publisher/subscriber pair over one broadcast channel.
#[derive(Clone)]
pub struct EventBus {
    tx: Sender<RtEvent>,
}

impl EventBus {
    /// `capacity` is the per-subscriber backlog. A UI that falls further
    /// behind than this is lagged and resyncs on its next read (D-0021).
    pub fn new(capacity: usize) -> Self {
        let (tx, _rx) = tokio::sync::broadcast::channel(capacity);
        Self { tx }
    }

    /// Publish to every subscriber. No subscribers is the normal state when
    /// no UI is connected: nothing to deliver, nothing to do. Per-receiver
    /// lag is surfaced at `recv` time, not here.
    pub fn publish(&self, event: RtEvent) {
        let _ = self.tx.send(event);
    }

    /// Subscribe to runtime events. Each receiver gets its own backlog of
    /// `capacity` events.
    pub fn subscribe(&self) -> Receiver<RtEvent> {
        self.tx.subscribe()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn event() -> RtEvent {
        RtEvent::FindingNew {
            finding: Finding {
                id: "f-1".into(),
                source: "syslog".into(),
                category: crate::model::Category::Intrusion,
                severity: crate::model::Severity::Err,
                impact: crate::model::Impact::None,
                summary: "ssh failure".into(),
                evidence: vec![],
                recommended_action: String::new(),
                confidence: 0.5,
                status: crate::model::FindingStatus::Open,
                created_at: "2027-01-01T00:00:00Z".into(),
                updated_at: "2027-01-01T00:00:00Z".into(),
            },
        }
    }

    #[test]
    fn publish_reaches_subscribers() {
        let bus = EventBus::new(4);
        let mut rx = bus.subscribe();
        bus.publish(event());
        match rx.try_recv() {
            Ok(RtEvent::FindingNew { finding }) => assert_eq!(finding.source, "syslog"),
            other => panic!("expected finding_new, got {other:?}"),
        }
    }

    #[test]
    fn event_names_match_the_ui_contract() {
        assert_eq!(event().event_name(), "finding_new");
        assert_eq!(
            RtEvent::FindingStatusChanged {
                id: "i".into(),
                source: "s".into(),
                from: "open".into(),
                to: "acknowledged".into()
            }
            .event_name(),
            "finding_status_changed"
        );
        assert_eq!(
            RtEvent::RuleProposed {
                source: None,
                kind: "regex".into(),
                pattern: "x".into(),
                justification: None
            }
            .event_name(),
            "rule_proposed"
        );
    }

    #[test]
    fn slow_subscriber_lags_instead_of_stalling_the_producer() {
        // The contract the SSE handler relies on: a receiver that reads too
        // late still lets publish() succeed, and learns it missed events via
        // Lagged — which the handler converts to a resync. Measured order:
        // the oldest slot is overwritten, so the lag report comes first,
        // then the events that still fit the backlog.
        let bus = EventBus::new(2);
        let mut rx = bus.subscribe();
        for _ in 0..3 {
            bus.publish(event()); // must not block or error
        }
        assert!(matches!(
            rx.try_recv(),
            Err(tokio::sync::broadcast::error::TryRecvError::Lagged(1))
        ));
        assert!(matches!(rx.try_recv(), Ok(RtEvent::FindingNew { .. })));
        assert!(matches!(rx.try_recv(), Ok(RtEvent::FindingNew { .. })));
    }

    #[test]
    fn publish_without_subscribers_is_a_noop() {
        let bus = EventBus::new(2);
        bus.publish(event()); // no receiver: fine, not an error path
    }
}
