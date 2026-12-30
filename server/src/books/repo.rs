//! Book rows: listing, lookup, insertion and soft deletion.

use rusqlite::{Connection, OptionalExtension, params};
use serde::Serialize;

use crate::books::epub_meta::TocItem;
use crate::error::Result;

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
                               b.added_at, p.last_opened_at";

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

/// List every live book, most recently opened or added first.
///
/// # Errors
///
/// Returns an error when the query fails.
pub fn list(conn: &Connection) -> Result<Vec<BookSummary>> {
    let sql = format!(
        "SELECT {SUMMARY_COLUMNS} FROM books b LEFT JOIN progress p ON p.book_id = b.id
         WHERE b.deleted_at IS NULL
         ORDER BY COALESCE(p.last_opened_at, b.added_at) DESC"
    );
    let mut stmt = conn.prepare(&sql)?;
    let rows = stmt.query_map([], map_summary)?;
    Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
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
            let toc: Option<String> = row.get(15)?;
            Ok(BookDetail {
                summary: map_summary(row)?,
                format: row.get(8)?,
                file_size: row.get(9)?,
                file_hash: row.get(10)?,
                language: row.get(11)?,
                publisher: row.get(12)?,
                published_at: row.get(13)?,
                description: row.get(14)?,
                toc: toc
                    .and_then(|json| serde_json::from_str(&json).ok())
                    .unwrap_or_default(),
                section_count: row.get(16)?,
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
    Ok(BookSummary {
        id: row.get(0)?,
        title: row.get(1)?,
        sort_title: row.get(2)?,
        authors: serde_json::from_str(&authors).unwrap_or_default(),
        status: row.get(4)?,
        cover_ext: row.get(5)?,
        added_at: row.get(6)?,
        last_opened_at: row.get(7)?,
    })
}
