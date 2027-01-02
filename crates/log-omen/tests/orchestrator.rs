//! Integration tests for the M1 runtime orchestrator (issue #2's exit
//! criterion: fixture-log tests under `tests/fixtures/` proving incremental
//! read, rotation, truncation, and resume-after-restart).
//!
//! They drive the same seam the daemon uses — `scheduler::poll_once` against
//! a real `State` — over fixture logs copied from `tests/fixtures/` into a
//! tempdir and mutated the way a real system would: appends, logrotate
//! renames, truncations, and process restarts. No server, no signals, no
//! timers: each test is a sequence of poll cycles.

use std::path::{Path, PathBuf};

use log_omen::config::{FilterConfig, SourceConfig, SourceKind};
use log_omen::scheduler::{self, StubDetector};
use log_omen::state::State;

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(name)
}

/// Copy a fixture log into the tempdir; tests mutate the copy, never the
/// fixture, so every test starts from the same bytes.
fn working_copy(dir: &tempfile::TempDir, name: &str) -> PathBuf {
    let dest = dir.path().join(name);
    std::fs::copy(fixture(name), &dest).unwrap();
    dest
}

fn file_source(name: &str, path: &Path) -> SourceConfig {
    SourceConfig {
        name: name.into(),
        kind: SourceKind::File,
        path: Some(path.into()),
        ..Default::default()
    }
}

fn append(path: &Path, text: &str) {
    use std::io::Write;
    let mut f = std::fs::OpenOptions::new().append(true).open(path).unwrap();
    f.write_all(text.as_bytes()).unwrap();
}

#[tokio::test]
async fn incremental_read_across_polls() {
    let dir = tempfile::tempdir().unwrap();
    let path = working_copy(&dir, "syslog.sample");
    let state = State::open(None).unwrap();
    let cfg = file_source("syslog", &path);
    let mut engine = scheduler::engine_for(&cfg, &FilterConfig::default());
    let mut det = StubDetector::default();

    // First poll: the whole fixture; the builtin rules eat the two noise
    // lines (unit lifecycle, routine cron), the signal lines survive.
    let r1 = scheduler::poll_once(&cfg, &state, &mut engine, &mut det)
        .await
        .unwrap();
    assert_eq!(r1.lines_read, 5);
    assert_eq!(r1.suppressed, 2);
    assert_eq!(r1.kept, 3);
    assert!(r1.checkpointed);
    assert_eq!(det.batches.len(), 1);
    assert_eq!(det.batches[0].1.len(), 3);

    // Unchanged file: idle, no rewrite.
    let r2 = scheduler::poll_once(&cfg, &state, &mut engine, &mut det)
        .await
        .unwrap();
    assert_eq!(r2.lines_read, 0);
    assert!(!r2.checkpointed);
    assert_eq!(det.batches.len(), 1);

    // One append: exactly the new line, once — nothing re-read.
    append(
        &path,
        "Jan  1 00:00:06 host sshd[106]: Accepted password for bob from 10.0.0.6 port 50000 ssh2\n",
    );
    let r3 = scheduler::poll_once(&cfg, &state, &mut engine, &mut det)
        .await
        .unwrap();
    assert_eq!(r3.lines_read, 1);
    assert_eq!(r3.kept, 1);
    let last = det.batches.last().unwrap();
    assert_eq!(last.1.len(), 1);
    assert!(last.1[0].raw.contains("Accepted password for bob"));
}

#[tokio::test]
async fn rotation_rename_create_handled() {
    let dir = tempfile::tempdir().unwrap();
    let path = working_copy(&dir, "syslog.sample");
    let rotated = dir.path().join("syslog.sample.1");
    let state = State::open(None).unwrap();
    let cfg = file_source("syslog", &path);
    let mut engine = scheduler::engine_for(&cfg, &FilterConfig::default());
    let mut det = StubDetector::default();

    let r1 = scheduler::poll_once(&cfg, &state, &mut engine, &mut det)
        .await
        .unwrap();
    assert_eq!(r1.lines_read, 5);

    // A line written after the checkpoint, then logrotate runs: the old file
    // is renamed aside and a fresh one appears at the path.
    append(
        &path,
        "Jan  1 00:00:07 host sshd[107]: Failed password for root from 10.9.9.9 port 41000 ssh2\n",
    );
    std::fs::rename(&path, &rotated).unwrap();
    std::fs::write(
        &path,
        "Jan  1 00:00:08 host sshd[108]: Accepted publickey for carol from 10.0.0.8 port 51000 ssh2\n",
    )
    .unwrap();

    // The old inode's unread tail comes first, then the new file from 0 —
    // each line exactly once.
    let r2 = scheduler::poll_once(&cfg, &state, &mut engine, &mut det)
        .await
        .unwrap();
    assert_eq!(r2.lines_read, 2);
    let batch = det.batches.last().unwrap();
    assert_eq!(batch.0, "syslog");
    let raws: Vec<&str> = batch.1.iter().map(|l| l.raw.as_str()).collect();
    assert_eq!(raws.len(), 2);
    assert!(raws[0].contains("Failed password for root"));
    assert!(raws[1].contains("Accepted publickey for carol"));
    // drained lines key on this source's path label, not the rotated name
    // (the checkpoint keys on the configured source name; lines carry the
    // path label, exactly like every other line from this source)
    assert!(batch.1.iter().all(|l| l.source == "syslog.sample"));

    // The checkpoint advanced past both files; the next poll is idle.
    let r3 = scheduler::poll_once(&cfg, &state, &mut engine, &mut det)
        .await
        .unwrap();
    assert_eq!(r3.lines_read, 0);
    assert!(!r3.checkpointed);
}

#[tokio::test]
async fn truncate_handled() {
    let dir = tempfile::tempdir().unwrap();
    let path = working_copy(&dir, "syslog.sample");
    let state = State::open(None).unwrap();
    let cfg = file_source("syslog", &path);
    let mut engine = scheduler::engine_for(&cfg, &FilterConfig::default());
    let mut det = StubDetector::default();

    let r1 = scheduler::poll_once(&cfg, &state, &mut engine, &mut det)
        .await
        .unwrap();
    assert_eq!(r1.lines_read, 5);

    // copytruncate: same inode, content replaced with something shorter than
    // the recorded offset — the next poll reads from 0.
    std::fs::write(
        &path,
        "Jan  1 00:00:09 host sshd[109]: Accepted publickey for dave from 10.0.0.9 port 53000 ssh2\n",
    )
    .unwrap();

    let r2 = scheduler::poll_once(&cfg, &state, &mut engine, &mut det)
        .await
        .unwrap();
    assert_eq!(r2.lines_read, 1);
    let batch = det.batches.last().unwrap();
    assert!(batch.1[0].raw.contains("Accepted publickey for dave"));

    let r3 = scheduler::poll_once(&cfg, &state, &mut engine, &mut det)
        .await
        .unwrap();
    assert_eq!(r3.lines_read, 0);
}

#[tokio::test]
async fn resume_after_restart_continues_exactly_where_it_stopped() {
    let dir = tempfile::tempdir().unwrap();
    let path = working_copy(&dir, "syslog.sample");
    let db = dir.path().join("state").join("log-omen.db");

    // Run one: poll the whole fixture, checkpoint, then the state drops —
    // the process "ends".
    let kept_one;
    {
        let state = State::open(Some(&db)).unwrap();
        let cfg = file_source("syslog", &path);
        let mut engine = scheduler::engine_for(&cfg, &FilterConfig::default());
        let mut det = StubDetector::default();
        let r = scheduler::poll_once(&cfg, &state, &mut engine, &mut det)
            .await
            .unwrap();
        assert!(r.checkpointed);
        kept_one = det.batches[0].1.len();
    }
    assert_eq!(kept_one, 3);

    // Run two: same db file, fresh State. The first poll must resume — zero
    // lines, no rescan — and an append after the restart reads exactly once.
    let state = State::open(Some(&db)).unwrap();
    let cfg = file_source("syslog", &path);
    let mut engine = scheduler::engine_for(&cfg, &FilterConfig::default());
    let mut det = StubDetector::default();

    let idle = scheduler::poll_once(&cfg, &state, &mut engine, &mut det)
        .await
        .unwrap();
    assert_eq!(idle.lines_read, 0, "restart must not rescan");
    assert!(!idle.checkpointed);
    assert!(det.batches.is_empty());

    append(
        &path,
        "Jan  1 00:00:10 host sshd[110]: Accepted publickey for erin from 10.0.0.10 port 54000 ssh2\n",
    );
    let r = scheduler::poll_once(&cfg, &state, &mut engine, &mut det)
        .await
        .unwrap();
    assert_eq!(r.lines_read, 1);
    assert_eq!(r.kept, 1);
    assert!(det.batches[0].1[0]
        .raw
        .contains("Accepted publickey for erin"));
}
