//! File source: rotation-aware incremental tail of a log file.
//!
//! Uses the pure planner in [`crate::tail`] for the read decision, then does
//! the IO. The checkpoint is owned by the caller ([`crate::state`]); this
//! module turns "what should I read" into "these lines".

use std::path::{Path, PathBuf};

use tokio::fs::File;
use tokio::io::{AsyncBufReadExt, AsyncSeekExt, BufReader};

use crate::model::LogLine;
use crate::state::Checkpoint as StoredCheckpoint;
use crate::tail::{self, Checkpoint, FileStat, ReadPlan};

/// Stat a file the way the planner needs it. Missing file => None (source not
/// present yet; the scheduler retries on its own cadence).
pub async fn stat_file(path: &Path) -> std::io::Result<Option<FileStat>> {
    match tokio::fs::metadata(path).await {
        Ok(m) if m.is_file() => Ok(Some(FileStat {
            inode: inode_of(&m),
            size: m.len(),
        })),
        _ => Ok(None),
    }
}

#[cfg(unix)]
fn inode_of(m: &std::fs::Metadata) -> u64 {
    use std::os::unix::fs::MetadataExt;
    m.ino()
}

#[cfg(not(unix))]
fn inode_of(_m: &std::fs::Metadata) -> u64 {
    // Without inode identity, treat the path as a single ever-growing file;
    // rotation detection is a unix feature.
    0
}

/// Read one poll's worth of lines from `path`, continuing from `prev`.
/// Returns the lines read and the checkpoint to persist (which may be
/// unchanged when the plan was Idle).
///
/// Rotation is handled here, not by the planner (D-0008): on an inode
/// switch the old file's unread tail is first drained under its
/// conventional rotated name, so a rename+create never loses the lines
/// written between the last poll and the rotation.
pub async fn read_delta(
    path: &Path,
    prev: Option<&StoredCheckpoint>,
) -> crate::Result<(Vec<LogLine>, Option<StoredCheckpoint>)> {
    let stat = match stat_file(path).await? {
        Some(s) => s,
        None => return Ok((Vec::new(), None)),
    };

    let prev_cp = prev.map(|c| Checkpoint {
        inode: c.inode,
        offset: c.offset,
    });

    match tail::plan(prev_cp.as_ref(), &stat) {
        ReadPlan::Idle => Ok((Vec::new(), prev.cloned())),
        ReadPlan::FromStart => read_from(path, 0, stat.inode).await,
        ReadPlan::Continue { inode, offset } => read_from(path, offset, inode).await,
        ReadPlan::Switched { new_inode } => {
            let mut lines = Vec::new();
            // Finish the old inode before switching: logrotate renamed this
            // path aside; if the rotated file is still there under its
            // conventional name, drain the tail we never read. The inode is
            // verified first, so an unrelated `<path>.1` is never touched.
            if let Some(old_cp) = prev.as_ref() {
                if let Some(rotated) = rotated_path(path) {
                    if let Some(s) = stat_file(&rotated).await? {
                        if s.inode == old_cp.inode && s.size > old_cp.offset {
                            let (mut old_lines, _) =
                                read_from(&rotated, old_cp.offset, s.inode).await?;
                            // The drained tail belongs to THIS source, not to
                            // the rotated file name: filter rules and the
                            // dedup fingerprint key on the source label.
                            let label = path_label(path);
                            for l in &mut old_lines {
                                l.source = label.clone();
                            }
                            tracing::info!(
                                path = %path.display(),
                                rotated = %rotated.display(),
                                lines = old_lines.len(),
                                "rotation: drained the old inode's unread tail"
                            );
                            lines.append(&mut old_lines);
                        }
                    }
                }
            }
            let (new_lines, cp) = read_from(path, 0, new_inode).await?;
            lines.extend(new_lines);
            Ok((lines, cp))
        }
        ReadPlan::Truncated { inode } => {
            // copytruncate / external truncation: the recorded range no
            // longer exists. Restart from 0; the loss is recorded here —
            // the checkpoint has no discontinuity field, and M1's contract
            // is at-least-once for what IS readable (D-0008).
            tracing::warn!(
                path = %path.display(),
                inode,
                "file truncated in place; reading from 0 — bytes between the old offset and the truncation are lost"
            );
            read_from(path, 0, stat.inode).await
        }
    }
}

/// logrotate's conventional rename: `<path>.1`. M1 covers this one name;
/// compressed (`.gz`) and dateext variants are out of scope (D-0008).
fn rotated_path(path: &Path) -> Option<PathBuf> {
    let mut s = path.as_os_str().to_os_string();
    s.push(".1");
    Some(PathBuf::from(s))
}

async fn read_from(
    path: &Path,
    start: u64,
    inode: u64,
) -> crate::Result<(Vec<LogLine>, Option<StoredCheckpoint>)> {
    let file = File::open(path).await?;
    let size = file.metadata().await?.len();
    let mut reader = BufReader::new(file);
    reader.seek(std::io::SeekFrom::Start(start)).await?;

    let label = path_label(path);
    let mut lines = Vec::new();
    let mut line = String::new();
    loop {
        line.clear();
        let n = reader.read_line(&mut line).await?;
        if n == 0 {
            break;
        }
        let trimmed = line.trim_end_matches(['\n', '\r']);
        if !trimmed.is_empty() {
            lines.push(crate::source::parse_syslog_line(&label, trimmed));
        }
    }

    let end = reader.seek(std::io::SeekFrom::Current(0)).await?;
    // The file shrank underneath us mid-read: record EOF, not the stale end.
    let offset = if end >= start { end } else { size };
    let cp = Some(StoredCheckpoint {
        source: label,
        inode,
        offset,
        cursor: None,
        last_ts: None,
    });
    Ok((lines, cp))
}

fn path_label(path: &Path) -> String {
    path.file_name()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| path.to_string_lossy().to_string())
}

/// Convenience for tests and the scheduler: a path + stored checkpoint pair.
pub fn stored_from(cp: &Checkpoint, source: &str) -> StoredCheckpoint {
    StoredCheckpoint {
        source: source.to_string(),
        inode: cp.inode,
        offset: cp.offset,
        cursor: None,
        last_ts: None,
    }
}

/// Helper used by the scheduler to locate a file by glob-ish listing. Kept
/// trivial here; richer discovery lands with source discovery (PLAN.md §2.1).
pub fn exists(path: &Path) -> bool {
    path.is_file()
}

pub fn resolve_under(base: PathBuf, name: &str) -> PathBuf {
    base.join(name)
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::AsyncWriteExt;

    async fn write_file(path: &Path, content: &str) {
        let mut f = File::create(path).await.unwrap();
        f.write_all(content.as_bytes()).await.unwrap();
        f.flush().await.unwrap();
    }

    #[tokio::test]
    async fn first_read_takes_everything_then_is_idle() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("syslog");
        write_file(&path, "line one\nline two\n").await;

        let (lines, cp) = read_delta(&path, None).await.unwrap();
        assert_eq!(lines.len(), 2);
        assert!(cp.is_some());

        // No new bytes: idle, no lines, checkpoint carried forward.
        let (lines2, cp2) = read_delta(&path, cp.as_ref()).await.unwrap();
        assert!(lines2.is_empty());
        assert_eq!(cp2.map(|c| c.offset), cp.map(|c| c.offset));
    }

    #[tokio::test]
    async fn appended_bytes_are_read_once() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("syslog");
        write_file(&path, "first\n").await;
        let (_, cp) = read_delta(&path, None).await.unwrap();

        // append — synchronous on purpose: tokio 1.55's `File::poll_write`
        // buffers the bytes and returns Ready before the write(2) runs (the
        // pending task sits in `State::Busy` until the next flush/poll), so a
        // tokio `write_all` here could still be in flight when the next poll
        // stats the file and sees the old size (issue #16, measured). std's
        // write returns only after the syscall did; orchestrator.rs's appends
        // already take this shape.
        {
            use std::io::Write;
            let mut f = std::fs::OpenOptions::new()
                .append(true)
                .open(&path)
                .unwrap();
            f.write_all(b"second\n").unwrap();
        }
        // Premise, asserted: the append is in the file before the next poll.
        assert_eq!(std::fs::metadata(&path).unwrap().len(), 13);

        let (lines, _) = read_delta(&path, cp.as_ref()).await.unwrap();
        assert_eq!(lines.len(), 1);
        assert_eq!(lines[0].raw, "second");
    }

    #[tokio::test]
    async fn missing_file_yields_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("nope.log");
        let (lines, cp) = read_delta(&path, None).await.unwrap();
        assert!(lines.is_empty());
        assert!(cp.is_none());
        assert!(!exists(&path));
    }

    #[tokio::test]
    async fn rotation_drains_the_old_inode_before_switching() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("syslog");
        let rotated = dir.path().join("syslog.1");
        write_file(&path, "line1\nline2\n").await;

        let (lines, cp) = read_delta(&path, None).await.unwrap();
        assert_eq!(lines.len(), 2);

        // Written after the checkpoint, then logrotate runs: rename the old
        // file aside, create a fresh one at the path.
        {
            let mut f = tokio::fs::OpenOptions::new()
                .append(true)
                .open(&path)
                .await
                .unwrap();
            f.write_all(b"line3\n").await.unwrap();
        }
        std::fs::rename(&path, &rotated).unwrap();
        write_file(&path, "fresh1\n").await;

        let (lines, cp2) = read_delta(&path, cp.as_ref()).await.unwrap();
        let raws: Vec<&str> = lines.iter().map(|l| l.raw.as_str()).collect();
        // the old inode's unread tail first, then the new file from 0
        assert_eq!(raws, vec!["line3", "fresh1"]);
        // drained lines belong to THIS source, not to the rotated name
        assert!(lines.iter().all(|l| l.source == "syslog"));
        // the checkpoint now points at the new inode
        let cp2 = cp2.unwrap();
        assert_ne!(cp2.inode, cp.as_ref().unwrap().inode);
        assert_eq!(cp2.offset, 7); // "fresh1\n"

        // and idle again afterwards
        let (lines3, _) = read_delta(&path, Some(&cp2)).await.unwrap();
        assert!(lines3.is_empty());
    }

    #[tokio::test]
    async fn rotation_without_a_readable_old_file_switches_cleanly() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("syslog");
        write_file(&path, "old\n").await;
        let (_, cp) = read_delta(&path, None).await.unwrap();

        // Old file gone (replaced by a file the rotated name does not
        // cover): the fresh file at the path reads from 0, nothing else.
        // The replacement is created under a staging name while the old
        // inode is still linked at `path` — two live files never share an
        // inode number, so the allocator cannot hand the old one back —
        // and the rename then makes the switch structural instead of
        // allocator-dependent (D-0015). unlink+create is racy: an
        // ext4-class allocator reuses the freed inode immediately, the
        // planner then takes `Continue` at the old offset, and the test
        // silently asserts the wrong thing (CI measured `["new2"]`).
        let staging = dir.path().join("staging");
        write_file(&staging, "new1\nnew2\n").await;
        std::fs::rename(&staging, &path).unwrap();

        // Premise, asserted: the replacement is on a different inode, so
        // the planner must take the Switched path.
        let stat = stat_file(&path).await.unwrap().unwrap();
        assert_ne!(stat.inode, cp.as_ref().unwrap().inode);

        let (lines, _) = read_delta(&path, cp.as_ref()).await.unwrap();
        let raws: Vec<&str> = lines.iter().map(|l| l.raw.as_str()).collect();
        assert_eq!(raws, vec!["new1", "new2"]);
    }

    #[tokio::test]
    async fn truncation_restarts_from_zero() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("syslog");
        write_file(&path, "aaa\nbbb\nccc\n").await;
        let (_, cp) = read_delta(&path, None).await.unwrap();

        // copytruncate style: same inode, content replaced with something
        // shorter than the recorded offset
        write_file(&path, "short\n").await;

        let (lines, cp2) = read_delta(&path, cp.as_ref()).await.unwrap();
        let raws: Vec<&str> = lines.iter().map(|l| l.raw.as_str()).collect();
        assert_eq!(raws, vec!["short"]);
        let cp2 = cp2.unwrap();
        assert_eq!(cp2.inode, cp.as_ref().unwrap().inode);
        assert_eq!(cp2.offset, 6); // "short\n"
    }
}
