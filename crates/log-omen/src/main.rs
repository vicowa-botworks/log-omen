//! log-omen — AI-backed proactive log monitor for Linux.
//!
//! CLI: `run` (the daemon), `check-config` (validate + masked summary),
//! `version`. See PLAN.md for the architecture.

use std::path::PathBuf;
use std::sync::Arc;

use clap::{Parser, Subcommand};

use log_omen::config::{self, Config};
use log_omen::scheduler;
use log_omen::state::State;

#[derive(Parser)]
#[command(
    name = "log-omen",
    version,
    about = "AI-backed proactive log monitor for Linux"
)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Run the monitor (web UI + sources + agents).
    Run {
        /// Config file (default: ~/.config/log-omen/config.toml).
        #[arg(long)]
        config: Option<PathBuf>,
    },
    /// Validate the config and print a masked summary. Exits nonzero on error.
    CheckConfig {
        #[arg(long)]
        config: Option<PathBuf>,
    },
    /// Print version.
    Version,
}

fn main() {
    let cli = Cli::parse();
    let code = match cli.command {
        Command::Run { config } => tokio_runtime(&config),
        Command::CheckConfig { config } => check_config(&config),
        Command::Version => {
            println!("log-omen {}", log_omen::VERSION);
            0
        }
    };
    std::process::exit(code);
}

fn init_tracing() {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "log_omen=info,warn".parse().unwrap()),
        )
        .init();
}

fn config_path(explicit: &Option<PathBuf>) -> log_omen::Result<PathBuf> {
    match explicit {
        Some(p) => Ok(p.clone()),
        None => Config::default_path().ok_or_else(|| {
            log_omen::Error::Config("cannot determine config path (no HOME?)".into())
        }),
    }
}

fn check_config(explicit: &Option<PathBuf>) -> i32 {
    init_tracing();
    let path = match config_path(explicit) {
        Ok(p) => p,
        Err(e) => {
            eprintln!("error: {e}");
            return 1;
        }
    };
    match Config::load(&path) {
        Ok(cfg) => {
            println!("config: {}", path.display());
            println!("listen: {}", cfg.server.listen);
            println!("sources: {}", cfg.source.len());
            for s in &cfg.source {
                if let Err(e) = log_omen::source::validate(s) {
                    eprintln!("error: {e}");
                    return 1;
                }
                println!("  - {} ({:?})", s.name, s.kind);
            }
            println!("providers:");
            for p in &cfg.llm.provider {
                println!(
                    "  - {} → {} (model {}, key {})",
                    p.name,
                    p.base_url,
                    p.model,
                    config::mask_opt(cfg.provider_key(p).as_deref())
                );
            }
            println!(
                "telegram: chat {} token {}",
                cfg.telegram.chat_id.as_deref().unwrap_or("(not set)"),
                config::mask_opt(cfg.telegram_token().as_deref())
            );
            0
        }
        Err(e) => {
            eprintln!("error: {e}");
            1
        }
    }
}

fn tokio_runtime(explicit: &Option<PathBuf>) -> i32 {
    let rt = match tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
    {
        Ok(rt) => rt,
        Err(e) => {
            eprintln!("error: cannot start runtime: {e}");
            return 1;
        }
    };
    rt.block_on(async move {
        init_tracing();
        let path = match config_path(explicit) {
            Ok(p) => p,
            Err(e) => {
                tracing::error!("{e}");
                return 1;
            }
        };
        let cfg = match Config::load(&path) {
            Ok(c) => c,
            Err(e) => {
                tracing::error!("{e}");
                return 1;
            }
        };

        // validate every source before anything starts
        for s in &cfg.source {
            if let Err(e) = log_omen::source::validate(s) {
                tracing::error!("{e}");
                return 1;
            }
        }

        let state_path = cfg.state.path.clone().or_else(Config::default_state_path);
        // The event bus is shared by the store (publishes persisted findings)
        // and the web server (streams them on /api/events): one bus, both
        // ends wired at construction (D-0021).
        let events = log_omen::events::EventBus::new(64);
        let state = match State::open_with_events(state_path.as_deref(), events.clone()) {
            Ok(s) => Arc::new(s),
            Err(e) => {
                tracing::error!("state: {e}");
                return 1;
            }
        };

        // M1 runtime: one source task per configured source, plus one
        // shutdown broadcast for the whole process — the signal watcher,
        // the source tasks' final flush, and the web server's graceful
        // drain all hang off it (D-0007).
        let (tx, _rx) = tokio::sync::broadcast::channel::<()>(8);
        let handles = scheduler::spawn_all(&cfg, state.clone(), &tx);
        scheduler::spawn_shutdown_watch(tx.clone());

        tracing::info!(
            version = log_omen::VERSION,
            sources = cfg.source.len(),
            providers = cfg.llm.provider.len(),
            poll_interval_secs = cfg.runtime.poll_interval_secs,
            "log-omen starting"
        );
        if cfg.source.is_empty() {
            tracing::warn!("no sources configured; add them via the UI or config");
        }

        let rx = tx.subscribe();
        let result = log_omen::web::serve(cfg, state, events, rx).await;
        // Whatever ended the server, let every source task run its final
        // flush poll and exit before the process goes.
        let _ = tx.send(());
        for h in handles {
            let _ = h.await;
        }
        if let Err(e) = result {
            tracing::error!("web server: {e}");
            return 1;
        }
        0
    })
}
