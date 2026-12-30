//! Library listing.

use axum::Json;
use axum::extract::State;
use serde::Serialize;

use crate::error::Result;
use crate::state::AppState;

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

/// Response body for the library listing.
#[derive(Debug, Serialize)]
pub struct BookList {
    /// Books, without deleted ones.
    pub books: Vec<BookSummary>,
}

/// List every book in the library.
///
/// # Errors
///
/// Returns an error when the query fails.
pub async fn list(State(state): State<AppState>) -> Result<Json<BookList>> {
    let conn = state.db.conn()?;
    let mut stmt = conn.prepare(
        "SELECT b.id, b.title, b.sort_title, b.authors, b.status, b.cover_ext, b.added_at,
                p.last_opened_at
         FROM books b
         LEFT JOIN progress p ON p.book_id = b.id
         WHERE b.deleted_at IS NULL
         ORDER BY COALESCE(p.last_opened_at, b.added_at) DESC",
    )?;

    let rows = stmt.query_map([], |row| {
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
    })?;

    let books = rows.collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(Json(BookList { books }))
}
