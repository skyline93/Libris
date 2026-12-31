//! Annotations: bookmarks, highlights and notes, with last-write-wins updates.

use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};

use crate::error::{AppError, Result};
use crate::state::{corrected_timestamp, now_ms};

/// One annotation stored for a book.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Annotation {
    /// Client-generated id (UUID v7).
    pub id: String,
    /// Book the annotation belongs to.
    pub book_id: String,
    /// `bookmark` for a single position, `highlight` for a range.
    pub kind: String,
    /// Highlight colour, or `underline`.
    pub color: Option<String>,
    /// EPUB CFI of the position or range.
    pub cfi: String,
    /// Spine item href the annotation falls in, when known.
    pub section_href: Option<String>,
    /// Position in the book, 0 to 1.
    pub fraction: f64,
    /// Selected text, or the text at a bookmark.
    pub text: String,
    /// Text before the selection, used to repair the anchor.
    pub prefix: Option<String>,
    /// Text after the selection, used to repair the anchor.
    pub suffix: Option<String>,
    /// Note attached to the annotation.
    pub note: Option<String>,
    /// Creation time, in Unix milliseconds.
    pub created_at: i64,
    /// Time of the last edit, from the client's corrected clock.
    pub updated_at: i64,
    /// Deletion tombstone, in Unix milliseconds.
    pub deleted_at: Option<i64>,
}

const KINDS: [&str; 2] = ["bookmark", "highlight"];
const COLORS: [&str; 6] = ["yellow", "green", "blue", "pink", "purple", "underline"];
const MAX_TEXT: usize = 10_000;
const MAX_NOTE: usize = 50_000;

/// List the live annotations of a book in reading order.
///
/// # Errors
///
/// Returns an error when the query fails.
pub fn list(conn: &Connection, book_id: &str) -> Result<Vec<Annotation>> {
    let mut stmt = conn.prepare(
        "SELECT id, book_id, kind, color, cfi, section_href, fraction, text, prefix, suffix,
                note, created_at, updated_at, deleted_at
         FROM annotations
         WHERE book_id = ?1 AND deleted_at IS NULL
         ORDER BY created_at ASC",
    )?;
    let rows = stmt.query_map([book_id], map_row)?;
    Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
}

/// Read one annotation, including deleted ones.
///
/// # Errors
///
/// Returns an error when the query fails.
pub fn get(conn: &Connection, id: &str) -> Result<Option<Annotation>> {
    let annotation = conn
        .query_row(
            "SELECT id, book_id, kind, color, cfi, section_href, fraction, text, prefix, suffix,
                    note, created_at, updated_at, deleted_at
             FROM annotations WHERE id = ?1",
            [id],
            map_row,
        )
        .optional()?;
    Ok(annotation)
}

/// Insert or update an annotation, keeping the newest write.
///
/// Returns the stored row. A write older than the stored one is reported as
/// stale with the current row.
///
/// # Errors
///
/// Returns a `400` for invalid fields, a `404` for an unknown book, or an
/// internal error when the database fails.
pub fn upsert(conn: &Connection, mut annotation: Annotation) -> Result<Outcome> {
    validate(&annotation)?;
    ensure_book(conn, &annotation.book_id)?;

    let now = now_ms();
    annotation.updated_at = corrected_timestamp(annotation.updated_at, now);
    if annotation.created_at <= 0 {
        annotation.created_at = now;
    } else {
        annotation.created_at = corrected_timestamp(annotation.created_at, now);
    }
    if let Some(deleted_at) = annotation.deleted_at {
        annotation.deleted_at = Some(corrected_timestamp(deleted_at, now));
    }

    if let Some(current) = get(conn, &annotation.id)?
        && annotation.updated_at < current.updated_at
    {
        return Ok(Outcome::Stale(current));
    }

    conn.execute(
        "INSERT INTO annotations (id, book_id, kind, color, cfi, section_href, fraction, text,
                                  prefix, suffix, note, created_at, updated_at, deleted_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14)
         ON CONFLICT(id) DO UPDATE SET
           kind = excluded.kind,
           color = excluded.color,
           cfi = excluded.cfi,
           section_href = excluded.section_href,
           fraction = excluded.fraction,
           text = excluded.text,
           prefix = excluded.prefix,
           suffix = excluded.suffix,
           note = excluded.note,
           updated_at = excluded.updated_at,
           deleted_at = excluded.deleted_at",
        params![
            annotation.id,
            annotation.book_id,
            annotation.kind,
            annotation.color,
            annotation.cfi,
            annotation.section_href,
            annotation.fraction,
            annotation.text,
            annotation.prefix,
            annotation.suffix,
            annotation.note,
            annotation.created_at,
            annotation.updated_at,
            annotation.deleted_at,
        ],
    )?;

    Ok(Outcome::Saved(annotation))
}

/// Mark an annotation as deleted, keeping a tombstone for sync.
///
/// # Errors
///
/// Returns a `404` for an unknown annotation, or an internal error when the
/// database fails.
pub fn soft_delete(conn: &Connection, id: &str) -> Result<bool> {
    let now = now_ms();
    let changed = conn.execute(
        "UPDATE annotations SET deleted_at = ?2, updated_at = ?2 WHERE id = ?1 AND deleted_at IS NULL",
        params![id, now],
    )?;
    Ok(changed > 0)
}

/// What happened to an upsert.
#[derive(Debug)]
pub enum Outcome {
    /// The write was stored.
    Saved(Annotation),
    /// The write was older than the stored row; the current row is returned.
    Stale(Annotation),
}

fn validate(annotation: &Annotation) -> Result<()> {
    if !KINDS.contains(&annotation.kind.as_str()) {
        return Err(AppError::bad_request(
            "invalid_annotation",
            "unknown annotation kind",
        ));
    }
    if annotation.updated_at <= 0 {
        return Err(AppError::bad_request(
            "invalid_annotation",
            "updated_at must be a positive timestamp",
        ));
    }
    if annotation.cfi.trim().is_empty() {
        return Err(AppError::bad_request(
            "invalid_annotation",
            "cfi is required",
        ));
    }
    if let Some(color) = &annotation.color
        && !COLORS.contains(&color.as_str())
    {
        return Err(AppError::bad_request(
            "invalid_annotation",
            "unknown highlight colour",
        ));
    }
    if annotation.text.chars().count() > MAX_TEXT {
        return Err(AppError::bad_request(
            "invalid_annotation",
            "selected text is too long",
        ));
    }
    if annotation
        .note
        .as_ref()
        .is_some_and(|note| note.chars().count() > MAX_NOTE)
    {
        return Err(AppError::bad_request(
            "invalid_annotation",
            "note is too long",
        ));
    }
    Ok(())
}

fn ensure_book(conn: &Connection, book_id: &str) -> Result<()> {
    let found = conn.query_row(
        "SELECT 1 FROM books WHERE id = ?1 AND deleted_at IS NULL",
        [book_id],
        |_| Ok(()),
    );
    found.map_err(|_| AppError::not_found("book not found"))
}

fn map_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<Annotation> {
    Ok(Annotation {
        id: row.get(0)?,
        book_id: row.get(1)?,
        kind: row.get(2)?,
        color: row.get(3)?,
        cfi: row.get(4)?,
        section_href: row.get(5)?,
        fraction: row.get(6)?,
        text: row.get(7)?,
        prefix: row.get(8)?,
        suffix: row.get(9)?,
        note: row.get(10)?,
        created_at: row.get(11)?,
        updated_at: row.get(12)?,
        deleted_at: row.get(13)?,
    })
}
