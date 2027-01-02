//! TOML configuration and secret handling.
//!
//! Rules (PLAN.md §2.6, D-0005):
//! - the config file is mode `0600`; loading warns if it is looser;
//! - secrets may come from env (`LOGOMEN_KEY_<PROVIDER>`, `LOGOMEN_TELEGRAM_TOKEN`);
//!   env wins over file;
//! - `mask()` is the only way a secret may be rendered anywhere (UI, logs, errors).

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::model::Severity;

/// Default listen address: loopback only. A non-loopback bind requires an auth
/// token (enforced at startup in `web`, refused without one).
pub const DEFAULT_LISTEN: &str = "127.0.0.1:8787";

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Config {
    pub server: ServerConfig,
    pub state: StateConfig,
    pub source: Vec<SourceConfig>,
    pub llm: LlmConfig,
    pub telegram: TelegramConfig,
    pub filter: FilterConfig,
    pub runtime: RuntimeConfig,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct ServerConfig {
    pub listen: String,
    /// Optional bearer token; required if `listen` is not loopback.
    pub auth_token: Option<String>,
}

impl Default for ServerConfig {
    fn default() -> Self {
        Self {
            listen: DEFAULT_LISTEN.to_string(),
            auth_token: None,
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct StateConfig {
    /// SQLite database file. Default: `~/.local/state/log-omen/log-omen.db`.
    pub path: Option<PathBuf>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SourceKind {
    File,
    Journald,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct SourceConfig {
    pub name: String,
    pub kind: SourceKind,
    /// `kind = file`: the file path (rotation-aware).
    pub path: Option<PathBuf>,
    /// `kind = journald`: optional unit filters.
    pub units: Vec<String>,
    /// `kind = journald`: minimum priority passed to journalctl.
    pub priority: Option<String>,
    /// Lines below this severity are dropped before the filter pipeline.
    pub severity_floor: Option<Severity>,
    /// Provider name override for this source's analysis agent.
    pub provider: Option<String>,
    /// Promote learned filter rules for this source without operator review,
    /// once they pass `FilterConfig::auto_promote_threshold` hits.
    pub auto_promote: bool,
}

impl Default for SourceConfig {
    fn default() -> Self {
        Self {
            name: String::new(),
            kind: SourceKind::File,
            path: None,
            units: Vec::new(),
            priority: None,
            severity_floor: None,
            provider: None,
            auto_promote: false,
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct LlmConfig {
    /// Name of the provider used when a source does not override it.
    pub default_provider: Option<String>,
    pub provider: Vec<ProviderConfig>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct ProviderConfig {
    pub name: String,
    /// OpenAI-compatible base URL, e.g. `http://127.0.0.1:11434/v1`.
    pub base_url: String,
    pub model: String,
    /// Prefer `LOGOMEN_KEY_<NAME uppercased, dashes/underscores kept>` in env.
    pub api_key: Option<String>,
    pub timeout_secs: Option<u64>,
    /// Per-provider batch budget in estimated tokens (D-0031). Enforced at
    /// the egress boundary (`OpenAiClient::chat`): a batch estimated over
    /// budget is refused before any HTTP, never truncated — splitting the
    /// batch is the caller's job. Absent decodes to
    /// [`crate::llm::DEFAULT_MAX_BATCH_TOKENS`], never to unlimited.
    pub max_batch_tokens: Option<u32>,
    /// Redaction of credential-shaped strings before egress (D-0029).
    /// Absent: redact — always (a forgotten field is not a leak).
    /// `true` forces redaction; `false` is a local-provider opt-out and is
    /// refused at config load for a remote provider.
    pub redact: Option<bool>,
}

impl Default for ProviderConfig {
    fn default() -> Self {
        Self {
            name: String::new(),
            base_url: String::new(),
            model: String::new(),
            api_key: None,
            timeout_secs: Some(120),
            max_batch_tokens: Some(crate::llm::DEFAULT_MAX_BATCH_TOKENS),
            redact: None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct TelegramConfig {
    /// Prefer `LOGOMEN_TELEGRAM_TOKEN` in env.
    pub bot_token: Option<String>,
    pub chat_id: Option<String>,
    /// Minimum severity that pages; impact-based routing always overrides.
    pub min_severity: Severity,
}

impl Default for TelegramConfig {
    fn default() -> Self {
        Self {
            bot_token: None,
            chat_id: None,
            min_severity: Severity::Crit,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct FilterConfig {
    /// Identical messages within this window collapse to one finding.
    pub dedup_window_secs: u64,
    /// Learned-rule hit count at which auto-promote may fire (per source flag).
    pub auto_promote_threshold: u32,
}

impl Default for FilterConfig {
    fn default() -> Self {
        Self {
            dedup_window_secs: 300,
            auto_promote_threshold: 50,
        }
    }
}

/// M1 runtime loop settings: how often each source task polls.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct RuntimeConfig {
    /// Seconds between polls of each source (PLAN.md §2). The loop polls
    /// once immediately at startup, then every `poll_interval_secs` until
    /// shutdown.
    pub poll_interval_secs: u64,
}

impl Default for RuntimeConfig {
    fn default() -> Self {
        Self {
            poll_interval_secs: 5,
        }
    }
}

impl Config {
    /// Default config path: `$XDG_CONFIG_HOME/log-omen/config.toml`, else
    /// `~/.config/log-omen/config.toml`.
    pub fn default_path() -> Option<PathBuf> {
        if let Ok(dir) = std::env::var("XDG_CONFIG_HOME") {
            if !dir.is_empty() {
                return Some(PathBuf::from(dir).join("log-omen").join("config.toml"));
            }
        }
        std::env::var("HOME").ok().map(|home| {
            PathBuf::from(home)
                .join(".config")
                .join("log-omen")
                .join("config.toml")
        })
    }

    /// Default state path: `$XDG_STATE_HOME/log-omen/log-omen.db`, else
    /// `~/.local/state/log-omen/log-omen.db`.
    pub fn default_state_path() -> Option<PathBuf> {
        if let Ok(dir) = std::env::var("XDG_STATE_HOME") {
            if !dir.is_empty() {
                return Some(PathBuf::from(dir).join("log-omen").join("log-omen.db"));
            }
        }
        std::env::var("HOME").ok().map(|home| {
            PathBuf::from(home)
                .join(".local")
                .join("state")
                .join("log-omen")
                .join("log-omen.db")
        })
    }

    pub fn load(path: &Path) -> Result<Self, crate::Error> {
        let text = std::fs::read_to_string(path)
            .map_err(|e| crate::Error::Config(format!("cannot read {}: {e}", path.display())))?;
        warn_if_loose_permissions(path);
        let cfg: Config = toml::from_str(&text)
            .map_err(|e| crate::Error::Config(format!("cannot parse {}: {e}", path.display())))?;
        cfg.validate()?;
        Ok(cfg)
    }

    /// Refuse configurations that weaken the egress posture (D-0029, D-0005):
    /// `redact = false` on a provider whose `base_url` is not loopback. The
    /// refusal is the honest answer — proceeding would silently disagree with
    /// the operator's own config about what leaves the box.
    pub fn validate(&self) -> crate::Result<()> {
        for p in &self.llm.provider {
            if p.redact == Some(false) && !crate::llm::is_local_provider(&p.base_url) {
                return Err(crate::Error::Config(format!(
                    "provider '{}': redact = false is only allowed for local (loopback) \
                     providers; remote providers always redact (D-0005, D-0029)",
                    p.name
                )));
            }
        }
        Ok(())
    }

    /// Serialize and write with mode 0600 (parent dirs created, also 0700).
    pub fn save(&self, path: &Path) -> Result<(), crate::Error> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| {
                crate::Error::Config(format!("cannot create {}: {e}", parent.display()))
            })?;
        }
        let text = toml::to_string_pretty(self)
            .map_err(|e| crate::Error::Config(format!("cannot serialize config: {e}")))?;
        std::fs::write(path, text)
            .map_err(|e| crate::Error::Config(format!("cannot write {}: {e}", path.display())))?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600))
                .map_err(|e| crate::Error::Config(format!("cannot chmod 0600: {e}")))?;
        }
        Ok(())
    }

    /// Resolve a provider's API key: env (`LOGOMEN_KEY_<NAME>`) wins over file.
    pub fn provider_key(&self, provider: &ProviderConfig) -> Option<String> {
        let env_name = format!("LOGOMEN_KEY_{}", provider.name.to_uppercase());
        std::env::var(env_name)
            .ok()
            .filter(|v| !v.is_empty())
            .or_else(|| provider.api_key.clone().filter(|v| !v.is_empty()))
    }

    /// Resolve the Telegram bot token: env wins over file.
    pub fn telegram_token(&self) -> Option<String> {
        std::env::var("LOGOMEN_TELEGRAM_TOKEN")
            .ok()
            .filter(|v| !v.is_empty())
            .or_else(|| self.telegram.bot_token.clone().filter(|v| !v.is_empty()))
    }

    /// The Telegram sink, if configured: a chat id AND a token (env wins)
    /// must both be present, or there is nowhere to deliver. One
    /// construction path for every consumer — the web layer's test-send
    /// endpoint now, the detection-loop alert hook when #4 lands — so the
    /// secret handling (D-0005) lives in exactly one place.
    pub fn telegram_sink(&self) -> Option<crate::alert::TelegramSink> {
        let token = self.telegram_token()?;
        let chat_id = self.telegram.chat_id.clone().filter(|v| !v.is_empty())?;
        Some(crate::alert::TelegramSink::new(token, chat_id))
    }

    /// The provider a source's agent should use.
    pub fn provider_for(&self, source: &SourceConfig) -> Option<&ProviderConfig> {
        let name = source
            .provider
            .as_deref()
            .or(self.llm.default_provider.as_deref())?;
        self.llm.provider.iter().find(|p| p.name == name)
    }
}

/// The only sanctioned rendering of a secret: bullets plus the last 4 chars.
pub fn mask(secret: &str) -> String {
    let tail: String = secret
        .chars()
        .rev()
        .take(4)
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect();
    format!("••••{tail}")
}

/// Render a resolved secret for display, or `(not set)` when absent.
pub fn mask_opt(secret: Option<&str>) -> String {
    match secret {
        Some(s) if !s.is_empty() => mask(s),
        _ => "(not set)".to_string(),
    }
}

#[cfg(unix)]
fn warn_if_loose_permissions(path: &Path) {
    use std::os::unix::fs::PermissionsExt;
    if let Ok(meta) = std::fs::metadata(path) {
        let mode = meta.permissions().mode();
        if mode & 0o077 != 0 {
            tracing::warn!(
                path = %path.display(),
                mode = format!("{:04o}", mode & 0o7777),
                "config file is readable beyond its owner; run: chmod 600 {}",
                path.display()
            );
        }
    }
}

#[cfg(not(unix))]
fn warn_if_loose_permissions(_path: &Path) {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn telegram_sink_needs_both_chat_id_and_token() {
        // No chat id: nowhere to deliver, whatever the token situation.
        let mut cfg = Config::default();
        cfg.telegram.bot_token = Some("t".into());
        assert!(cfg.telegram_sink().is_none());

        // Chat id + file token: a sink. The token resolves from env or
        // file, so this holds regardless of the test environment.
        cfg.telegram.chat_id = Some("42".into());
        assert!(cfg.telegram_sink().is_some());
    }

    const SAMPLE: &str = r#"
[server]
listen = "127.0.0.1:9000"

[[source]]
name = "auth"
kind = "file"
path = "/var/log/auth.log"

[[source]]
name = "journal"
kind = "journald"
priority = "info"

[llm]
default_provider = "local"

[[llm.provider]]
name = "local"
base_url = "http://127.0.0.1:11434/v1"
model = "llama3.1"

[telegram]
chat_id = "42"
min_severity = "critical"

[filter]
dedup_window_secs = 600
"#;

    #[test]
    fn parses_sample_and_defaults() {
        let cfg: Config = toml::from_str(SAMPLE).unwrap();
        assert_eq!(cfg.server.listen, "127.0.0.1:9000");
        assert_eq!(cfg.source.len(), 2);
        assert_eq!(cfg.source[0].kind, SourceKind::File);
        assert_eq!(cfg.source[1].priority.as_deref(), Some("info"));
        assert_eq!(cfg.telegram.min_severity, Severity::Crit);
        assert_eq!(cfg.filter.dedup_window_secs, 600);
        // defaults fill the gaps
        assert_eq!(cfg.filter.auto_promote_threshold, 50);
        assert!(!cfg.source[0].auto_promote);
        assert_eq!(cfg.llm.provider[0].timeout_secs, Some(120));
        // redaction is on unless a provider opts out (D-0005)
        assert_eq!(cfg.llm.provider[0].redact, None);
        assert_eq!(cfg.runtime.poll_interval_secs, 5);
    }

    #[test]
    fn rejects_unknown_fields() {
        let bad = "[server]\nlisten = \"x\"\nnope = 1\n";
        assert!(toml::from_str::<Config>(bad).is_err());
    }

    #[test]
    fn roundtrips_through_toml() {
        let cfg: Config = toml::from_str(SAMPLE).unwrap();
        let text = toml::to_string_pretty(&cfg).unwrap();
        let back: Config = toml::from_str(&text).unwrap();
        assert_eq!(back.server.listen, cfg.server.listen);
        assert_eq!(back.source.len(), cfg.source.len());
    }

    #[test]
    fn mask_shows_only_last_four() {
        assert_eq!(mask("sk-abcdefghijklmnop"), "••••mnop");
        assert_eq!(mask("ab"), "••••ab");
        assert_eq!(mask_opt(None), "(not set)");
        assert_eq!(mask_opt(Some("")), "(not set)");
    }

    #[test]
    fn provider_routing_uses_override_then_default() {
        let mut cfg: Config = toml::from_str(SAMPLE).unwrap();
        cfg.llm.provider.push(ProviderConfig {
            name: "remote".into(),
            base_url: "https://api.example.com/v1".into(),
            model: "gpt-4o".into(),
            api_key: None,
            timeout_secs: None,
            max_batch_tokens: None,
            redact: None,
        });
        let mut auth = cfg.source[0].clone();
        assert_eq!(cfg.provider_for(&auth).unwrap().name, "local");
        auth.provider = Some("remote".into());
        assert_eq!(cfg.provider_for(&auth).unwrap().name, "remote");
        auth.provider = Some("missing".into());
        assert!(cfg.provider_for(&auth).is_none());
    }

    #[test]
    fn save_sets_owner_only_permissions() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.toml");
        let cfg = Config::default();
        cfg.save(&path).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(&path).unwrap().permissions().mode();
            assert_eq!(mode & 0o777, 0o600);
        }
        let loaded = Config::load(&path).unwrap();
        assert_eq!(loaded.server.listen, DEFAULT_LISTEN);
    }

    #[test]
    fn load_refuses_redact_false_on_a_remote_provider() {
        // D-0029: the opt-out is a local-provider affordance. A remote
        // provider with redact = false is refused at load, not silently
        // upgraded and not silently honoured.
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.toml");
        let bad = r#"
[[llm.provider]]
name = "remote"
base_url = "https://api.example.com/v1"
model = "gpt-4o"
redact = false
"#;
        std::fs::write(&path, bad).unwrap();
        let err = Config::load(&path).unwrap_err();
        let msg = format!("{err}");
        assert!(msg.contains("redact = false"), "unhelpful error: {msg}");
        assert!(msg.contains("remote"), "error names no provider: {msg}");

        // The same knob is fine — locally — and absent is fine everywhere.
        let ok_local = r#"
[[llm.provider]]
name = "local"
base_url = "http://127.0.0.1:11434/v1"
model = "llama3.1"
redact = false
"#;
        std::fs::write(&path, ok_local).unwrap();
        let cfg = Config::load(&path).unwrap();
        assert_eq!(cfg.llm.provider[0].redact, Some(false));
    }
}
