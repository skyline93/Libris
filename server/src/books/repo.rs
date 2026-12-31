//! Book rows: listing, lookup, insertion, updates and soft deletion.

use rusqlite::{Connection, OptionalExtension, params, params_from_iter};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::books::epub_meta::TocItem;
use crate::error::{AppError, Result};
use crate::state::corrected_timestamp;

/// One row in the library grid.
#[derive(Debug, Serialize)]
pub struct BookSummary {
    /// Book id.
    pub id: String,
    /// Title as stored at import time.
    pub title: String,
    /// Title used for sorting.
    pub sort_title: String,
    /// Author names.
    pub authors: Vec<String>,
    /// Reading status: none, want, reading or finished.
    pub status: String,
    /// Cover image extension, when the book has one.
    pub cover_ext: Option<String>,
    /// When the book was imported, in Unix milliseconds.
    pub added_at: i64,
    /// When the book was last opened, in Unix milliseconds.
    pub last_opened_at: Option<i64>,
    /// Time of the last edit, from the client's corrected clock.
    pub updated_at: i64,
    /// Per-book reader appearance overrides, when set.
    pub reader_overrides: Option<Value>,
}

/// Everything the reader needs to open a book.
#[derive(Debug, Serialize)]
pub struct BookDetail {
    /// Summary fields shared with the library grid.
    #[serde(flatten)]
    pub summary: BookSummary,
    /// Book format, always `epub` today.
    pub format: String,
    /// Size of the stored file in bytes.
    pub file_size: i64,
    /// Content hash used as the storage key and `ETag`.
    pub file_hash: String,
    /// Primary language tag.
    pub language: Option<String>,
    /// Publisher name.
    pub publisher: Option<String>,
    /// Publication date as written in the book.
    pub published_at: Option<String>,
    /// Description text.
    pub description: Option<String>,
    /// Table of contents.
    pub toc: Vec<TocItem>,
    /// Number of spine items.
    pub section_count: i64,
}

/// Values captured when a new book is stored.
#[derive(Debug)]
pub struct NewBook<'a> {
    /// Content hash.
    pub file_hash: &'a str,
    /// File size in bytes.
    pub file_size: i64,
    /// Title.
    pub title: &'a str,
    /// Author names.
    pub authors: &'a [String],
    /// Language tag.
    pub language: Option<&'a str>,
    /// Publisher.
    pub publisher: Option<&'a str>,
    /// Description.
    pub description: Option<&'a str>,
    /// Publication date.
    pub published_at: Option<&'a str>,
    /// Table of contents.
    pub toc: &'a [TocItem],
    /// Cover extension, when a cover was stored.
    pub cover_ext: Option<&'a str>,
    /// Number of spine items.
    pub section_count: i64,
}

const SUMMARY_COLUMNS: &str = "b.id, b.title, b.sort_title, b.authors, b.status, b.cover_ext, \
                               b.added_at, p.last_opened_at, b.updated_at, b.reader_overrides";

/// Reading statuses a book can have.
pub const STATUSES: [&str; 4] = ["none", "want", "reading", "finished"];

/// How the library list is ordered.
const SORTS: [(&str, &str); 4] = [
    ("recent", "COALESCE(p.last_opened_at, b.added_at) DESC"),
    ("title", "b.sort_title ASC"),
    ("author", "b.authors ASC, b.sort_title ASC"),
    ("added", "b.added_at DESC"),
];

/// Filters and ordering for the library list.
#[derive(Debug, Default)]
pub struct ListQuery {
    /// One of `recent`, `title`, `author` or `added`; defaults to `recent`.
    pub sort: Option<String>,
    /// Restrict to one reading status.
    pub status: Option<String>,
    /// Restrict to the books in one collection.
    pub collection: Option<String>,
    /// Match the title or an author.
    pub q: Option<String>,
}

/// Fields a client may change on a book.
#[derive(Debug, Default, Deserialize)]
pub struct BookPatch {
    /// New reading status.
    pub status: Option<String>,
    /// New title.
    pub title: Option<String>,
    /// Per-book reader appearance overrides; an empty object clears them.
    pub reader_overrides: Option<Value>,
    /// Time of the edit, from the client's corrected clock. Defaults to the
    /// server time when absent.
    pub updated_at: Option<i64>,
}

/// What happened to a book update.
#[derive(Debug)]
pub enum Outcome {
    /// The write was stored.
    Saved(BookSummary),
    /// The write was older than the stored row; the current row is returned.
    Stale(BookSummary),
}

/// Find a live book whose content hash matches.
///
/// # Errors
///
/// Returns an error when the query fails.
pub fn find_by_hash(conn: &Connection, hash: &str) -> Result<Option<BookSummary>> {
    let sql = format!(
        "SELECT {SUMMARY_COLUMNS} FROM books b LEFT JOIN progress p ON p.book_id = b.id
         WHERE b.file_hash = ?1 AND b.deleted_at IS NULL"
    );
    let mut stmt = conn.prepare(&sql)?;
    let book = stmt.query_row([hash], map_summary).optional()?;
    Ok(book)
}

/// List live books, filtered and ordered by the query.
///
/// # Errors
///
/// Returns a `400` error for an unknown sort or status, or an internal error
/// when the query fails.
pub fn list(conn: &Connection, query: &ListQuery) -> Result<Vec<BookSummary>> {
    let order = match query.sort.as_deref() {
        None => "COALESCE(p.last_opened_at, b.added_at) DESC",
        Some(sort) => SORTS
            .iter()
            .find(|(name, _)| *name == sort)
            .map(|(_, order)| *order)
            .ok_or_else(|| AppError::bad_request("invalid_sort", format!("unknown sort {sort}")))?,
    };
    if let Some(status) = query.status.as_deref()
        && !STATUSES.contains(&status)
    {
        return Err(AppError::bad_request(
            "invalid_status",
            format!("unknown status {status}"),
        ));
    }

    let mut sql = format!(
        "SELECT {SUMMARY_COLUMNS} FROM books b LEFT JOIN progress p ON p.book_id = b.id
         WHERE b.deleted_at IS NULL"
    );
    let mut values: Vec<String> = Vec::new();
    if let Some(status) = &query.status {
        sql.push_str(" AND b.status = ?");
        values.push(status.clone());
    }
    if let Some(collection) = &query.collection {
        sql.push_str(
            " AND EXISTS (SELECT 1 FROM collection_items ci
                          WHERE ci.collection_id = ? AND ci.book_id = b.id)",
        );
        values.push(collection.clone());
    }
    if let Some(term) = query.q.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        let pattern = format!("%{}%", escape_like(term));
        sql.push_str(" AND (b.title LIKE ? ESCAPE '\\' OR b.authors LIKE ? ESCAPE '\\')");
        values.push(pattern.clone());
        values.push(pattern);
    }
    sql.push_str(" ORDER BY ");
    sql.push_str(order);

    let mut stmt = conn.prepare(&sql)?;
    let rows = stmt.query_map(params_from_iter(values.iter()), map_summary)?;
    Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
}

fn escape_like(term: &str) -> String {
    term.replace('\\', "\\\\")
        .replace('%', "\\%")
        .replace('_', "\\_")
}

/// Fetch the summary fields for one live book.
///
/// # Errors
///
/// Returns an error when the query fails.
pub fn get_summary(conn: &Connection, id: &str) -> Result<Option<BookSummary>> {
    let sql = format!(
        "SELECT {SUMMARY_COLUMNS} FROM books b LEFT JOIN progress p ON p.book_id = b.id
         WHERE b.id = ?1 AND b.deleted_at IS NULL"
    );
    let mut stmt = conn.prepare(&sql)?;
    let book = stmt.query_row([id], map_summary).optional()?;
    Ok(book)
}

/// Change a book's status, title or reader overrides, keeping the newest write.
///
/// Returns `None` when the book does not exist.
///
/// # Errors
///
/// Returns a `400` error for an unknown status, or an internal error when the
/// update fails.
pub fn update(conn: &Connection, id: &str, patch: &BookPatch) -> Result<Option<Outcome>> {
    if let Some(status) = patch.status.as_deref()
        && !STATUSES.contains(&status)
    {
        return Err(AppError::bad_request(
            "invalid_status",
            format!("unknown status {status}"),
        ));
    }

    let Some(existing) = get_summary(conn, id)? else {
        return Ok(None);
    };
    let now = crate::state::now_ms();
    let updated_at = patch
        .updated_at
        .map_or(now, |timestamp| corrected_timestamp(timestamp, now));
    if updated_at < existing.updated_at {
        return Ok(Some(Outcome::Stale(existing)));
    }

    let title = patch
        .title
        .as_deref()
        .map(str::trim)
        .filter(|title| !title.is_empty())
        .unwrap_or(&existing.title);
    let reader_overrides = match &patch.reader_overrides {
        None => existing.reader_overrides.as_ref().map(ToString::to_string),
        Some(Value::Object(map)) if map.is_empty() => None,
        Some(Value::Null) => None,
        Some(value) => Some(value.to_string()),
    };
    conn.execute(
        "UPDATE books SET
           title = ?2,
           sort_title = ?3,
           status = COALESCE(?4, status),
           finished_at = CASE WHEN ?4 IS NULL THEN finished_at
                              WHEN ?4 = 'finished' THEN COALESCE(finished_at, ?5) ELSE NULL END,
           reader_overrides = ?6,
           updated_at = ?5
         WHERE id = ?1 AND deleted_at IS NULL",
        params![
            id,
            title,
            title.to_lowercase(),
            patch.status,
            updated_at,
            reader_overrides
        ],
    )?;
    Ok(get_summary(conn, id)?.map(Outcome::Saved))
}

/// Fetch one live book with its detail fields.
///
/// # Errors
///
/// Returns an error when the query fails.
pub fn get(conn: &Connection, id: &str) -> Result<Option<BookDetail>> {
    let sql = format!(
        "SELECT {SUMMARY_COLUMNS}, b.format, b.file_size, b.file_hash, b.language, b.publisher,
                b.published_at, b.description, b.toc, b.section_count
         FROM books b LEFT JOIN progress p ON p.book_id = b.id
         WHERE b.id = ?1 AND b.deleted_at IS NULL"
    );
    let mut stmt = conn.prepare(&sql)?;
    let detail = stmt
        .query_row([id], |row| {
            let toc: Option<String> = row.get(17)?;
            Ok(BookDetail {
                summary: map_summary(row)?,
                format: row.get(10)?,
                file_size: row.get(11)?,
                file_hash: row.get(12)?,
                language: row.get(13)?,
                publisher: row.get(14)?,
                published_at: row.get(15)?,
                description: row.get(16)?,
                toc: toc
                    .and_then(|json| serde_json::from_str(&json).ok())
                    .unwrap_or_default(),
                section_count: row.get(18)?,
            })
        })
        .optional()?;
    Ok(detail)
}

/// Insert a new book row and return its summary.
///
/// # Errors
///
/// Returns an error when the insert fails.
pub fn insert(conn: &Connection, new: &NewBook<'_>) -> Result<BookSummary> {
    let id = uuid::Uuid::now_v7().to_string();
    let now = crate::state::now_ms();
    let sort_title = new.title.to_lowercase();
    let authors = serde_json::to_string(new.authors).unwrap_or_else(|_| "[]".to_owned());
    let toc = serde_json::to_string(new.toc).unwrap_or_else(|_| "[]".to_owned());

    conn.execute(
        "INSERT INTO books (id, file_hash, file_size, format, title, sort_title, authors,
                            language, publisher, published_at, description, toc, section_count,
                            cover_ext, status, added_at, updated_at)
         VALUES (?1, ?2, ?3, 'epub', ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, 'none', ?14, ?14)",
        params![
            id,
            new.file_hash,
            new.file_size,
            new.title,
            sort_title,
            authors,
            new.language,
            new.publisher,
            new.published_at,
            new.description,
            toc,
            new.section_count,
            new.cover_ext,
            now,
        ],
    )?;

    Ok(BookSummary {
        id,
        title: new.title.to_owned(),
        sort_title,
        authors: new.authors.to_vec(),
        status: "none".to_owned(),
        cover_ext: new.cover_ext.map(ToOwned::to_owned),
        added_at: now,
        last_opened_at: None,
        updated_at: now,
        reader_overrides: None,
    })
}

/// Mark a book as deleted.
///
/// # Errors
///
/// Returns an error when the update fails.
pub fn soft_delete(conn: &Connection, id: &str) -> Result<bool> {
    let now = crate::state::now_ms();
    let changed = conn.execute(
        "UPDATE books SET deleted_at = ?2, updated_at = ?2 WHERE id = ?1 AND deleted_at IS NULL",
        params![id, now],
    )?;
    Ok(changed > 0)
}

/// Record that a book's chapters are in the search index.
///
/// # Errors
///
/// Returns an error when the update fails.
pub fn mark_indexed(conn: &Connection, id: &str) -> Result<()> {
    let now = crate::state::now_ms();
    conn.execute(
        "UPDATE books SET indexed_at = ?2 WHERE id = ?1",
        params![id, now],
    )?;
    Ok(())
}

/// Ids and hashes of live books that were never indexed for search.
///
/// # Errors
///
/// Returns an error when the query fails.
pub fn unindexed_books(conn: &Connection) -> Result<Vec<(String, String)>> {
    let mut stmt = conn.prepare(
        "SELECT id, file_hash FROM books
         WHERE deleted_at IS NULL AND indexed_at IS NULL
         ORDER BY added_at",
    )?;
    let rows = stmt.query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?;
    Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
}

fn map_summary(row: &rusqlite::Row<'_>) -> rusqlite::Result<BookSummary> {
    let authors: String = row.get(3)?;
    let reader_overrides: Option<String> = row.get(9)?;
    Ok(BookSummary {
        id: row.get(0)?,
        title: row.get(1)?,
        sort_title: row.get(2)?,
        authors: serde_json::from_str(&authors).unwrap_or_default(),
        status: row.get(4)?,
        cover_ext: row.get(5)?,
        added_at: row.get(6)?,
        last_opened_at: row.get(7)?,
        updated_at: row.get(8)?,
        reader_overrides: reader_overrides.and_then(|json| serde_json::from_str(&json).ok()),
    })
}
