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

use crate::events::{EventBus, RtEvent};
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
"#;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Checkpoint {
    pub source: String,
    pub inode: u64,
    pub offset: u64,
    pub cursor: Option<String>,
    pub last_ts: Option<String>,
}

/// A stored filter rule row (the `filters` table). Builtin rules are not
/// rows; the web layer presents both as one list (D-0022).
#[derive(Debug, Clone, Serialize)]
pub struct SavedFilter {
    pub id: i64,
    pub source: Option<String>,
    pub kind: String,
    pub pattern: String,
    pub status: String,
    pub author: String,
    pub hits: i64,
    pub justification: Option<String>,
}

pub struct State {
    conn: Mutex<Connection>,
    /// Runtime event bus; `None` for store-only uses (`check-config`, unit
    /// tests). When set, findings mutations publish on it so connected UIs
    /// see them without a refresh (D-0021).
    events: Option<EventBus>,
}

impl State {
    /// Open (creating if needed) the state database at `path`; `None` = in-memory.
    pub fn open(path: Option<&Path>) -> crate::Result<Self> {
        Self::open_inner(path, None)
    }

    /// Open the store wired to the runtime event bus: every persisted
    /// finding is published to connected UIs (D-0021).
    pub fn open_with_events(path: Option<&Path>, events: EventBus) -> crate::Result<Self> {
        Self::open_inner(path, Some(events))
    }

    fn open_inner(path: Option<&Path>, events: Option<EventBus>) -> crate::Result<Self> {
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
            events,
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
        // Emit after the durable write: a stream event must never precede
        // the row it describes (the same ordering discipline as checkpoints,
        // D-0007). Emission lives here, in the mutator, so no caller can
        // skip it (D-0021).
        if let Some(bus) = &self.events {
            bus.publish(RtEvent::FindingNew { finding: f.clone() });
        }
        Ok(())
    }

    pub fn list_findings(&self, limit: usize) -> crate::Result<Vec<Finding>> {
        self.list_findings_filtered(None, limit)
    }

    /// Findings list, optionally filtered to one lifecycle status.
    pub fn list_findings_filtered(
        &self,
        status: Option<&str>,
        limit: usize,
    ) -> crate::Result<Vec<Finding>> {
        let conn = self.conn();
        let map = |row: &rusqlite::Row| {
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
        };
        const COLS: &str = "SELECT id, source, category, severity, impact, summary, evidence, \
                            action, confidence, status, created_at, updated_at FROM findings";
        let rows: Vec<Finding> = match status {
            Some(s) => {
                let sql = format!("{COLS} WHERE status = ?1 ORDER BY created_at DESC LIMIT ?2");
                let mut stmt = conn.prepare(&sql)?;
                let rows = stmt
                    .query_map(params![s, limit as i64], map)?
                    .collect::<rusqlite::Result<Vec<_>>>()?;
                rows
            }
            None => {
                let sql = format!("{COLS} ORDER BY created_at DESC LIMIT ?1");
                let mut stmt = conn.prepare(&sql)?;
                let rows = stmt
                    .query_map(params![limit as i64], map)?
                    .collect::<rusqlite::Result<Vec<_>>>()?;
                rows
            }
        };
        Ok(rows)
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

    /// All stored filter rules, oldest first. Builtin rules live in code
    /// (`crate::filter::builtin_rules`) and are not rows here; the web layer
    /// presents both as one list (D-0022).
    pub fn list_filters(&self) -> crate::Result<Vec<SavedFilter>> {
        let conn = self.conn();
        let mut stmt = conn.prepare(
            "SELECT id, source, kind, pattern, status, author, hits, justification
             FROM filters ORDER BY id",
        )?;
        let rows = stmt.query_map([], |row| {
            Ok(SavedFilter {
                id: row.get(0)?,
                source: row.get(1)?,
                kind: row.get(2)?,
                pattern: row.get(3)?,
                status: row.get(4)?,
                author: row.get(5)?,
                hits: row.get(6)?,
                justification: row.get(7)?,
            })
        })?;
        rows.collect::<rusqlite::Result<Vec<_>>>()
            .map_err(Into::into)
    }

    /// Every source's checkpoint, in source-name order: the live read state
    /// behind `/api/sources` and `/api/status` (D-0022).
    pub fn list_checkpoints(&self) -> crate::Result<Vec<Checkpoint>> {
        let conn = self.conn();
        let mut stmt = conn.prepare(
            "SELECT source, inode, offset, cursor, last_ts FROM checkpoints ORDER BY source",
        )?;
        let rows = stmt.query_map([], |row| {
            Ok(Checkpoint {
                source: row.get(0)?,
                inode: row.get(1)?,
                offset: row.get(2)?,
                cursor: row.get(3)?,
                last_ts: row.get(4)?,
            })
        })?;
        rows.collect::<rusqlite::Result<Vec<_>>>()
            .map_err(Into::into)
    }

    /// Finding counts keyed by lifecycle status (D-0022).
    pub fn count_findings_by_status(
        &self,
    ) -> crate::Result<std::collections::HashMap<String, i64>> {
        let conn = self.conn();
        let mut stmt = conn.prepare("SELECT status, COUNT(*) FROM findings GROUP BY status")?;
        let rows = stmt.query_map([], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, i64>(1)?))
        })?;
        Ok(rows.filter_map(Result::ok).collect())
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
    fn insert_finding_publishes_on_the_event_bus() {
        use crate::events::EventBus;
        let bus = EventBus::new(4);
        let mut rx = bus.subscribe();
        let st = State::open_with_events(None, bus).unwrap();
        st.insert_finding(&sample_finding("f-bus")).unwrap();
        match rx.try_recv() {
            Ok(crate::events::RtEvent::FindingNew { finding }) => {
                assert_eq!(finding.id, "f-bus");
            }
            other => panic!("expected finding_new, got {other:?}"),
        }
    }

    #[test]
    fn list_filters_checkpoints_and_status_counts() {
        let st = State::open(None).unwrap();
        st.insert_filter(Some("auth"), "contains", "x", "proposed", "learned", None)
            .unwrap();
        st.insert_filter(None, "regex", "y", "active", "builtin", None)
            .unwrap();
        let filters = st.list_filters().unwrap();
        assert_eq!(filters.len(), 2);
        assert_eq!(filters[0].pattern, "x");
        assert_eq!(filters[1].author, "builtin");

        st.save_checkpoint(&Checkpoint {
            source: "auth".into(),
            inode: 1,
            offset: 2,
            cursor: None,
            last_ts: None,
        })
        .unwrap();
        st.save_checkpoint(&Checkpoint {
            source: " syslog".into(),
            inode: 3,
            offset: 4,
            cursor: None,
            last_ts: None,
        })
        .unwrap();
        let cps = st.list_checkpoints().unwrap();
        assert_eq!(cps.len(), 2);
        assert_eq!(cps[0].source, " syslog"); // ordered by source name

        st.insert_finding(&sample_finding("a")).unwrap();
        st.insert_finding(&sample_finding("b")).unwrap();
        let counts = st.count_findings_by_status().unwrap();
        assert_eq!(counts.get("open"), Some(&2));

        let open = st.list_findings_filtered(Some("open"), 10).unwrap();
        assert_eq!(open.len(), 2);
        assert!(st
            .list_findings_filtered(Some("resolved"), 10)
            .unwrap()
            .is_empty());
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
