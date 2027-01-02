//! Alert routing (PLAN.md §2.8): lifecycle events in, at most one message
//! per finding out. The routing decision is [`crate::detect::should_alert`]
//! — severity at or above the configured minimum, or an impact in the
//! alerting set (data loss, exposure, downtime) — and the per-finding
//! cooldown is a durable claim in the state store, so one incident is one
//! message even across restarts (D-0002).
//!
//! The producer side — which lifecycle transition calls [`route`] — is the
//! detection loop's finding hook (issue #4); this module is the routing
//! mechanism that hook drives, and the sink is any [`AlertSink`].

use crate::alert::AlertSink;
use crate::detect;
use crate::model::{Finding, Severity};
use crate::state::State;

/// What routing did with one finding event.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Routed {
    /// The finding passed the routing rule, claimed its cooldown, and the
    /// sink delivered the formatted alert.
    Sent,
    /// The finding did not pass the routing rule: it stays in the UI only.
    NotRoutable,
    /// The finding already produced its one message for this incident.
    Cooldown,
}

/// Route one finding event through the routing rule, then — and only when
/// the finding has not already been alerted — claim its cooldown and
/// deliver the alert.
///
/// The ordering is the correctness argument: the claim is taken BEFORE the
/// send (insert-if-absent in the state store), so two concurrent routings
/// of one finding cannot both deliver and a restart cannot resurrect a
/// message. When delivery fails the claim is released and the error
/// propagates, so the next event for the same finding retries — "one
/// incident is one message" counts deliveries, and a failed send is not a
/// sent message.
pub async fn route<S: AlertSink + ?Sized>(
    state: &State,
    sink: &S,
    finding: &Finding,
    min_severity: Severity,
) -> crate::Result<Routed> {
    if !detect::should_alert(finding, min_severity) {
        return Ok(Routed::NotRoutable);
    }
    if !state.claim_alert(&finding.id)? {
        tracing::debug!(finding_id = %finding.id, "alert suppressed: finding already alerted");
        return Ok(Routed::Cooldown);
    }
    let text = detect::format_alert(finding);
    match crate::alert::dispatch(sink, &text).await {
        Ok(()) => {
            tracing::info!(finding_id = %finding.id, "alert delivered");
            Ok(Routed::Sent)
        }
        Err(e) => {
            // Release the claim: a failed delivery is not the one message.
            // A release failure leaves the claim stuck (the finding stays
            // suppressed) — loud enough to see, but the delivery error is
            // the primary signal and still propagates.
            if let Err(re) = state.release_alert(&finding.id) {
                tracing::warn!(
                    finding_id = %finding.id,
                    "could not release alert claim after failed delivery: {re}"
                );
            }
            Err(e)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Category, FindingStatus, Impact};
    use std::sync::Mutex;

    /// Records what was delivered; the routing tests assert on the log.
    #[derive(Default)]
    struct RecordingSink {
        messages: Mutex<Vec<String>>,
    }

    impl AlertSink for RecordingSink {
        async fn send(&self, text: &str) -> crate::Result<()> {
            self.messages.lock().unwrap().push(text.to_string());
            Ok(())
        }
    }

    /// A sink that always fails: exercises the claim-release path.
    struct FailingSink;

    impl AlertSink for FailingSink {
        async fn send(&self, _text: &str) -> crate::Result<()> {
            Err(crate::Error::Alert("sink down".into()))
        }
    }

    fn finding(id: &str, severity: Severity, impact: Impact) -> Finding {
        Finding {
            id: id.into(),
            source: "auth".into(),
            category: Category::Intrusion,
            severity,
            impact,
            summary: format!("critical event {id}"),
            evidence: vec!["e".into()],
            recommended_action: "r".into(),
            confidence: 0.9,
            status: FindingStatus::Open,
            created_at: String::new(),
            updated_at: String::new(),
            self_target: false,
        }
    }

    #[tokio::test]
    async fn critical_finding_is_routed_once_and_then_cooled_down() {
        let state = State::open(None).unwrap();
        let sink = RecordingSink::default();
        let f = finding("f-1", Severity::Crit, Impact::None);

        assert_eq!(
            route(&state, &sink, &f, Severity::Crit).await.unwrap(),
            Routed::Sent
        );
        // one incident is one message: the second event is suppressed, not
        // re-sent
        assert_eq!(
            route(&state, &sink, &f, Severity::Crit).await.unwrap(),
            Routed::Cooldown
        );
        let msgs = sink.messages.lock().unwrap();
        assert_eq!(msgs.len(), 1);
        assert!(msgs[0].contains("critical event f-1"));
    }

    #[tokio::test]
    async fn below_threshold_finding_never_routes_and_never_claims() {
        let state = State::open(None).unwrap();
        let sink = RecordingSink::default();
        let f = finding("f-2", Severity::Warning, Impact::None);

        assert_eq!(
            route(&state, &sink, &f, Severity::Crit).await.unwrap(),
            Routed::NotRoutable
        );
        assert!(sink.messages.lock().unwrap().is_empty());
        // nothing was claimed: a later event with the same id still routes
        assert!(!state.alert_claimed("f-2").unwrap());
    }

    #[tokio::test]
    async fn alerting_impact_routes_even_below_severity() {
        let state = State::open(None).unwrap();
        let sink = RecordingSink::default();
        let f = finding("f-3", Severity::Info, Impact::DataLoss);
        assert_eq!(
            route(&state, &sink, &f, Severity::Crit).await.unwrap(),
            Routed::Sent
        );
        assert_eq!(sink.messages.lock().unwrap().len(), 1);
    }

    #[tokio::test]
    async fn failed_delivery_releases_the_claim_for_retry() {
        let state = State::open(None).unwrap();
        let f = finding("f-4", Severity::Crit, Impact::None);
        let err = route(&state, &FailingSink, &f, Severity::Crit)
            .await
            .unwrap_err();
        assert!(format!("{err}").contains("sink down"));
        // the claim is gone: a retry later can deliver
        assert!(!state.alert_claimed("f-4").unwrap());
        let sink = RecordingSink::default();
        assert_eq!(
            route(&state, &sink, &f, Severity::Crit).await.unwrap(),
            Routed::Sent
        );
        assert_eq!(sink.messages.lock().unwrap().len(), 1);
    }
}
