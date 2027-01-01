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
        ReadPlan::FromStart | ReadPlan::Switched { .. } | ReadPlan::Truncated { .. } => {
            read_from(path, 0, stat.inode).await
        }
        ReadPlan::Continue { inode, offset } => read_from(path, offset, inode).await,
    }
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

        // append
        {
            let mut f = tokio::fs::OpenOptions::new()
                .append(true)
                .open(&path)
                .await
                .unwrap();
            f.write_all(b"second\n").await.unwrap();
        }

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
}
