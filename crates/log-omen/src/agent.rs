//! Per-source analysis sub-agents (PLAN.md §2.5).
//!
//! Each source gets a bounded tokio task owning its working context: rolling
//! summary, learned noise patterns, open findings, token budget. The M0
//! skeleton defines the shape; the loop lands in M3/M6.

use std::sync::Arc;

use crate::config::{ProviderConfig, SourceConfig};
use crate::detect::Verdict;
use crate::filter::FilterEngine;
use crate::llm::openai::OpenAiClient;
use crate::model::LogLine;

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

    /// Send a batch to the provider and parse the verdict. M3 fills in
    /// batching, retry-once-with-schema and quarantine; M0 does one call.
    pub async fn analyze(&self, batch: &AnalysisBatch) -> crate::Result<Option<Verdict>> {
        let user = format!(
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
        let reply = self.client.chat(SYSTEM_PROMPT, &user).await?;
        Ok(crate::detect::parse_verdict(&reply))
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

    fn agent() -> SourceAgent {
        let provider = ProviderConfig {
            name: "t".into(),
            base_url: "http://127.0.0.1:1/v1".into(),
            model: "m".into(),
            api_key: None,
            timeout_secs: Some(1),
            max_batch_tokens: None,
            redact: None,
        };
        let client = OpenAiClient::new(provider.clone(), None);
        SourceAgent::new(
            SourceConfig {
                name: "auth".into(),
                kind: SourceKind::File,
                ..Default::default()
            },
            client,
            provider,
            test_engine(),
        )
    }

    #[test]
    fn admits_noise_and_passes_signal() {
        let mut a = agent();
        let noise = LogLine {
            source: "auth".into(),
            raw: "pam: session opened for user x".into(),
            severity: None,
            timestamp: None,
            label: None,
        };
        let signal = LogLine {
            source: "auth".into(),
            raw: "sshd: Failed password for root".into(),
            severity: None,
            timestamp: None,
            label: None,
        };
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
}
