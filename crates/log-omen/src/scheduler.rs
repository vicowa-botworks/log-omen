//! The runtime orchestrator: one task per source, polled on a cadence.
//!
//! PLAN.md §2's pipeline wired end to end (milestone M1, issue #2): read only
//! the bytes since the persisted checkpoint — never a rescan (§2.2) — apply
//! the severity floor and the M0 filter pipeline (§2.3), hand the survivors to
//! the detection stage (a stub until M3, §2.5), then checkpoint (D-0002).
//! Checkpoint ordering is the durability contract: the write lands only AFTER
//! the batch has been handed over, so a crash can replay a range but can never
//! skip one (at-least-once, D-0008).
//!
//! Shutdown is one path for the whole process: [`spawn_shutdown_watch`] turns
//! SIGINT/SIGTERM into a broadcast; every source task and the web server's
//! graceful shutdown listen on it, and each source task runs one final flush
//! poll before exiting, so the last bytes are read and checkpointed before the
//! process goes.
//!
//! `poll_once` is the seam the fixture-log integration tests drive: one poll
//! cycle of one source, with no timer and no signal involved.

use std::sync::Arc;
use std::time::Duration;

use tokio::sync::broadcast;
use tokio::task::JoinHandle;

use crate::config::{Config, FilterConfig, SourceConfig, SourceKind};
use crate::filter::{self, FilterEngine};
use crate::model::{LogLine, Severity};
use crate::state::{self, State};

/// What one poll cycle of one source did. The loop traces it; the fixture
/// tests assert on it.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct PollReport {
    /// Lines the read returned (bytes-since-checkpoint, whatever the plan).
    pub lines_read: usize,
    /// Lines the severity floor dropped before the pipeline.
    pub below_floor: usize,
    /// Lines an active rule suppressed.
    pub suppressed: usize,
    /// Lines collapsed by the dedup window.
    pub deduped: usize,
    /// Lines handed to the detection stage.
    pub kept: usize,
    /// Whether a checkpoint was written this cycle (false when idle).
    pub checkpointed: bool,
}

/// The detection stage's M1 shape: a synchronous observer of the batches that
/// survived the filter pipeline. M3 replaces the stub with the per-source
/// analysis agents ([`crate::agent`]); a plain trait, no `async-trait`, keeps
/// the seam honest for both (D-0007).
pub trait Detector: Send {
    fn observe(&mut self, source: &str, lines: &[LogLine]);
}

/// The M1 stub: records every batch it is handed, in order, and traces the
/// count. No provider calls — detection lands in M3.
#[derive(Debug, Default)]
pub struct StubDetector {
    /// `(source name, lines)` per batch, in hand-off order.
    pub batches: Vec<(String, Vec<LogLine>)>,
}

impl Detector for StubDetector {
    fn observe(&mut self, source: &str, lines: &[LogLine]) {
        if lines.is_empty() {
            return;
        }
        tracing::debug!(
            source,
            lines = lines.len(),
            "detection stage (M1 stub) received a batch"
        );
        self.batches.push((source.to_string(), lines.to_vec()));
    }
}

/// One poll cycle of one source: read the delta, apply the severity floor,
/// run the filter pipeline, hand survivors to the detector, checkpoint.
///
/// Errors propagate; the caller retries on the next cadence tick with the
/// checkpoint untouched, so a failed poll never loses or duplicates a range.
pub async fn poll_once(
    cfg: &SourceConfig,
    state: &State,
    engine: &mut FilterEngine,
    detector: &mut dyn Detector,
) -> crate::Result<PollReport> {
    let mut report = PollReport::default();
    let prev = state.get_checkpoint(&cfg.name)?;

    let (lines, mut cp) = match cfg.kind {
        SourceKind::File => {
            let path = cfg
                .path
                .as_deref()
                .ok_or_else(|| crate::Error::source(&cfg.name, "file source without path"))?;
            crate::source::file::read_delta(path, prev.as_ref()).await?
        }
        SourceKind::Journald => {
            // Cursor-resume (§2.2): the persisted cursor is the checkpoint;
            // inode/offset carry no meaning for the journal and stay 0.
            let cursor = prev.as_ref().and_then(|c| c.cursor.clone());
            let (lines, cursor) = crate::source::journald::poll(cfg, cursor.as_deref()).await?;
            let cp = state::Checkpoint {
                source: cfg.name.clone(),
                inode: 0,
                offset: 0,
                cursor,
                last_ts: None,
            };
            (lines, Some(cp))
        }
    };

    report.lines_read = lines.len();
    let last_ts = lines.iter().rev().find_map(|l| l.timestamp.clone());

    // Severity floor (§2.3 stage 2): drop lines below the source's floor.
    // A line with no parsed severity never drops — the pipeline must not
    // lose a line to a parse failure (source/mod.rs).
    let floor = cfg.severity_floor.unwrap_or(Severity::Info);
    let mut kept = Vec::with_capacity(lines.len());
    for line in lines {
        if line.severity.is_some_and(|sev| sev < floor) {
            report.below_floor += 1;
        } else {
            kept.push(line);
        }
    }

    // Filter pipeline (§2.3): active rules first, then the dedup window.
    let mut survivors = Vec::with_capacity(kept.len());
    for line in kept {
        match engine.evaluate(&line) {
            filter::Verdict::Keep => survivors.push(line),
            filter::Verdict::Suppressed { .. } => report.suppressed += 1,
            filter::Verdict::Deduped => report.deduped += 1,
        }
    }

    // Detection stage (§2.5): hand the surviving batch over, then — and only
    // then — checkpoint (D-0008).
    if !survivors.is_empty() {
        detector.observe(&cfg.name, &survivors);
    }
    report.kept = survivors.len();

    if let Some(cp_out) = cp.as_mut() {
        // The checkpoint is keyed by the CONFIGURED source name, not by the
        // file's basename: two sources may point at files with the same name.
        cp_out.source = cfg.name.clone();
        if last_ts.is_some() {
            cp_out.last_ts = last_ts;
        }
        if prev.as_ref() != Some(cp_out) {
            state.save_checkpoint(cp_out)?;
            report.checkpointed = true;
        }
    }
    Ok(report)
}

/// Build a source's filter engine: the builtin rules plus the configured
/// dedup window. Rules stored in the state DB load with M2's rule engine
/// (PLAN.md §4, and the same boundary `web::api::filters` already states);
/// M1 runs builtins only.
pub fn engine_for(source: &SourceConfig, filter_cfg: &FilterConfig) -> FilterEngine {
    let rules = filter::builtin_rules().unwrap_or_else(|e| {
        tracing::error!(
            source = %source.name,
            "builtin filter rules failed to build: {e}; running with none"
        );
        Vec::new()
    });
    FilterEngine::new(rules, Duration::from_secs(filter_cfg.dedup_window_secs))
}

/// Spawn one task per configured source. Each task owns its filter engine
/// and its detector, polls once immediately (so a first run does not wait a
/// full cadence), then on every `poll_interval_secs` tick until the shutdown
/// broadcast fires; on shutdown it runs one final flush poll and exits, so
/// the last bytes are read and checkpointed before the process goes.
pub fn spawn_all(
    config: &Config,
    state: Arc<State>,
    shutdown: &broadcast::Sender<()>,
) -> Vec<JoinHandle<()>> {
    let interval = Duration::from_secs(config.runtime.poll_interval_secs.max(1));
    config
        .source
        .iter()
        .map(|source| {
            let source = source.clone();
            let state = state.clone();
            let mut rx = shutdown.subscribe();
            let mut engine = engine_for(&source, &config.filter);
            let mut detector = StubDetector::default();
            tokio::spawn(async move {
                tracing::info!(
                    source = %source.name,
                    kind = ?source.kind,
                    "source task started"
                );
                loop {
                    if let Err(e) = poll_once(&source, &state, &mut engine, &mut detector).await {
                        tracing::warn!(source = %source.name, "poll failed: {e}");
                    }
                    tokio::select! {
                        _ = tokio::time::sleep(interval) => {}
                        r = rx.recv() => {
                            if r.is_err() {
                                tracing::debug!(
                                    source = %source.name,
                                    "shutdown channel closed without a signal"
                                );
                            }
                            tracing::info!(source = %source.name, "shutdown: final flush poll");
                            if let Err(e) =
                                poll_once(&source, &state, &mut engine, &mut detector).await
                            {
                                tracing::warn!(
                                    source = %source.name,
                                    "final flush poll failed: {e}"
                                );
                            }
                            break;
                        }
                    }
                }
                tracing::info!(source = %source.name, "source task stopped");
            })
        })
        .collect()
}

/// Watch SIGINT/SIGTERM once and broadcast the shutdown to every listener
/// (source tasks and the web server's graceful shutdown). The broadcast, not
/// a per-component signal handler, is the single shutdown path (D-0007).
pub fn spawn_shutdown_watch(tx: broadcast::Sender<()>) -> JoinHandle<()> {
    tokio::spawn(async move {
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
        tracing::info!("shutdown signal received; flushing sources");
        let _ = tx.send(());
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::SourceKind;
    use std::path::Path;

    async fn write_file(path: &Path, content: &str) {
        use tokio::io::AsyncWriteExt;
        let mut f = tokio::fs::File::create(path).await.unwrap();
        f.write_all(content.as_bytes()).await.unwrap();
        f.flush().await.unwrap();
    }

    fn file_source(name: &str, path: &Path) -> SourceConfig {
        SourceConfig {
            name: name.into(),
            kind: SourceKind::File,
            path: Some(path.into()),
            ..Default::default()
        }
    }

    #[tokio::test]
    async fn poll_reads_appends_and_then_is_idle() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("syslog");
        write_file(&path, "first\nsecond\n").await;
        let state = State::open(None).unwrap();
        let cfg = file_source("auth", &path);
        let mut engine = engine_for(&cfg, &FilterConfig::default());
        let mut det = StubDetector::default();

        let r1 = poll_once(&cfg, &state, &mut engine, &mut det)
            .await
            .unwrap();
        assert_eq!(r1.lines_read, 2);
        assert!(r1.checkpointed);

        // unchanged file: idle, no rewrite
        let r2 = poll_once(&cfg, &state, &mut engine, &mut det)
            .await
            .unwrap();
        assert_eq!(r2.lines_read, 0);
        assert!(!r2.checkpointed);

        // one append: exactly the new line, once. Synchronous on purpose —
        // tokio 1.55's `File::poll_write` buffers and returns Ready before
        // the write(2) runs, so a tokio `write_all` here could still be in
        // flight when `poll_once` stats the file and sees the old size
        // (issue #16, measured); std's write returns after the syscall.
        {
            use std::io::Write;
            let mut f = std::fs::OpenOptions::new()
                .append(true)
                .open(&path)
                .unwrap();
            f.write_all(b"third\n").unwrap();
        }
        assert_eq!(std::fs::metadata(&path).unwrap().len(), 19);
        let r3 = poll_once(&cfg, &state, &mut engine, &mut det)
            .await
            .unwrap();
        assert_eq!(r3.lines_read, 1);
        assert_eq!(r3.kept, 1);
        assert_eq!(det.batches.len(), 2);
        assert_eq!(det.batches[1].1[0].raw, "third");
    }

    #[tokio::test]
    async fn checkpoint_is_keyed_by_source_name_not_basename() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("syslog");
        write_file(&path, "line\n").await;
        let state = State::open(None).unwrap();
        let cfg = file_source("auth", &path);
        let mut engine = engine_for(&cfg, &FilterConfig::default());
        let mut det = StubDetector::default();

        poll_once(&cfg, &state, &mut engine, &mut det)
            .await
            .unwrap();
        assert!(state.get_checkpoint("auth").unwrap().is_some());
        assert!(state.get_checkpoint("syslog").unwrap().is_none());
    }

    #[tokio::test]
    async fn severity_floor_drops_below_and_never_drops_unparsed() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("syslog");
        // <5> parses to notice (below the floor); <3> to err (kept);
        // a plain line parses to no severity and must survive.
        write_file(&path, "<5>just noise\n<3>disk error\nplain line\n").await;
        let state = State::open(None).unwrap();
        let mut cfg = file_source("kern", &path);
        cfg.severity_floor = Some(Severity::Warning);
        let mut engine = engine_for(&cfg, &FilterConfig::default());
        let mut det = StubDetector::default();

        let r = poll_once(&cfg, &state, &mut engine, &mut det)
            .await
            .unwrap();
        assert_eq!(r.lines_read, 3);
        assert_eq!(r.below_floor, 1);
        assert_eq!(r.kept, 2);
        let raws: Vec<&str> = det.batches[0].1.iter().map(|l| l.raw.as_str()).collect();
        assert_eq!(raws, vec!["<3>disk error", "plain line"]);
    }

    #[tokio::test]
    async fn builtin_rule_noise_is_suppressed_and_counted() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("syslog");
        write_file(
            &path,
            "systemd[1]: Started Daily cleanup\nCRON[42]: (root) CMD (/usr/bin/backup)\nsshd[7]: Failed password for root\n",
        )
        .await;
        let state = State::open(None).unwrap();
        let cfg = file_source("syslog", &path);
        let mut engine = engine_for(&cfg, &FilterConfig::default());
        let mut det = StubDetector::default();

        let r = poll_once(&cfg, &state, &mut engine, &mut det)
            .await
            .unwrap();
        assert_eq!(r.lines_read, 3);
        assert_eq!(r.suppressed, 2);
        assert_eq!(r.kept, 1);
        assert_eq!(det.batches[0].1[0].raw, "sshd[7]: Failed password for root");
    }
}
