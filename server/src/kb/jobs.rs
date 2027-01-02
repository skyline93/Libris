//! Durable per-unit work records.
//!
//! Every extraction is recorded against the knowledge-base version it belongs
//! to. A build that is interrupted resumes where it stopped; a build for a new
//! version starts clean. Repeating a finished unit is a no-op.

use rusqlite::{Connection, OptionalExtension, params};

use crate::error::Result;
use crate::state::now_ms;
use crate::store::model::KbVersion;

/// Kind of work a job describes.
pub const EXTRACT: &str = "extract";

/// Mark a unit as running, resetting it when it was left behind.
///
/// # Errors
///
/// Returns an error when the job cannot be written.
pub fn begin(
    conn: &Connection,
    book: &str,
    kind: &str,
    unit: &str,
    version: KbVersion,
) -> Result<()> {
    conn.execute(
        "INSERT INTO jobs (id, book_id, kind, unit, state, attempts, kb_version, updated_at)
         VALUES (?1, ?2, ?3, ?4, 'running', 1, ?5, ?6)
         ON CONFLICT(book_id, kind, unit, kb_version) DO UPDATE SET
           state = 'running', attempts = jobs.attempts + 1, updated_at = excluded.updated_at",
        params![
            uuid::Uuid::now_v7().to_string(),
            book,
            kind,
            unit,
            version.0,
            now_ms()
        ],
    )?;
    Ok(())
}

/// Mark a unit as finished.
///
/// # Errors
///
/// Returns an error when the job cannot be written.
pub fn finish(
    conn: &Connection,
    book: &str,
    kind: &str,
    unit: &str,
    version: KbVersion,
) -> Result<()> {
    conn.execute(
        "UPDATE jobs SET state = 'done', updated_at = ?5
         WHERE book_id = ?1 AND kind = ?2 AND unit = ?3 AND kb_version = ?4",
        params![book, kind, unit, version.0, now_ms()],
    )?;
    Ok(())
}

/// Mark a unit as failed with a reason. A failed unit is retried on the next
/// build; the reason is kept for the report and the logs.
///
/// # Errors
///
/// Returns an error when the job cannot be written.
pub fn fail(
    conn: &Connection,
    book: &str,
    kind: &str,
    unit: &str,
    version: KbVersion,
    reason: &str,
) -> Result<()> {
    conn.execute(
        "UPDATE jobs SET state = 'failed', reason = ?6, updated_at = ?5
         WHERE book_id = ?1 AND kind = ?2 AND unit = ?3 AND kb_version = ?4",
        params![book, kind, unit, version.0, now_ms(), reason],
    )?;
    Ok(())
}

/// Whether a unit is already finished for a version.
///
/// # Errors
///
/// Returns an error when the job cannot be read.
pub fn done(
    conn: &Connection,
    book: &str,
    kind: &str,
    unit: &str,
    version: KbVersion,
) -> Result<bool> {
    let state: Option<String> = conn
        .query_row(
            "SELECT state FROM jobs
             WHERE book_id = ?1 AND kind = ?2 AND unit = ?3 AND kb_version = ?4",
            params![book, kind, unit, version.0],
            |row| row.get(0),
        )
        .optional()?;
    Ok(state.as_deref() == Some("done"))
}

/// Count jobs in each state for one version.
///
/// # Errors
///
/// Returns an error when the jobs cannot be read.
pub fn counts(conn: &Connection, book: &str, version: KbVersion) -> Result<(usize, usize, usize)> {
    let mut stmt = conn.prepare(
        "SELECT state, COUNT(*) FROM jobs WHERE book_id = ?1 AND kb_version = ?2 GROUP BY state",
    )?;
    let rows = stmt.query_map(params![book, version.0], |row| {
        Ok((row.get::<_, String>(0)?, row.get::<_, i64>(1)?))
    })?;
    let (mut done, mut failed, mut running) = (0, 0, 0);
    for row in rows {
        let (state, count) = row?;
        let count = usize::try_from(count).unwrap_or(0);
        match state.as_str() {
            "done" => done += count,
            "failed" => failed += count,
            _ => running += count,
        }
    }
    Ok((done, failed, running))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::Db;

    #[test]
    fn a_unit_runs_once_and_can_be_retried() {
        let db = Db::open_in_memory().expect("database");
        let conn = db.conn().expect("connection");
        conn.execute(
            "INSERT INTO books (id, file_hash, file_size, title, sort_title, added_at, updated_at)
             VALUES ('b', 'h', 1, 'T', 't', 0, 0)",
            [],
        )
        .expect("book");
        let version = KbVersion(1);
        assert!(!done(&conn, "b", EXTRACT, "b:0:0", version).expect("done"));
        begin(&conn, "b", EXTRACT, "b:0:0", version).expect("begin");
        assert!(!done(&conn, "b", EXTRACT, "b:0:0", version).expect("done"));
        finish(&conn, "b", EXTRACT, "b:0:0", version).expect("finish");
        assert!(done(&conn, "b", EXTRACT, "b:0:0", version).expect("done"));
        begin(&conn, "b", EXTRACT, "b:0:1", version).expect("begin");
        fail(&conn, "b", EXTRACT, "b:0:1", version, "bad json").expect("fail");
        assert_eq!(counts(&conn, "b", version).expect("counts"), (1, 1, 0));
        begin(&conn, "b", EXTRACT, "b:0:1", version).expect("retry");
        let attempts: i64 = conn
            .query_row(
                "SELECT attempts FROM jobs WHERE unit = 'b:0:1'",
                [],
                |row| row.get(0),
            )
            .expect("attempts");
        assert_eq!(attempts, 2);
    }
}
