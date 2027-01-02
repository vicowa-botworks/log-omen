//! log-omen — AI-backed proactive log monitor for Linux.
//!
//! See `PLAN.md` at the repository root for the architecture this code
//! implements. Module map:
//!
//! - [`config`]   — TOML configuration, secrets handling (0600, env override, masking)
//! - [`state`]    — SQLite state: checkpoints, findings lifecycle, quarantine, filter rules, rule journal
//! - [`model`]    — shared types: severity, log lines, findings, categories
//! - [`source`]   — log sources: journald and files
//! - [`tail`]     — incremental, rotation-aware read planning
//! - [`filter`]   — noise pipeline: severity floor, dedup window, rule engine
//! - [`llm`]      — OpenAI-compatible provider client + egress redaction
//! - [`agent`]    — per-source analysis sub-agents
//! - [`detect`]   — verdict parsing and alert routing
//! - [`alert`]    — sinks: Telegram
//! - [`web`]      — axum server, REST API, SSE, embedded UI

pub mod agent;
pub mod alert;
pub mod config;
pub mod detect;
pub mod error;
pub mod filter;
pub mod llm;
pub mod model;
pub mod source;
pub mod state;
pub mod tail;
pub mod web;

pub use error::{Error, Result};

pub const VERSION: &str = env!("CARGO_PKG_VERSION");
