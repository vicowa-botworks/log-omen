//! Per-source analysis sub-agents (PLAN.md §2.5).
//!
//! Each source gets a bounded tokio task owning its working context: rolling
//! summary, learned noise patterns, open findings, token budget. The M3 work
//! fills in what the skeleton deferred: batching within the provider's token
//! budget, the malformed-answer policy (retry once with the schema
//! re-stated, then quarantine), and egress redaction (D-0005).
//!
//! The runtime half lands with D-0018: [`AgentDetector`] is the detection
//! seam's real implementation ([`crate::scheduler::Detector`]) — batched
//! analysis, finding persistence, quarantine of malformed answers, and
//! provider-outage handling that holds the checkpoint (the source's unread
//! delta is the buffer, re-probed once per poll cycle).

use std::sync::Arc;

use crate::alert::telegram::TelegramSink;
use crate::config::{ProviderConfig, SourceConfig};
use crate::detect::Verdict;
use crate::filter::FilterEngine;
use crate::llm::openai::OpenAiClient;
use crate::model::{Finding, FindingStatus, LogLine, Severity};
use crate::state::{FindingHook, State};

/// What an agent sends the model: a batch of surviving lines plus the
/// source's standing context.
#[derive(Debug, Clone)]
pub struct AnalysisBatch {
    pub source: String,
    pub lines: Vec<LogLine>,
    /// Rolling summary of what this source has been doing (M6).
    pub context: String,
}

/// The prompt contract agents are held to. Kept here so the UI and tests can
/// show it verbatim.
pub const SYSTEM_PROMPT: &str = r#"You are a log analysis sub-agent for a Linux system monitor.
You receive log lines that already passed noise filtering. Decide whether they
indicate an anomaly. Answer with ONLY a JSON object:
{"is_anomaly": bool, "category": "software"|"hardware"|"misconfig"|"malware"|"intrusion"|"other",
 "severity": "info"|"notice"|"warning"|"err"|"crit"|"emergency",
 "summary": string, "evidence": [string], "impact": "data-loss"|"exposure"|"downtime"|"none",
 "recommended_action": string, "confidence": number}
Set impact to data-loss, exposure or downtime ONLY when the evidence supports it:
those trigger paging a human. Routine errors are severity err with impact none."#;

/// The schema re-statement appended to [`SYSTEM_PROMPT`] for the single
/// retry after a malformed answer (PLAN.md §2.5). A second malformed answer
/// is quarantined for review — the agent never guesses at one.
pub const RETRY_NOTE: &str = "Your previous answer could not be parsed as the required JSON object. Answer again with ONLY the JSON object, no prose and no markdown fences, matching exactly the schema given above.";

/// What one batch produced.
///
/// A parsed [`Verdict`], or a malformed answer that survived the single
/// retry (PLAN.md §2.5) and is quarantined for review: both raw replies
/// travel so the review sees what the model actually said. Provider-level
/// failures are transport `Err`s the caller buffers (PLAN.md §2.5: an
/// outage degrades to buffer + alert once); malformed answers are `Ok`,
/// because the provider answered — it answered wrongly.
#[derive(Debug)]
pub enum AnalysisOutcome {
    Verdict(Verdict),
    Malformed { replies: Vec<String> },
}

/// Rough token estimate for batching: ~4 bytes per token.
///
/// A tokenizer is a dependency this crate does not carry (D-0003's
/// dependency discipline), and the budget is a spend cap, not a precision
/// instrument. The estimate errs crude in both directions — CJK-heavy text
/// and emoji cost more tokens per UTF-8 byte than 1/4. Both are accepted:
/// the estimate only decides where batches break.
pub fn estimate_tokens(text: &str) -> usize {
    text.len().div_ceil(4)
}

/// Split surviving lines into batches whose estimated text stays within
/// the provider's `max_batch_tokens` budget (PLAN.md §2.5).
///
/// Greedy: lines accumulate while they fit; a line that overflows starts a
/// new batch. A single line over budget alone still forms its own batch —
/// a surviving line is signal, and dropping it to honour the budget would
/// be the worse failure; the budget caps spend per call, it does not veto
/// evidence. Empty input yields no batches.
pub fn batch_lines(lines: &[LogLine], max_batch_tokens: u32) -> Vec<Vec<LogLine>> {
    // u32 fits usize on every target this crate builds for (usize >= u32).
    let budget = max_batch_tokens as usize;
    let mut batches: Vec<Vec<LogLine>> = Vec::new();
    let mut current: Vec<LogLine> = Vec::new();
    let mut current_tokens = 0usize;
    for line in lines {
        let tokens = estimate_tokens(&line.raw);
        if !current.is_empty() && current_tokens + tokens > budget {
            batches.push(std::mem::take(&mut current));
            current_tokens = 0;
        }
        current.push(line.clone());
        current_tokens += tokens;
    }
    if !current.is_empty() {
        batches.push(current);
    }
    batches
}

/// The spend cap a provider gets when it omits `max_batch_tokens`: the
/// value [`ProviderConfig`]'s default documents (config.rs). D-0018.
pub const DEFAULT_MAX_BATCH_TOKENS: u32 = 4096;

/// The budget one batch of this provider's calls may estimate to: the
/// provider's own `max_batch_tokens`, or the documented default when unset.
pub fn budget_for(provider: &ProviderConfig) -> u32 {
    provider
        .max_batch_tokens
        .unwrap_or(DEFAULT_MAX_BATCH_TOKENS)
}

pub struct SourceAgent {
    pub config: SourceConfig,
    pub client: OpenAiClient,
    pub provider: ProviderConfig,
    engine: FilterEngine,
}

impl SourceAgent {
    pub fn new(
        config: SourceConfig,
        client: OpenAiClient,
        provider: ProviderConfig,
        engine: FilterEngine,
    ) -> Self {
        Self {
            config,
            client,
            provider,
            engine,
        }
    }

    /// Filter one line through this source's pipeline. `true` = worth an LLM
    /// look; `false` = suppressed or deduped (hits counted by the caller).
    pub fn admits(&mut self, line: &LogLine) -> bool {
        match self.engine.evaluate(line) {
            crate::filter::Verdict::Keep => true,
            crate::filter::Verdict::Suppressed { .. } | crate::filter::Verdict::Deduped => false,
        }
    }

    /// Build the user prompt for a batch.
    ///
    /// D-0005: credential-shaped strings are masked before egress unless
    /// the provider explicitly opts out (`redact = false`, for a local
    /// server that may keep them). The system prompt is a fixed constant
    /// and carries nothing to mask.
    fn build_user_prompt(&self, batch: &AnalysisBatch) -> String {
        let prompt = format!(
            "Source: {}\nRecent context: {}\nLines to analyze:\n{}",
            batch.source,
            batch.context,
            batch
                .lines
                .iter()
                .map(|l| l.raw.as_str())
                .collect::<Vec<_>>()
                .join("\n")
        );
        if self.provider.redact.unwrap_or(true) {
            crate::llm::redact_secrets(&prompt)
        } else {
            prompt
        }
    }

    /// Send a batch to the provider and parse the verdict, enforcing the
    /// malformed-answer policy (PLAN.md §2.5): on an unparseable reply,
    /// retry once with the schema re-stated; if the second reply is
    /// malformed too, quarantine it for review instead of guessing at it.
    pub async fn analyze_batch(&self, batch: &AnalysisBatch) -> crate::Result<AnalysisOutcome> {
        let user = self.build_user_prompt(batch);
        let reply = self.client.chat(SYSTEM_PROMPT, &user).await?;
        if let Some(verdict) = crate::detect::parse_verdict(&reply) {
            return Ok(AnalysisOutcome::Verdict(verdict));
        }
        let retry_system = format!("{SYSTEM_PROMPT}\n\n{RETRY_NOTE}");
        let retry_reply = self.client.chat(&retry_system, &user).await?;
        if let Some(verdict) = crate::detect::parse_verdict(&retry_reply) {
            return Ok(AnalysisOutcome::Verdict(verdict));
        }
        Ok(AnalysisOutcome::Malformed {
            replies: vec![reply, retry_reply],
        })
    }
}

/// The M3 detector: one source's analysis loop behind the scheduler's
/// `Detector` seam (D-0018). Per surviving batch: split within the
/// provider's spend cap, send it under the D-0013 policy (retry once with
/// the schema re-stated, then quarantine), and persist what comes back —
/// a [`crate::model::Finding`] for an anomaly, a quarantine row for a
/// malformed pair.
///
/// Durability is the poll loop's contract (D-0008): `observe` resolves
/// `Ok` only when every batch is durably handled — a finding, a quarantine
/// row, or proven clean — so the checkpoint that follows never skips an
/// unhandled range. A provider outage resolves `Err`: the checkpoint stays
/// untouched and the source's own unread delta is the buffer (PLAN.md
/// §2.5's "degrades to buffer"), re-probed once per poll cycle — a probe
/// per cadence, never a storm. The episode also carries PLAN.md's "alert
/// once": the first failed call of an episode fires the alert, a failed
/// send stays pending and is attempted again next cycle, and a delivered
/// one is never re-sent for the same episode (D-0040).
///
/// An anomaly finding is routed at birth (D-0040): the producer hook
/// drives PLAN.md §2.8's routing rule and the durable per-finding claim,
/// so one incident is one message. Delivery failure is logged and left to
/// the next lifecycle event — never propagated: failing the poll would
/// turn one undelivered alert into a re-analysis loop that grows a
/// duplicate finding per cycle.
///
/// Known replay cost, accepted: a failure after some batches persisted
/// replays those batches on the next cycle, duplicating their findings —
/// the same at-least-once cost D-0008 already accepts for crash replay.
pub struct AgentDetector {
    agent: SourceAgent,
    state: Arc<State>,
    budget: u32,
    alerts: AlertProducer,
    /// True between the first failed provider call of an outage and the
    /// first successful one after it.
    in_outage: bool,
    /// False while an outage episode is open and its alert has not yet been
    /// delivered: a failed send stays pending and the next cycle attempts
    /// it again — one attempt per cadence, never a storm.
    outage_alerted: bool,
}

impl AgentDetector {
    pub fn new(agent: SourceAgent, state: Arc<State>, budget: u32, alerts: AlertProducer) -> Self {
        Self {
            agent,
            state,
            budget,
            alerts,
            in_outage: false,
            outage_alerted: false,
        }
    }

    /// Whether this detector is currently holding a range for a provider
    /// outage (the once-per-episode state of D-0040 reads it).
    pub fn in_outage(&self) -> bool {
        self.in_outage
    }
}

impl crate::scheduler::Detector for AgentDetector {
    fn observe(&mut self, source: &str, lines: &[LogLine]) -> crate::scheduler::DetectorFuture<'_> {
        // Own the batch up front: the trait's elided lifetime ties the
        // returned future to the detector alone, so nothing the caller
        // owns may be captured by reference.
        let source = source.to_string();
        let lines = lines.to_vec();
        Box::pin(async move {
            for batch in batch_lines(&lines, self.budget) {
                let analysis = AnalysisBatch {
                    source: source.clone(),
                    lines: batch,
                    // The rolling per-source summary is M6's (PLAN.md
                    // §2.5); M3 sends the empty context.
                    context: String::new(),
                };
                let raws: Vec<String> = analysis.lines.iter().map(|l| l.raw.clone()).collect();
                match self.agent.analyze_batch(&analysis).await {
                    Ok(AnalysisOutcome::Verdict(verdict)) => {
                        self.in_outage = false;
                        self.outage_alerted = false;
                        if verdict.is_anomaly {
                            let finding = crate::detect::into_finding(&source, verdict);
                            self.state.insert_finding(&finding)?;
                            tracing::info!(
                                source = %source,
                                finding_id = %finding.id,
                                severity = %finding.severity,
                                "anomaly detected; finding persisted"
                            );
                            // The producer side of PLAN.md §2.8: the
                            // finding's birth drives routing — the rule and
                            // the durable claim decide, one incident one
                            // message. A delivery failure is logged by the
                            // producer, never propagated: failing the poll
                            // would turn one undelivered alert into a
                            // re-analysis loop that grows a duplicate
                            // finding per cycle (D-0040).
                            self.alerts.route_birth(&finding).await;
                        } else {
                            tracing::debug!(source = %source, lines = raws.len(), "batch analyzed: clean");
                        }
                    }
                    Ok(AnalysisOutcome::Malformed { replies }) => {
                        // The provider answered — wrongly. Both raw replies
                        // and the raw lines persist for review (D-0013);
                        // the cycle is durably handled and may checkpoint.
                        self.state.insert_quarantine(&source, &raws, &replies)?;
                        tracing::warn!(
                            source = %source,
                            "malformed answer survived the retry; batch quarantined for review"
                        );
                    }
                    Err(e) => {
                        if self.in_outage {
                            tracing::warn!(
                                source = %source,
                                "provider still unreachable; the range stays buffered"
                            );
                        } else {
                            self.in_outage = true;
                            self.outage_alerted = false;
                            tracing::error!(
                                source = %source,
                                "provider outage: holding the checkpoint — the source's unread delta is the buffer"
                            );
                        }
                        // PLAN.md §2.5's "buffer + alert once", never a
                        // retry storm: the episode's alert is attempted once
                        // per cycle until it lands (a failed send stays
                        // pending), and a delivered one is never re-sent for
                        // the same episode (D-0040).
                        if !self.outage_alerted {
                            let text = format!(
                                "log-omen: provider `{}` unreachable for source `{source}` — {e}. The checkpoint is held; the range will be analyzed when the provider answers. (one alert per outage episode)",
                                self.agent.provider.name
                            );
                            if self.alerts.deliver(&text).await {
                                self.outage_alerted = true;
                            }
                        }
                        return Err(e);
                    }
                }
            }
            Ok(())
        })
    }
}

/// The detection loop's producer side of alert routing (PLAN.md §2.8,
/// D-0040): the finding's birth and every lifecycle transition drive
/// [`crate::alert::route`], which applies the routing rule and the durable
/// per-finding claim — one incident is one message however many events
/// reach it. `alert/router.rs` states the mechanism; this is the hook that
/// drives it, which PR #15 (issue #6) explicitly deferred to the detection
/// loop.
///
/// Two entry points, one mechanism:
/// - the birth of a finding, awaited inline by [`AgentDetector`] right
///   after the insert;
/// - [`FindingHook::on_transition`], the store's post-transition fire
///   (D-0017). The hook is synchronous and routing is async, so the hook
///   spawns the routing on the current runtime; with no runtime to spawn
///   on it logs and drops — a transition outside tokio cannot be routed,
///   and the hook must not panic. No runtime call site exists yet: the
///   lifecycle's transition driver is M4's UI (D-0040), which passes this
///   hook to `transition_finding` and gets the wiring for free.
///
/// A failed delivery is logged, never propagated: [`route`] released the
/// claim, so the next lifecycle event retries — and failing the poll would
/// turn one undelivered alert into a re-analysis loop that grows a
/// duplicate finding per cycle.
pub struct AlertProducer {
    state: Arc<State>,
    sink: Option<Arc<TelegramSink>>,
    min_severity: Severity,
}

impl AlertProducer {
    pub fn new(state: Arc<State>, sink: Option<Arc<TelegramSink>>, min_severity: Severity) -> Self {
        Self {
            state,
            sink,
            min_severity,
        }
    }

    /// Route one finding's birth through the routing rule and the sink.
    /// Delivery failure is logged, not returned (see the type doc).
    pub async fn route_birth(&self, finding: &Finding) {
        let Some(sink) = &self.sink else {
            return; // no sink configured: findings stay in the UI
        };
        match crate::alert::route(&self.state, sink.as_ref(), finding, self.min_severity).await {
            Ok(crate::alert::Routed::NotRoutable) => {
                tracing::debug!(finding_id = %finding.id, "finding below the routing threshold; stays in the UI");
            }
            Ok(_) => {} // Sent and Cooldown are already traced by `route`
            Err(e) => {
                tracing::warn!(finding_id = %finding.id, "alert delivery failed; the claim is released and the next lifecycle event retries: {e}");
            }
        }
    }

    /// Deliver one plain-text alert (an outage episode's "alert once").
    /// `true` when there is nothing more to deliver: a sink delivered it,
    /// or no sink is configured and the episode is log-only. `false` means
    /// the send failed and the caller should attempt again next cycle.
    pub async fn deliver(&self, text: &str) -> bool {
        let Some(sink) = &self.sink else {
            return true;
        };
        match crate::alert::dispatch(sink.as_ref(), text).await {
            Ok(()) => true,
            Err(e) => {
                tracing::warn!("outage alert delivery failed; next cycle retries: {e}");
                false
            }
        }
    }
}

impl FindingHook for AlertProducer {
    fn on_transition(&self, finding: &Finding, from: FindingStatus) {
        let Some(sink) = self.sink.clone() else {
            return; // no sink configured: transitions stay in the UI
        };
        let state = self.state.clone();
        let min_severity = self.min_severity;
        let finding = finding.clone();
        match tokio::runtime::Handle::try_current() {
            Ok(handle) => {
                handle.spawn(async move {
                    match crate::alert::route(&state, sink.as_ref(), &finding, min_severity).await
                    {
                        Ok(_) => {} // Sent and Cooldown are already traced by `route`
                        Err(e) => tracing::warn!(finding_id = %finding.id, "transition alert delivery failed; the claim is released and the next lifecycle event retries: {e}"),
                    }
                });
            }
            Err(_) => tracing::warn!(
                finding_id = %finding.id,
                from = %from,
                "transition alert dropped: no tokio runtime to route on"
            ),
        }
    }
}

/// Spawn plan: one task per source with a bounded concurrency cap. The
/// source-task scheduler landed in M1 ([`crate::scheduler`]); the agent-level
/// spawn plan (this shape, with the cap enforced) lands with M3.
pub fn spawn_plan(sources: &[SourceConfig]) -> Vec<String> {
    sources.iter().map(|s| s.name.clone()).collect()
}

pub const MAX_CONCURRENT_AGENTS: usize = 4;

/// A handle bundle the scheduler keeps alive per agent (M1+).
#[derive(Clone)]
pub struct AgentHandle {
    pub name: Arc<str>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::SourceKind;
    use crate::model::{Category, Impact};

    fn test_engine() -> FilterEngine {
        FilterEngine::new(
            vec![crate::filter::FilterRule::build(
                None,
                crate::filter::RuleKind::Contains,
                "session opened",
                crate::filter::RuleStatus::Active,
                crate::filter::RuleAuthor::Builtin,
                None,
            )
            .unwrap()],
            std::time::Duration::from_secs(60),
        )
    }

    fn provider(redact: Option<bool>) -> ProviderConfig {
        ProviderConfig {
            name: "t".into(),
            base_url: "http://127.0.0.1:1/v1".into(),
            model: "m".into(),
            api_key: None,
            timeout_secs: Some(1),
            max_batch_tokens: None,
            redact,
        }
    }

    fn agent() -> SourceAgent {
        let p = provider(None);
        SourceAgent::new(
            SourceConfig {
                name: "auth".into(),
                kind: SourceKind::File,
                ..Default::default()
            },
            OpenAiClient::new(p.clone(), None),
            p,
            test_engine(),
        )
    }

    fn line(raw: &str) -> LogLine {
        LogLine {
            source: "auth".into(),
            raw: raw.into(),
            severity: None,
            timestamp: None,
            label: None,
        }
    }

    #[test]
    fn admits_noise_and_passes_signal() {
        let mut a = agent();
        let noise = line("pam: session opened for user x");
        let signal = line("sshd: Failed password for root");
        assert!(!a.admits(&noise));
        assert!(a.admits(&signal));
    }

    #[test]
    fn spawn_plan_names_every_source() {
        let cfgs = vec![
            SourceConfig {
                name: "a".into(),
                ..Default::default()
            },
            SourceConfig {
                name: "b".into(),
                ..Default::default()
            },
        ];
        assert_eq!(spawn_plan(&cfgs), vec!["a", "b"]);
        assert_eq!(MAX_CONCURRENT_AGENTS, 4);
    }

    #[test]
    fn batches_break_at_the_budget() {
        let lines: Vec<LogLine> = (0..10).map(|_| line(&"x".repeat(40))).collect();
        let batches = batch_lines(&lines, 25);
        // 40 bytes estimate to 10 tokens; a budget of 25 fits two lines
        // (20) and a third overflows into a new batch.
        assert_eq!(batches.len(), 5);
        assert!(batches.iter().all(|b| b.len() == 2));
        assert_eq!(batches.iter().map(Vec::len).sum::<usize>(), 10);
    }

    #[test]
    fn an_over_budget_line_still_forms_its_own_batch() {
        let small = line("y");
        let huge = line(&"z".repeat(400));
        let batches = batch_lines(&[small.clone(), huge.clone(), small.clone()], 50);
        let raws: Vec<Vec<&str>> = batches
            .iter()
            .map(|b| b.iter().map(|l| l.raw.as_str()).collect())
            .collect();
        assert_eq!(raws, vec![vec!["y"], vec![huge.raw.as_str()], vec!["y"]]);
    }

    #[test]
    fn empty_input_yields_no_batches() {
        assert!(batch_lines(&[], 100).is_empty());
    }

    #[test]
    fn budget_falls_back_to_the_documented_default() {
        let mut p = provider(None);
        assert_eq!(budget_for(&p), DEFAULT_MAX_BATCH_TOKENS);
        p.max_batch_tokens = Some(100);
        assert_eq!(budget_for(&p), 100);
    }

    #[test]
    fn prompt_masks_secrets_by_default() {
        let a = agent();
        let batch = AnalysisBatch {
            source: "auth".into(),
            lines: vec![line("token=ghp_abcdefghijklmnopqrstuvwxyz0123456789")],
            context: String::new(),
        };
        let prompt = a.build_user_prompt(&batch);
        assert!(!prompt.contains("ghp_abcdefghijklmnopqrstuvwxyz"));
        assert!(prompt.contains("[redacted]"));
    }

    #[test]
    fn prompt_keeps_secrets_when_the_provider_opts_out() {
        let a = SourceAgent::new(
            SourceConfig {
                name: "auth".into(),
                kind: SourceKind::File,
                ..Default::default()
            },
            OpenAiClient::new(provider(Some(false)), None),
            provider(Some(false)),
            test_engine(),
        );
        let batch = AnalysisBatch {
            source: "auth".into(),
            lines: vec![line("token=ghp_abcdefghijklmnopqrstuvwxyz0123456789")],
            context: String::new(),
        };
        let prompt = a.build_user_prompt(&batch);
        assert!(prompt.contains("ghp_abcdefghijklmnopqrstuvwxyz"));
    }

    #[test]
    fn retry_note_restates_the_schema() {
        assert!(RETRY_NOTE.contains("JSON object"));
        assert!(RETRY_NOTE.contains("schema"));
        let retry_system = format!("{SYSTEM_PROMPT}\n\n{RETRY_NOTE}");
        assert!(retry_system.starts_with(SYSTEM_PROMPT));
        assert!(retry_system.ends_with(RETRY_NOTE));
    }

    fn test_finding(severity: Severity, impact: Impact) -> Finding {
        Finding {
            id: uuid::Uuid::new_v4().to_string(),
            source: "kern".into(),
            category: Category::Hardware,
            severity,
            impact,
            summary: "OOM killer terminated postgres (pid 9246)".into(),
            evidence: vec!["Jan  1 00:00:09 host kernel: Out of memory".into()],
            recommended_action: "raise the memory limit".into(),
            confidence: 0.93,
            status: FindingStatus::Open,
            created_at: "2027-01-02T00:00:00Z".into(),
            updated_at: "2027-01-02T00:00:00Z".into(),
        }
    }

    fn telegram_to(api_url: &str) -> Arc<TelegramSink> {
        Arc::new(TelegramSink::with_api_base(
            "tok".into(),
            "123".into(),
            api_url.to_string(),
        ))
    }

    /// One message per incident: the birth delivers, the same finding's
    /// second birth is suppressed by the durable claim (the fallback mock
    /// would catch any second send), and a below-threshold finding never
    /// sends at all.
    #[tokio::test]
    async fn birth_alert_delivers_once_and_below_threshold_stays_silent() {
        let mut api = mockito::Server::new_async().await;
        let m1 = api
            .mock("POST", "/bottok/sendMessage")
            .with_status(200)
            .with_body("{\"ok\":true}")
            .expect(1)
            .create_async()
            .await;
        let m2 = api
            .mock("POST", "/bottok/sendMessage")
            .with_status(200)
            .with_body("{\"ok\":true}")
            .expect(1)
            .create_async()
            .await;
        let state = Arc::new(State::open(None).unwrap());
        let producer = AlertProducer::new(state, Some(telegram_to(&api.url())), Severity::Crit);

        let finding = test_finding(Severity::Crit, Impact::None);
        producer.route_birth(&finding).await;
        assert!(m1.matched());

        producer.route_birth(&finding).await;
        assert!(!m2.matched());

        let quiet = test_finding(Severity::Info, Impact::None);
        producer.route_birth(&quiet).await;
        assert!(!m2.matched());
    }

    /// The store's post-transition fire routes on the current runtime —
    /// and the same finding's second transition is suppressed by the
    /// claim, so a lifecycle does not turn into a message stream.
    #[tokio::test]
    async fn transition_hook_routes_on_the_current_runtime() {
        let mut api = mockito::Server::new_async().await;
        let m1 = api
            .mock("POST", "/bottok/sendMessage")
            .with_status(200)
            .with_body("{\"ok\":true}")
            .expect(1)
            .create_async()
            .await;
        let m2 = api
            .mock("POST", "/bottok/sendMessage")
            .with_status(200)
            .with_body("{\"ok\":true}")
            .expect(1)
            .create_async()
            .await;
        let state = Arc::new(State::open(None).unwrap());
        let producer = AlertProducer::new(state, Some(telegram_to(&api.url())), Severity::Crit);

        let finding = test_finding(Severity::Crit, Impact::Downtime);
        producer.on_transition(&finding, FindingStatus::Open);
        // The hook spawns; poll the mock until the request lands (bounded).
        for _ in 0..100 {
            if m1.matched() {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
        assert!(m1.matched(), "the spawned routing never delivered");

        producer.on_transition(&finding, FindingStatus::Acknowledged);
        for _ in 0..100 {
            if m2.matched() {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
        assert!(
            !m2.matched(),
            "a second transition re-sent the same incident"
        );
    }

    /// No sink configured: routing is a no-op that never panics, and an
    /// outage episode is log-only (deliver reports nothing pending).
    #[tokio::test]
    async fn no_sink_makes_routing_a_noop() {
        let state = Arc::new(State::open(None).unwrap());
        let producer = AlertProducer::new(state, None, Severity::Crit);
        let finding = test_finding(Severity::Crit, Impact::Downtime);
        producer.route_birth(&finding).await;
        producer.on_transition(&finding, FindingStatus::Open);
        assert!(producer.deliver("anything").await);
    }
}
