//! Incremental, rotation-aware read planning.
//!
//! The rule the whole monitor lives by: **never rescan a log that has already
//! been read** (PLAN.md §2.2). This module is the pure decision part — given
//! the previous checkpoint and the file's current stat, what should the reader
//! do? The IO part (actually reading bytes) lives in [`crate::source`].

/// Identity + position of a file as last read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Checkpoint {
    pub inode: u64,
    pub offset: u64,
}

/// Current stat of a file, as far as the planner needs it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileStat {
    pub inode: u64,
    pub size: u64,
}

/// What the reader should do for this poll.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReadPlan {
    /// First ever read of this path: consume from the start.
    FromStart,
    /// Same inode, offset still valid: read `offset..size`.
    Continue { inode: u64, offset: u64 },
    /// The path now points at a different inode (logrotate rename+create):
    /// the tail of the old file is unreachable by path — read the new file
    /// from its start and note the discontinuity. (`crate::source::file`
    /// drains the old inode's unread tail under its rotated name first;
    /// D-0008.)
    Switched { new_inode: u64 },
    /// Same inode but the file shrank below the recorded offset
    /// (copytruncate or external truncation): restart from 0.
    Truncated { inode: u64 },
    /// Nothing new: `offset == size`.
    Idle,
}

/// Pure planning function — the unit tests below are the spec.
pub fn plan(prev: Option<&Checkpoint>, stat: &FileStat) -> ReadPlan {
    match prev {
        None => ReadPlan::FromStart,
        Some(cp) if cp.inode != stat.inode => ReadPlan::Switched {
            new_inode: stat.inode,
        },
        Some(cp) if stat.size < cp.offset => ReadPlan::Truncated { inode: stat.inode },
        Some(cp) if cp.offset == stat.size => ReadPlan::Idle,
        Some(cp) => ReadPlan::Continue {
            inode: cp.inode,
            offset: cp.offset,
        },
    }
}

/// After a successful read ending at EOF, the checkpoint to record.
pub fn checkpoint_after_read(stat: &FileStat) -> Checkpoint {
    Checkpoint {
        inode: stat.inode,
        offset: stat.size,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stat(inode: u64, size: u64) -> FileStat {
        FileStat { inode, size }
    }

    #[test]
    fn first_read_consumes_from_start() {
        assert_eq!(plan(None, &stat(1, 500)), ReadPlan::FromStart);
    }

    #[test]
    fn same_inode_ahead_reads_the_delta() {
        let cp = Checkpoint {
            inode: 1,
            offset: 200,
        };
        assert_eq!(
            plan(Some(&cp), &stat(1, 500)),
            ReadPlan::Continue {
                inode: 1,
                offset: 200
            }
        );
    }

    #[test]
    fn at_eof_is_idle() {
        let cp = Checkpoint {
            inode: 1,
            offset: 500,
        };
        assert_eq!(plan(Some(&cp), &stat(1, 500)), ReadPlan::Idle);
    }

    #[test]
    fn rotation_switches_to_new_inode_from_zero() {
        let cp = Checkpoint {
            inode: 1,
            offset: 200,
        };
        assert_eq!(
            plan(Some(&cp), &stat(2, 0)),
            ReadPlan::Switched { new_inode: 2 }
        );
    }

    #[test]
    fn truncate_in_place_restarts_from_zero() {
        let cp = Checkpoint {
            inode: 1,
            offset: 500,
        };
        assert_eq!(
            plan(Some(&cp), &stat(1, 100)),
            ReadPlan::Truncated { inode: 1 }
        );
    }

    #[test]
    fn checkpoint_advances_to_eof() {
        let cp = checkpoint_after_read(&stat(7, 4242));
        assert_eq!(cp.inode, 7);
        assert_eq!(cp.offset, 4242);
    }
}
