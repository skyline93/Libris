//! Reading progress: one row per book, last write wins by `updated_at`.

use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};

use crate::error::{AppError, Result};
use crate::state::{corrected_timestamp, now_ms};

/// Stored progress for one book.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Progress {
    /// Reading position as an EPUB CFI.
    pub cfi: String,
    /// Spine item href the position falls in.
    pub section_href: Option<String>,
    /// Position in the book, 0 to 1.
    pub fraction: f64,
    /// Seconds spent reading this book so far.
    pub time_spent_sec: i64,
    /// Last time the book was opened, in Unix milliseconds.
    pub last_opened_at: i64,
    /// Time of this write, from the client's corrected clock.
    pub updated_at: i64,
}

/// Fields a client may send when saving progress.
#[derive(Debug, Deserialize)]
pub struct ProgressUpdate {
    /// Reading position as an EPUB CFI.
    pub cfi: String,
    /// Spine item href the position falls in.
    pub section_href: Option<String>,
    /// Position in the book, 0 to 1.
    pub fraction: f64,
    /// Seconds to add to the time spent so far.
    #[serde(default)]
    pub time_spent_sec: i64,
    /// Time of the edit, from the client's corrected clock.
    pub updated_at: i64,
}

/// Read the stored progress for a book, if any.
///
/// # Errors
///
/// Returns an error when the query fails.
pub fn get(conn: &Connection, book_id: &str) -> Result<Option<Progress>> {
    let progress = conn
        .query_row(
            "SELECT cfi, section_href, fraction, time_spent_sec, last_opened_at, updated_at
             FROM progress WHERE book_id = ?1",
            [book_id],
            |row| {
                Ok(Progress {
                    cfi: row.get(0)?,
                    section_href: row.get(1)?,
                    fraction: row.get(2)?,
                    time_spent_sec: row.get(3)?,
                    last_opened_at: row.get(4)?,
                    updated_at: row.get(5)?,
                })
            },
        )
        .optional()?;
    Ok(progress)
}

/// What happened to a progress write.
#[derive(Debug)]
pub enum Outcome {
    /// The write was stored.
    Saved(Progress),
    /// The write was older than the stored row; the current row is returned.
    Stale(Progress),
}

/// Save progress, keeping the newest write and updating the book's status.
///
/// # Errors
///
/// Returns a `404` for an unknown book, or an internal error when the database
/// fails.
pub fn upsert(conn: &Connection, book_id: &str, mut update: ProgressUpdate) -> Result<Outcome> {
    let exists = conn.query_row(
        "SELECT 1 FROM books WHERE id = ?1 AND deleted_at IS NULL",
        [book_id],
        |_| Ok(()),
    );
    if exists.is_err() {
        return Err(AppError::not_found("book not found"));
    }

    let now = now_ms();
    update.updated_at = corrected_timestamp(update.updated_at, now);

    let current = get(conn, book_id)?;
    if let Some(current) = &current {
        if update.updated_at < current.updated_at {
            return Ok(Outcome::Stale(current.clone()));
        }
        // A replayed write carries the same timestamp; its time was already
        // counted, so return the stored row instead of adding it twice.
        if update.updated_at == current.updated_at {
            return Ok(Outcome::Saved(current.clone()));
        }
    }

    let spent = current
        .as_ref()
        .map_or(0, |progress| progress.time_spent_sec)
        + update.time_spent_sec.max(0);
    let opened_at = now;

    conn.execute(
        "INSERT INTO progress (book_id, cfi, section_href, fraction, time_spent_sec,
                               last_opened_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
         ON CONFLICT(book_id) DO UPDATE SET
           cfi = excluded.cfi,
           section_href = excluded.section_href,
           fraction = excluded.fraction,
           time_spent_sec = excluded.time_spent_sec,
           last_opened_at = excluded.last_opened_at,
           updated_at = excluded.updated_at",
        params![
            book_id,
            update.cfi,
            update.section_href,
            update.fraction,
            spent,
            opened_at,
            update.updated_at
        ],
    )?;
    update_book_status(conn, book_id, update.fraction)?;

    Ok(Outcome::Saved(Progress {
        cfi: update.cfi,
        section_href: update.section_href,
        fraction: update.fraction,
        time_spent_sec: spent,
        last_opened_at: opened_at,
        updated_at: update.updated_at,
    }))
}

/// Reading status currently stored for a live book.
///
/// # Errors
///
/// Returns an error when the query fails.
pub fn book_status(conn: &Connection, book_id: &str) -> Result<Option<String>> {
    Ok(conn
        .query_row(
            "SELECT status FROM books WHERE id = ?1 AND deleted_at IS NULL",
            [book_id],
            |row| row.get(0),
        )
        .optional()?)
}

fn update_book_status(conn: &Connection, book_id: &str, fraction: f64) -> Result<()> {
    let status = if fraction >= 0.995 {
        "finished"
    } else {
        "reading"
    };
    // Derived from progress, so it must not move `books.updated_at`: an
    // offline status edit compares against that timestamp.
    conn.execute(
        "UPDATE books SET status = ?2,
                finished_at = CASE WHEN ?2 = 'finished' THEN COALESCE(finished_at, ?3)
                                   ELSE NULL END
         WHERE id = ?1 AND deleted_at IS NULL AND (status = 'none' OR status = 'want' OR ?2 = 'finished')",
        params![book_id, status, now_ms()],
    )?;
    Ok(())
}
