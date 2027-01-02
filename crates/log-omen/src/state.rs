//! SQLite state: checkpoints, findings, filter rules, rule-change journal.
//!
//! Checkpoint writes are transactional: a crash mid-write can neither skip a
//! byte range nor replay one (PLAN.md §2.2, D-0002).
//!
//! `rusqlite::Connection` is `Send` but not `Sync`, so it is wrapped in a
//! `Mutex` — the web handlers and the scheduler share one `Arc<State>` across
//! threads. All operations are fast and synchronous; the lock is never held
//! across an await.

use std::path::Path;
use std::sync::Mutex;
use std::sync::MutexGuard;

use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};

use crate::model::{Category, Finding, FindingStatus, Impact, Severity};

const SCHEMA: &str = r#"
CREATE TABLE IF NOT EXISTS checkpoints (
    source     TEXT PRIMARY KEY,
    inode      INTEGER NOT NULL,
    offset     INTEGER NOT NULL,
    cursor     TEXT,
    last_ts    TEXT,
    updated_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS findings (
    id         TEXT PRIMARY KEY,
    source     TEXT NOT NULL,
    category   TEXT NOT NULL,
    severity   TEXT NOT NULL,
    impact     TEXT NOT NULL,
    summary    TEXT NOT NULL,
    evidence   TEXT NOT NULL,
    action     TEXT NOT NULL,
    confidence REAL NOT NULL,
    status     TEXT NOT NULL,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS findings_status_created ON findings(status, created_at);

CREATE TABLE IF NOT EXISTS filters (
    id            INTEGER PRIMARY KEY,
    source        TEXT,
    kind          TEXT NOT NULL,
    pattern       TEXT NOT NULL,
    status        TEXT NOT NULL,
    author        TEXT NOT NULL,
    hits          INTEGER NOT NULL DEFAULT 0,
    justification TEXT,
    created_at    TEXT NOT NULL,
    updated_at    TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS rule_events (
    id        INTEGER PRIMARY KEY,
    filter_id INTEGER NOT NULL,
    event     TEXT NOT NULL,
    detail    TEXT,
    at        TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS kv (
    key   TEXT PRIMARY KEY,
    value TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS alert_claims (
    finding_id TEXT PRIMARY KEY,
    claimed_at TEXT NOT NULL
);
"#;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Checkpoint {
    pub source: String,
    pub inode: u64,
    pub offset: u64,
    pub cursor: Option<String>,
    pub last_ts: Option<String>,
}

pub struct State {
    conn: Mutex<Connection>,
}

impl State {
    /// Open (creating if needed) the state database at `path`; `None` = in-memory.
    pub fn open(path: Option<&Path>) -> crate::Result<Self> {
        let conn = match path {
            Some(p) => {
                if let Some(parent) = p.parent() {
                    std::fs::create_dir_all(parent)?;
                }
                Connection::open(p)?
            }
            None => Connection::open_in_memory()?,
        };
        conn.execute_batch("PRAGMA journal_mode=WAL; PRAGMA foreign_keys=ON;")?;
        conn.execute_batch(SCHEMA)?;
        Ok(Self {
            conn: Mutex::new(conn),
        })
    }

    fn conn(&self) -> MutexGuard<'_, Connection> {
        self.conn.lock().expect("state mutex poisoned")
    }

    // ---- checkpoints -------------------------------------------------------

    pub fn get_checkpoint(&self, source: &str) -> crate::Result<Option<Checkpoint>> {
        let conn = self.conn();
        let mut stmt = conn.prepare(
            "SELECT source, inode, offset, cursor, last_ts FROM checkpoints WHERE source = ?1",
        )?;
        let mut rows = stmt.query_map(params![source], |row| {
            Ok(Checkpoint {
                source: row.get(0)?,
                inode: row.get(1)?,
                offset: row.get(2)?,
                cursor: row.get(3)?,
                last_ts: row.get(4)?,
            })
        })?;
        match rows.next() {
            Some(c) => Ok(Some(c?)),
            None => Ok(None),
        }
    }

    /// Record a checkpoint. The tail loop persists this in the same logical
    /// step as its batch, so a crash can neither skip nor replay a range.
    pub fn save_checkpoint(&self, cp: &Checkpoint) -> crate::Result<()> {
        let now = utc_now();
        self.conn().execute(
            "INSERT INTO checkpoints (source, inode, offset, cursor, last_ts, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)
             ON CONFLICT(source) DO UPDATE SET
                inode = excluded.inode,
                offset = excluded.offset,
                cursor = excluded.cursor,
                last_ts = excluded.last_ts,
                updated_at = excluded.updated_at",
            params![
                cp.source,
                cp.inode as i64,
                cp.offset as i64,
                cp.cursor,
                cp.last_ts,
                now
            ],
        )?;
        Ok(())
    }

    // ---- findings ----------------------------------------------------------

    pub fn insert_finding(&self, f: &Finding) -> crate::Result<()> {
        let evidence = serde_json::to_string(&f.evidence)?;
        self.conn().execute(
            "INSERT INTO findings
                (id, source, category, severity, impact, summary, evidence, action,
                 confidence, status, created_at, updated_at)
             VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12)",
            params![
                f.id,
                f.source,
                category_str(f.category),
                f.severity.as_str(),
                impact_str(f.impact),
                f.summary,
                evidence,
                f.recommended_action,
                f.confidence,
                status_str(f.status),
                f.created_at,
                f.updated_at,
            ],
        )?;
        Ok(())
    }

    pub fn list_findings(&self, limit: usize) -> crate::Result<Vec<Finding>> {
        let conn = self.conn();
        let mut stmt = conn.prepare(
            "SELECT id, source, category, severity, impact, summary, evidence, action,
                    confidence, status, created_at, updated_at
             FROM findings ORDER BY created_at DESC LIMIT ?1",
        )?;
        let rows = stmt.query_map(params![limit as i64], |row| {
            let evidence_json: String = row.get(6)?;
            Ok(Finding {
                id: row.get(0)?,
                source: row.get(1)?,
                category: category_parse(&row.get::<_, String>(2)?),
                severity: row.get::<_, String>(3)?.parse().unwrap_or(Severity::Info),
                impact: impact_parse(&row.get::<_, String>(4)?),
                summary: row.get(5)?,
                evidence: serde_json::from_str(&evidence_json).unwrap_or_default(),
                recommended_action: row.get(7)?,
                confidence: row.get(8)?,
                status: status_parse(&row.get::<_, String>(9)?),
                created_at: row.get(10)?,
                updated_at: row.get(11)?,
            })
        })?;
        rows.collect::<rusqlite::Result<Vec<_>>>()
            .map_err(Into::into)
    }

    // ---- filters -----------------------------------------------------------

    /// Persist a rule; returns its id. Callers must respect the
    /// no-suppress-above-err invariant (D-0006) before proposing learned rules.
    #[allow(clippy::too_many_arguments)]
    pub fn insert_filter(
        &self,
        source: Option<&str>,
        kind: &str,
        pattern: &str,
        status: &str,
        author: &str,
        justification: Option<&str>,
    ) -> crate::Result<i64> {
        let now = utc_now();
        self.conn().execute(
            "INSERT INTO filters (source, kind, pattern, status, author, hits,
                                  justification, created_at, updated_at)
             VALUES (?1,?2,?3,?4,?5,0,?6,?7,?7)",
            params![source, kind, pattern, status, author, justification, now],
        )?;
        Ok(self.conn().last_insert_rowid())
    }

    /// Journal a rule change (promotion, retirement, edit). Auditing of
    /// suppression is a hard requirement (D-0006).
    pub fn journal_rule_event(
        &self,
        filter_id: i64,
        event: &str,
        detail: Option<&str>,
    ) -> crate::Result<()> {
        self.conn().execute(
            "INSERT INTO rule_events (filter_id, event, detail, at) VALUES (?1,?2,?3,?4)",
            params![filter_id, event, detail, utc_now()],
        )?;
        Ok(())
    }

    pub fn bump_filter_hits(&self, filter_id: i64, by: i64) -> crate::Result<()> {
        self.conn().execute(
            "UPDATE filters SET hits = hits + ?2, updated_at = ?3 WHERE id = ?1",
            params![filter_id, by, utc_now()],
        )?;
        Ok(())
    }

    // ---- alert cooldown ----------------------------------------------------

    /// Claim a finding's alert cooldown (PLAN.md §2.8): returns `true` when
    /// this call took the claim — the row was inserted — and `false` when the
    /// finding already holds one. The claim IS the cooldown: one incident is
    /// one message, durable across restarts (D-0002), and insert-if-absent
    /// makes two concurrent routings of one finding deliver at most once.
    pub fn claim_alert(&self, finding_id: &str) -> crate::Result<bool> {
        let changed = self.conn().execute(
            "INSERT INTO alert_claims (finding_id, claimed_at) VALUES (?1, ?2)
             ON CONFLICT(finding_id) DO NOTHING",
            params![finding_id, utc_now()],
        )?;
        Ok(changed > 0)
    }

    /// Release an alert claim. Used when delivery failed: a failed send is
    /// not a sent message, so a later event for the same finding may retry.
    pub fn release_alert(&self, finding_id: &str) -> crate::Result<()> {
        self.conn().execute(
            "DELETE FROM alert_claims WHERE finding_id = ?1",
            params![finding_id],
        )?;
        Ok(())
    }

    /// Test/inspection helper: whether a finding holds its alert claim.
    #[cfg(test)]
    pub fn alert_claimed(&self, finding_id: &str) -> crate::Result<bool> {
        Ok(self
            .conn()
            .query_row(
                "SELECT 1 FROM alert_claims WHERE finding_id = ?1",
                params![finding_id],
                |_| Ok(true),
            )
            .unwrap_or(false))
    }

    /// Test/inspection helper: a row count from the filters table.
    #[cfg(test)]
    pub fn filter_hits(&self, filter_id: i64) -> crate::Result<i64> {
        Ok(self
            .conn()
            .query_row(
                "SELECT hits FROM filters WHERE id = ?1",
                params![filter_id],
                |r| r.get(0),
            )
            .unwrap_or(0))
    }

    #[cfg(test)]
    pub fn rule_event_count(&self) -> crate::Result<i64> {
        Ok(self
            .conn()
            .query_row("SELECT COUNT(*) FROM rule_events", [], |r| r.get(0))
            .unwrap_or(0))
    }
}

fn utc_now() -> String {
    chrono::Utc::now().to_rfc3339()
}

fn category_str(c: Category) -> &'static str {
    match c {
        Category::Software => "software",
        Category::Hardware => "hardware",
        Category::Misconfig => "misconfig",
        Category::Malware => "malware",
        Category::Intrusion => "intrusion",
        Category::Other => "other",
    }
}

fn category_parse(s: &str) -> Category {
    match s {
        "software" => Category::Software,
        "hardware" => Category::Hardware,
        "misconfig" => Category::Misconfig,
        "malware" => Category::Malware,
        "intrusion" => Category::Intrusion,
        _ => Category::Other,
    }
}

fn impact_str(i: Impact) -> &'static str {
    match i {
        Impact::DataLoss => "data-loss",
        Impact::Exposure => "exposure",
        Impact::Downtime => "downtime",
        Impact::None => "none",
    }
}

fn impact_parse(s: &str) -> Impact {
    match s {
        "data-loss" => Impact::DataLoss,
        "exposure" => Impact::Exposure,
        "downtime" => Impact::Downtime,
        _ => Impact::None,
    }
}

fn status_str(s: FindingStatus) -> &'static str {
    match s {
        FindingStatus::Open => "open",
        FindingStatus::Acknowledged => "acknowledged",
        FindingStatus::Resolved => "resolved",
        FindingStatus::Dismissed => "dismissed",
    }
}

fn status_parse(s: &str) -> FindingStatus {
    match s {
        "acknowledged" => FindingStatus::Acknowledged,
        "resolved" => FindingStatus::Resolved,
        "dismissed" => FindingStatus::Dismissed,
        _ => FindingStatus::Open,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_finding(id: &str) -> Finding {
        Finding {
            id: id.to_string(),
            source: "auth".into(),
            category: Category::Intrusion,
            severity: Severity::Crit,
            impact: Impact::Exposure,
            summary: "ssh brute force".into(),
            evidence: vec!["Failed password for root".into()],
            recommended_action: "fail2ban + key-only ssh".into(),
            confidence: 0.9,
            status: FindingStatus::Open,
            created_at: utc_now(),
            updated_at: utc_now(),
        }
    }

    #[test]
    fn checkpoint_roundtrip_and_overwrite() {
        let st = State::open(None).unwrap();
        assert!(st.get_checkpoint("auth").unwrap().is_none());
        let cp = Checkpoint {
            source: "auth".into(),
            inode: 1234,
            offset: 4096,
            cursor: None,
            last_ts: None,
        };
        st.save_checkpoint(&cp).unwrap();
        let got = st.get_checkpoint("auth").unwrap().unwrap();
        assert_eq!(got.inode, 1234);
        assert_eq!(got.offset, 4096);
        // overwrite advances, never duplicates
        let cp2 = Checkpoint {
            offset: 8192,
            ..cp.clone()
        };
        st.save_checkpoint(&cp2).unwrap();
        assert_eq!(st.get_checkpoint("auth").unwrap().unwrap().offset, 8192);
    }

    #[test]
    fn findings_roundtrip_preserves_fields() {
        let st = State::open(None).unwrap();
        st.insert_finding(&sample_finding("f-1")).unwrap();
        let list = st.list_findings(10).unwrap();
        assert_eq!(list.len(), 1);
        let f = &list[0];
        assert_eq!(f.id, "f-1");
        assert_eq!(f.category, Category::Intrusion);
        assert_eq!(f.impact, Impact::Exposure);
        assert_eq!(f.severity, Severity::Crit);
        assert_eq!(f.evidence, vec!["Failed password for root".to_string()]);
    }

    #[test]
    fn alert_claims_are_takable_once_and_releasable() {
        let st = State::open(None).unwrap();
        assert!(st.claim_alert("f-1").unwrap());
        // the claim is taken: a second sender loses the race
        assert!(!st.claim_alert("f-1").unwrap());
        assert!(st.alert_claimed("f-1").unwrap());
        st.release_alert("f-1").unwrap();
        // released: claimable again (a failed delivery may retry)
        assert!(st.claim_alert("f-1").unwrap());
    }

    #[test]
    fn filters_and_rule_journal() {
        let st = State::open(None).unwrap();
        let id = st
            .insert_filter(
                Some("auth"),
                "contains",
                "session opened for user",
                "proposed",
                "learned",
                Some("routine pam session chatter"),
            )
            .unwrap();
        st.bump_filter_hits(id, 12).unwrap();
        st.journal_rule_event(id, "promoted", Some("auto-promote threshold reached"))
            .unwrap();
        assert_eq!(st.filter_hits(id).unwrap(), 12);
        assert_eq!(st.rule_event_count().unwrap(), 1);
    }
}
