//! SQLite state: checkpoints, the findings lifecycle, quarantined batches,
//! filter rules, rule-change journal.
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

CREATE TABLE IF NOT EXISTS quarantine (
    id          TEXT PRIMARY KEY,
    source      TEXT NOT NULL,
    lines       TEXT NOT NULL,
    replies     TEXT NOT NULL,
    created_at  TEXT NOT NULL,
    reviewed_at TEXT
);

CREATE TABLE IF NOT EXISTS filters (
    id            INTEGER PRIMARY KEY,
    source        TEXT,
    kind          TEXT NOT NULL,
    pattern       TEXT NOT NULL,
    status        TEXT NOT NULL,
    author        TEXT NOT NULL,
    hits          INTEGER NOT NULL DEFAULT 0,
    justification TEXT,
    samples       TEXT,
    expected_hit_rate REAL,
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

/// Consumed by alert routing (M5): fires exactly once per lifecycle
/// transition, after the write is durable and the state lock released, and
/// never for a refused transition or a re-read — "alert routing fires on the
/// lifecycle transitions, not on re-analysis" (PLAN.md §2.7) is a property
/// of the store, not of the caller's discipline. Implementations must not
/// panic; a hook may re-enter [`State`] (the lock is already released), but
/// any transition it makes fires its own hook.
pub trait FindingHook: Send + Sync {
    fn on_transition(&self, finding: &Finding, from: FindingStatus);
}

/// One quarantined batch (PLAN.md §2.5): the raw lines the batch carried and
/// both raw model replies of the retry pair, so a reviewer sees what the
/// model was shown and what it actually said. `reviewed_at` stays NULL until
/// an operator reviews it.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct QuarantinedBatch {
    pub id: String,
    pub source: String,
    pub lines: Vec<String>,
    pub replies: Vec<String>,
    pub created_at: String,
    pub reviewed_at: Option<String>,
}

fn finding_row(row: &rusqlite::Row) -> rusqlite::Result<Finding> {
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
}

pub struct State {
    conn: Mutex<Connection>,
}

/// A rule ready to be inserted. The store is the single mutator for rule
/// state (the findings-hook discipline, applied to rules): `insert_filter`
/// journals the insertion itself, so no caller can land a rule off the
/// books (D-0006).
#[derive(Debug, Clone)]
pub struct NewFilter {
    pub source: Option<String>,
    /// `"regex"` or `"contains"`.
    pub kind: String,
    pub pattern: String,
    /// `"proposed"`, `"active"` or `"retired"`.
    pub status: String,
    /// `"builtin"`, `"learned"` or `"operator"`.
    pub author: String,
    pub justification: Option<String>,
    /// Sample lines the rule would hide — the proposal's evidence.
    pub samples: Vec<String>,
    /// Projected share of window lines the rule would match, 0.0..=1.0.
    pub expected_hit_rate: Option<f64>,
}

/// One stored rule, shaped for the wire: the UI's filter table and the
/// proposal loop read the same row.
#[derive(Debug, Clone, Serialize)]
pub struct FilterRow {
    pub id: i64,
    pub source: Option<String>,
    pub kind: String,
    pub pattern: String,
    pub status: String,
    pub author: String,
    pub hits: i64,
    pub justification: Option<String>,
    pub samples: Vec<String>,
    pub expected_hit_rate: Option<f64>,
    pub created_at: String,
    pub updated_at: String,
}

/// One journal row, joined to its rule where one exists. Rejected
/// proposals carry `filter_id` -1 and `pattern: None`; their detail
/// carries the reason.
#[derive(Debug, Clone, Serialize)]
pub struct RuleEvent {
    pub id: i64,
    pub filter_id: i64,
    pub event: String,
    pub detail: Option<String>,
    pub at: String,
    pub pattern: Option<String>,
    pub rule_source: Option<String>,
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
        migrate_filters(&conn)?;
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
        let rows = stmt.query_map(params![limit as i64], finding_row)?;
        rows.collect::<rusqlite::Result<Vec<_>>>()
            .map_err(Into::into)
    }

    pub fn get_finding(&self, id: &str) -> crate::Result<Option<Finding>> {
        let conn = self.conn();
        let mut stmt = conn.prepare(
            "SELECT id, source, category, severity, impact, summary, evidence, action,
                    confidence, status, created_at, updated_at
             FROM findings WHERE id = ?1",
        )?;
        let mut rows = stmt.query_map(params![id], finding_row)?;
        match rows.next() {
            Some(f) => Ok(Some(f?)),
            None => Ok(None),
        }
    }

    /// Move one finding along the lifecycle (PLAN.md §2.7). Only the drawn
    /// edges are legal ([`FindingStatus::can_transition_to`]); every other
    /// pair is refused, so the diagram is a constraint, not a convention.
    ///
    /// The write touches `status` and `updated_at` and nothing else: all
    /// evidence and every other column survive every transition ("all
    /// evidence retained"). The update compares and swaps on the from-status,
    /// so two transitions from the same status cannot both land — and the
    /// hook cannot fire twice for one move.
    ///
    /// `hook` fires exactly once, after the write is durable and the state
    /// lock released. A refused transition fires nothing; a missing id is
    /// `Ok(None)`, not an error and not a write.
    pub fn transition_finding(
        &self,
        id: &str,
        to: FindingStatus,
        hook: Option<&dyn FindingHook>,
    ) -> crate::Result<Option<Finding>> {
        let from;
        {
            let conn = self.conn();
            let current: Option<String> = conn
                .query_row(
                    "SELECT status FROM findings WHERE id = ?1",
                    params![id],
                    |r| r.get(0),
                )
                .ok();
            let current = match current {
                Some(s) => s,
                None => return Ok(None),
            };
            let from_status = status_parse(&current);
            if !from_status.can_transition_to(to) {
                return Err(crate::Error::InvalidTransition {
                    from: from_status.to_string(),
                    to: to.to_string(),
                });
            }
            let rows = conn.execute(
                "UPDATE findings SET status = ?2, updated_at = ?3
                 WHERE id = ?1 AND status = ?4",
                params![id, status_str(to), utc_now(), current],
            )?;
            if rows != 1 {
                // Unreachable while one mutex serializes every writer; the
                // check keeps that guarantee honest if the locking ever moves.
                return Err(crate::Error::State(rusqlite::Error::QueryReturnedNoRows));
            }
            from = from_status;
        }
        let finding = self.get_finding(id)?;
        if let (Some(h), Some(f)) = (hook, finding.as_ref()) {
            h.on_transition(f, from);
        }
        Ok(finding)
    }

    // ---- quarantine --------------------------------------------------------

    /// Persist a malformed-answer batch for review (PLAN.md §2.5): the raw
    /// lines the batch carried and both raw model replies. Returns the new
    /// row's id.
    pub fn insert_quarantine(
        &self,
        source: &str,
        lines: &[String],
        replies: &[String],
    ) -> crate::Result<String> {
        let id = uuid::Uuid::new_v4().to_string();
        let lines_json = serde_json::to_string(lines)?;
        let replies_json = serde_json::to_string(replies)?;
        self.conn().execute(
            "INSERT INTO quarantine (id, source, lines, replies, created_at, reviewed_at)
             VALUES (?1, ?2, ?3, ?4, ?5, NULL)",
            params![id, source, lines_json, replies_json, utc_now()],
        )?;
        Ok(id)
    }

    pub fn list_quarantine(&self) -> crate::Result<Vec<QuarantinedBatch>> {
        let conn = self.conn();
        let mut stmt = conn.prepare(
            "SELECT id, source, lines, replies, created_at, reviewed_at
             FROM quarantine ORDER BY created_at DESC",
        )?;
        let rows = stmt.query_map([], |row| {
            Ok(QuarantinedBatch {
                id: row.get(0)?,
                source: row.get(1)?,
                lines: serde_json::from_str(&row.get::<_, String>(2)?).unwrap_or_default(),
                replies: serde_json::from_str(&row.get::<_, String>(3)?).unwrap_or_default(),
                created_at: row.get(4)?,
                reviewed_at: row.get(5)?,
            })
        })?;
        rows.collect::<rusqlite::Result<Vec<_>>>()
            .map_err(Into::into)
    }

    /// Mark one quarantined batch reviewed. Returns false when the id is
    /// unknown or already reviewed — a second stamp never overwrites the
    /// first reviewer's time.
    pub fn mark_quarantine_reviewed(&self, id: &str) -> crate::Result<bool> {
        let rows = self.conn().execute(
            "UPDATE quarantine SET reviewed_at = ?2 WHERE id = ?1 AND reviewed_at IS NULL",
            params![id, utc_now()],
        )?;
        Ok(rows == 1)
    }

    // ---- filters -----------------------------------------------------------

    /// Persist a rule and journal it. Returns its id. Callers must respect
    /// the no-suppress-above-err invariant (D-0006) before proposing learned
    /// rules; the journal entry names the author, so suppression is always
    /// attributable after the fact.
    pub fn insert_filter(&self, f: &NewFilter) -> crate::Result<i64> {
        let now = utc_now();
        let samples = serde_json::to_string(&f.samples)?;
        self.conn().execute(
            "INSERT INTO filters (source, kind, pattern, status, author, hits,
                                  justification, samples, expected_hit_rate,
                                  created_at, updated_at)
             VALUES (?1,?2,?3,?4,?5,0,?6,?7,?8,?9,?9)",
            params![
                f.source,
                f.kind,
                f.pattern,
                f.status,
                f.author,
                f.justification,
                samples,
                f.expected_hit_rate,
                now
            ],
        )?;
        let id = self.conn().last_insert_rowid();
        self.journal_rule_event(id, "proposed", Some(&format!("author={}", f.author)))?;
        Ok(id)
    }

    /// Every stored rule, oldest first. Builtin rules live in code and are
    /// not rows; this lists what the store carries.
    pub fn list_filters(&self) -> crate::Result<Vec<FilterRow>> {
        let conn = self.conn();
        let mut stmt = conn.prepare(
            "SELECT id, source, kind, pattern, status, author, hits, justification,
                    samples, expected_hit_rate, created_at, updated_at
             FROM filters ORDER BY id",
        )?;
        let rows = stmt.query_map([], Self::map_filter_row)?;
        rows.collect::<rusqlite::Result<Vec<_>>>()
            .map_err(Into::into)
    }

    pub fn get_filter(&self, id: i64) -> crate::Result<Option<FilterRow>> {
        let conn = self.conn();
        let mut stmt = conn.prepare(
            "SELECT id, source, kind, pattern, status, author, hits, justification,
                    samples, expected_hit_rate, created_at, updated_at
             FROM filters WHERE id = ?1",
        )?;
        let mut rows = stmt.query_map(params![id], Self::map_filter_row)?;
        match rows.next() {
            Some(r) => Ok(Some(r?)),
            None => Ok(None),
        }
    }

    fn map_filter_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<FilterRow> {
        let samples_json: Option<String> = row.get(8)?;
        Ok(FilterRow {
            id: row.get(0)?,
            source: row.get(1)?,
            kind: row.get(2)?,
            pattern: row.get(3)?,
            status: row.get(4)?,
            author: row.get(5)?,
            hits: row.get(6)?,
            justification: row.get(7)?,
            samples: samples_json
                .as_deref()
                .and_then(|s| serde_json::from_str(s).ok())
                .unwrap_or_default(),
            expected_hit_rate: row.get(9)?,
            created_at: row.get(10)?,
            updated_at: row.get(11)?,
        })
    }

    /// The legal rule-status moves, as the store enforces them: a proposal is
    /// promoted to active or dismissed to retired; an active rule is retired;
    /// retired is terminal — nothing is ever deleted, and a retired rule is
    /// not silently revived (PLAN.md §2.4). Any other move is refused here,
    /// in the one mutator, not by caller discipline.
    fn legal_status_move(from: &str, to: &str) -> bool {
        matches!(
            (from, to),
            ("proposed", "active") | ("proposed", "retired") | ("active", "retired")
        )
    }

    /// Move a rule's status and journal the move. `actor` names who caused it
    /// ("operator", or "auto-promote: hits N >= T"); the journal entry is
    /// written inside the mutator so no transition can escape the audit.
    pub fn set_filter_status(&self, id: i64, to: &str, actor: &str) -> crate::Result<()> {
        let current = self
            .get_filter(id)?
            .ok_or_else(|| crate::Error::Filter(format!("no filter with id {id}")))?;
        if !Self::legal_status_move(&current.status, to) {
            return Err(crate::Error::Filter(format!(
                "illegal status move {} -> {} for filter {id}",
                current.status, to
            )));
        }
        let event = if to == "active" {
            "promoted"
        } else {
            "retired"
        };
        self.conn().execute(
            "UPDATE filters SET status = ?2, updated_at = ?3 WHERE id = ?1",
            params![id, to, utc_now()],
        )?;
        self.journal_rule_event(id, event, Some(actor))?;
        Ok(())
    }

    /// Journal a rule change (promotion, retirement, edit). Auditing of
    /// suppression is a hard requirement (D-0006). `filter_id` -1 is the
    /// documented sentinel for a rejected proposal: no rule row exists, but
    /// the rejection must still be on the books with its reason.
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

    /// The rule-change journal, newest first (PLAN.md §2.4: every rule
    /// change is journaled, so suppression is explainable after an
    /// incident).
    pub fn list_rule_events(&self, limit: usize) -> crate::Result<Vec<RuleEvent>> {
        let conn = self.conn();
        let mut stmt = conn.prepare(
            "SELECT e.id, e.filter_id, e.event, e.detail, e.at,
                    f.pattern, f.source
             FROM rule_events e LEFT JOIN filters f ON f.id = e.filter_id
             ORDER BY e.id DESC LIMIT ?1",
        )?;
        let rows = stmt.query_map(params![limit as i64], |row| {
            Ok(RuleEvent {
                id: row.get(0)?,
                filter_id: row.get(1)?,
                event: row.get(2)?,
                detail: row.get(3)?,
                at: row.get(4)?,
                pattern: row.get(5)?,
                rule_source: row.get(6)?,
            })
        })?;
        rows.collect::<rusqlite::Result<Vec<_>>>()
            .map_err(Into::into)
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

/// Bring an older `filters` table up to the current schema without a wipe:
/// the evidence columns (`samples`, `expected_hit_rate`) arrive via
/// `ALTER TABLE ADD COLUMN` when `PRAGMA table_info` says they are missing.
/// Idempotent — a current database finds nothing to add and pays one
/// pragma. `CREATE TABLE IF NOT EXISTS` never touches an existing table, so
/// without this a database from before M6 would open without the columns the
/// proposal loop writes (D-0027).
fn migrate_filters(conn: &Connection) -> crate::Result<()> {
    let mut stmt = conn.prepare("PRAGMA table_info(filters)")?;
    let have: Vec<String> = stmt
        .query_map([], |row| row.get::<_, String>(1))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    for (name, decl) in [("samples", "TEXT"), ("expected_hit_rate", "REAL")] {
        if !have.iter().any(|c| c == name) {
            conn.execute_batch(&format!("ALTER TABLE filters ADD COLUMN {name} {decl};"))?;
        }
    }
    Ok(())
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
            .insert_filter(&NewFilter {
                source: Some("auth".into()),
                kind: "contains".into(),
                pattern: "session opened for user".into(),
                status: "proposed".into(),
                author: "learned".into(),
                justification: Some("routine pam session chatter".into()),
                samples: vec!["pam_unix(session): session opened for user a".into()],
                expected_hit_rate: Some(0.4),
            })
            .unwrap();
        st.bump_filter_hits(id, 12).unwrap();
        st.journal_rule_event(id, "promoted", Some("auto-promote threshold reached"))
            .unwrap();
        assert_eq!(st.filter_hits(id).unwrap(), 12);
        assert_eq!(st.rule_event_count().unwrap(), 2);
    }

    #[test]
    fn insert_journals_the_rule_with_its_author() {
        // D-0006's audit half: the insertion itself lands on the books, so
        // no caller can create a rule off the journal.
        let st = State::open(None).unwrap();
        let id = st
            .insert_filter(&NewFilter {
                source: None,
                kind: "regex".into(),
                pattern: "retry".into(),
                status: "proposed".into(),
                author: "operator".into(),
                justification: None,
                samples: vec![],
                expected_hit_rate: None,
            })
            .unwrap();
        let events = st.list_rule_events(10).unwrap();
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].event, "proposed");
        assert_eq!(events[0].filter_id, id);
        assert_eq!(events[0].detail.as_deref(), Some("author=operator"));
        assert_eq!(events[0].pattern.as_deref(), Some("retry"));
    }

    #[test]
    fn filter_roundtrip_carries_evidence() {
        let st = State::open(None).unwrap();
        let id = st
            .insert_filter(&NewFilter {
                source: Some("syslog".into()),
                kind: "regex".into(),
                pattern: r"CRON\[\d+\]".into(),
                status: "proposed".into(),
                author: "learned".into(),
                justification: Some("cron chatter".into()),
                samples: vec![
                    "CRON[1]: (root) CMD (x)".into(),
                    "CRON[2]: (root) CMD (y)".into(),
                ],
                expected_hit_rate: Some(0.25),
            })
            .unwrap();
        let row = st.get_filter(id).unwrap().unwrap();
        assert_eq!(row.status, "proposed");
        assert_eq!(row.author, "learned");
        assert_eq!(row.samples.len(), 2);
        assert_eq!(row.expected_hit_rate, Some(0.25));
        assert_eq!(st.list_filters().unwrap().len(), 1);
    }

    #[test]
    fn status_moves_follow_the_drawn_edges_and_journal() {
        let st = State::open(None).unwrap();
        let id = st
            .insert_filter(&NewFilter {
                source: None,
                kind: "contains".into(),
                pattern: "noise".into(),
                status: "proposed".into(),
                author: "learned".into(),
                justification: None,
                samples: vec![],
                expected_hit_rate: None,
            })
            .unwrap();

        // proposed -> active is a promotion, journaled with its actor
        st.set_filter_status(id, "active", "operator").unwrap();
        assert_eq!(st.get_filter(id).unwrap().unwrap().status, "active");
        // active -> retired is legal; retired is terminal
        st.set_filter_status(id, "retired", "operator").unwrap();
        assert_eq!(st.get_filter(id).unwrap().unwrap().status, "retired");
        for to in ["active", "proposed", "retired"] {
            let err = st.set_filter_status(id, to, "operator").unwrap_err();
            assert!(
                format!("{err}").contains("illegal status move"),
                "retired rule accepted move to {to}: {err}"
            );
        }
        // same-status no-ops are refused too: no journal noise
        let id2 = st
            .insert_filter(&NewFilter {
                source: None,
                kind: "contains".into(),
                pattern: "noise2".into(),
                status: "proposed".into(),
                author: "learned".into(),
                justification: None,
                samples: vec![],
                expected_hit_rate: None,
            })
            .unwrap();
        assert!(st.set_filter_status(id2, "proposed", "operator").is_err());
        // a missing id is an error, not a silent no-op
        assert!(st.set_filter_status(9999, "active", "operator").is_err());

        let events = st.list_rule_events(10).unwrap();
        let names: Vec<&str> = events.iter().map(|e| e.event.as_str()).collect();
        // newest first: id2's insertion, id's retirement, id's promotion,
        // id's insertion. The refused moves journaled nothing.
        assert_eq!(names, vec!["proposed", "retired", "promoted", "proposed"]);
    }

    #[test]
    fn rejected_proposals_journal_under_the_sentinel_id() {
        // No rule row exists for a rejected proposal, but the rejection is
        // still on the books with its reason (issue #7 scope item 4).
        let st = State::open(None).unwrap();
        st.journal_rule_event(
            -1,
            "rejected",
            Some("pattern matches a severity >= err line: kernel: I/O error"),
        )
        .unwrap();
        let events = st.list_rule_events(10).unwrap();
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].filter_id, -1);
        assert_eq!(events[0].event, "rejected");
        assert!(events[0].pattern.is_none());
        let detail = events[0].detail.clone().unwrap();
        assert!(detail.contains("severity >= err"));
    }

    #[test]
    fn an_old_schema_database_migrates_without_a_wipe() {
        // A database written before the evidence columns existed must open
        // with them added, keeping its rows (D-0027).
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("old.db");
        {
            let conn = Connection::open(&path).unwrap();
            conn.execute_batch(
                "CREATE TABLE filters (
                    id INTEGER PRIMARY KEY, source TEXT, kind TEXT NOT NULL,
                    pattern TEXT NOT NULL, status TEXT NOT NULL, author TEXT NOT NULL,
                    hits INTEGER NOT NULL DEFAULT 0, justification TEXT,
                    created_at TEXT NOT NULL, updated_at TEXT NOT NULL
                );
                INSERT INTO filters (source, kind, pattern, status, author, hits,
                                     justification, created_at, updated_at)
                VALUES ('auth', 'contains', 'old noise', 'active', 'operator', 3,
                        NULL, 't0', 't0');",
            )
            .unwrap();
        }
        let st = State::open(Some(&path)).unwrap();
        let rows = st.list_filters().unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].pattern, "old noise");
        assert_eq!(rows[0].hits, 3);
        assert!(rows[0].samples.is_empty());
        // and the new columns are writable on the migrated table
        let id = st
            .insert_filter(&NewFilter {
                source: None,
                kind: "contains".into(),
                pattern: "new".into(),
                status: "proposed".into(),
                author: "learned".into(),
                justification: None,
                samples: vec!["s".into()],
                expected_hit_rate: Some(0.1),
            })
            .unwrap();
        let row = st.get_filter(id).unwrap().unwrap();
        assert_eq!(row.samples, vec!["s".to_string()]);
        assert_eq!(row.expected_hit_rate, Some(0.1));
    }

    struct HookLog {
        events: Mutex<Vec<(String, FindingStatus)>>,
    }

    impl FindingHook for HookLog {
        fn on_transition(&self, finding: &Finding, from: FindingStatus) {
            self.events
                .lock()
                .expect("hook log")
                .push((finding.id.clone(), from));
        }
    }

    fn hook_log() -> HookLog {
        HookLog {
            events: Mutex::new(Vec::new()),
        }
    }

    #[test]
    fn lifecycle_chain_fires_the_hook_once_per_transition() {
        let st = State::open(None).unwrap();
        st.insert_finding(&sample_finding("f-1")).unwrap();
        let hook = hook_log();

        let f = st
            .transition_finding("f-1", FindingStatus::Acknowledged, Some(&hook))
            .unwrap()
            .unwrap();
        assert_eq!(f.status, FindingStatus::Acknowledged);
        assert_eq!(f.evidence, vec!["Failed password for root".to_string()]);

        let f = st
            .transition_finding("f-1", FindingStatus::Resolved, Some(&hook))
            .unwrap()
            .unwrap();
        assert_eq!(f.status, FindingStatus::Resolved);

        let events = hook.events.lock().unwrap();
        assert_eq!(events.len(), 2);
        assert_eq!(events[0], ("f-1".to_string(), FindingStatus::Open));
        assert_eq!(events[1], ("f-1".to_string(), FindingStatus::Acknowledged));
    }

    #[test]
    fn undrawn_edges_are_refused_and_fire_nothing() {
        let st = State::open(None).unwrap();
        st.insert_finding(&sample_finding("f-1")).unwrap();
        let hook = hook_log();
        // open -> resolved / dismissed skip the acknowledge step the plan
        // draws; a self-loop is no transition at all.
        for to in [
            FindingStatus::Resolved,
            FindingStatus::Dismissed,
            FindingStatus::Open,
        ] {
            let err = st.transition_finding("f-1", to, Some(&hook)).unwrap_err();
            assert!(
                matches!(err, crate::Error::InvalidTransition { .. }),
                "{err}"
            );
        }
        assert!(hook.events.lock().unwrap().is_empty());
        assert_eq!(
            st.get_finding("f-1").unwrap().unwrap().status,
            FindingStatus::Open
        );

        // A closed finding stays closed.
        st.transition_finding("f-1", FindingStatus::Acknowledged, None)
            .unwrap();
        st.transition_finding("f-1", FindingStatus::Dismissed, None)
            .unwrap();
        assert!(st
            .transition_finding("f-1", FindingStatus::Open, None)
            .is_err());
        assert_eq!(
            st.get_finding("f-1").unwrap().unwrap().status,
            FindingStatus::Dismissed
        );
    }

    #[test]
    fn transition_of_missing_id_is_none_not_a_write() {
        let st = State::open(None).unwrap();
        let hook = hook_log();
        assert!(st
            .transition_finding("nope", FindingStatus::Acknowledged, Some(&hook))
            .unwrap()
            .is_none());
        assert!(hook.events.lock().unwrap().is_empty());
    }

    #[test]
    fn transition_preserves_everything_but_status() {
        let st = State::open(None).unwrap();
        let before = sample_finding("f-1");
        st.insert_finding(&before).unwrap();
        let after = st
            .transition_finding("f-1", FindingStatus::Acknowledged, None)
            .unwrap()
            .unwrap();
        assert_eq!(after.id, before.id);
        assert_eq!(after.source, before.source);
        assert_eq!(after.category, before.category);
        assert_eq!(after.severity, before.severity);
        assert_eq!(after.impact, before.impact);
        assert_eq!(after.summary, before.summary);
        assert_eq!(after.evidence, before.evidence);
        assert_eq!(after.recommended_action, before.recommended_action);
        assert_eq!(after.confidence, before.confidence);
        assert_eq!(after.created_at, before.created_at);
        assert_eq!(after.status, FindingStatus::Acknowledged);
    }

    #[test]
    fn quarantine_roundtrip_and_review_stamp() {
        let st = State::open(None).unwrap();
        let id = st
            .insert_quarantine(
                "auth",
                &["sshd: Failed password for root".to_string()],
                &["not json".to_string(), "still not json".to_string()],
            )
            .unwrap();
        let list = st.list_quarantine().unwrap();
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].id, id);
        assert_eq!(list[0].source, "auth");
        assert_eq!(
            list[0].lines,
            vec!["sshd: Failed password for root".to_string()]
        );
        assert_eq!(list[0].replies.len(), 2);
        assert!(list[0].reviewed_at.is_none());
        assert!(st.mark_quarantine_reviewed(&id).unwrap());
        // A second stamp refuses: the first reviewer's time survives.
        assert!(!st.mark_quarantine_reviewed(&id).unwrap());
        assert!(!st.mark_quarantine_reviewed("nope").unwrap());
        let list = st.list_quarantine().unwrap();
        assert!(list[0].reviewed_at.is_some());
    }
}
