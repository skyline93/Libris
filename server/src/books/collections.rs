//! Collections: named groups of books.

use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};

use crate::error::{AppError, Result};

/// A collection with the live books it contains.
#[derive(Debug, Serialize)]
pub struct Collection {
    /// Collection id.
    pub id: String,
    /// Display name.
    pub name: String,
    /// Manual ordering among collections.
    pub sort_order: i64,
    /// When the collection was created, in Unix milliseconds.
    pub created_at: i64,
    /// When the collection was last changed, in Unix milliseconds.
    pub updated_at: i64,
    /// Ids of the books in the collection, in collection order.
    pub book_ids: Vec<String>,
}

/// Fields a client sends to create a collection.
#[derive(Debug, Deserialize)]
pub struct NewCollection {
    /// Client-generated id, for an idempotent create.
    pub id: Option<String>,
    /// Display name.
    pub name: String,
}

/// Fields a client sends to rename a collection.
#[derive(Debug, Deserialize)]
pub struct RenameCollection {
    /// New display name.
    pub name: String,
}

/// List live collections with their members.
///
/// # Errors
///
/// Returns an error when the query fails.
pub fn list(conn: &Connection) -> Result<Vec<Collection>> {
    let mut stmt = conn.prepare(
        "SELECT id, name, sort_order, created_at, updated_at FROM collections
         WHERE deleted_at IS NULL ORDER BY sort_order, name",
    )?;
    let collections = stmt
        .query_map([], |row| {
            Ok(Collection {
                id: row.get(0)?,
                name: row.get(1)?,
                sort_order: row.get(2)?,
                created_at: row.get(3)?,
                updated_at: row.get(4)?,
                book_ids: Vec::new(),
            })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;

    collections
        .into_iter()
        .map(|mut collection| {
            collection.book_ids = book_ids(conn, &collection.id)?;
            Ok(collection)
        })
        .collect()
}

/// Fetch one live collection with its members.
///
/// # Errors
///
/// Returns an error when the query fails.
pub fn get(conn: &Connection, id: &str) -> Result<Option<Collection>> {
    let collection = conn
        .query_row(
            "SELECT id, name, sort_order, created_at, updated_at FROM collections
             WHERE id = ?1 AND deleted_at IS NULL",
            [id],
            |row| {
                Ok(Collection {
                    id: row.get(0)?,
                    name: row.get(1)?,
                    sort_order: row.get(2)?,
                    created_at: row.get(3)?,
                    updated_at: row.get(4)?,
                    book_ids: Vec::new(),
                })
            },
        )
        .optional()?;
    match collection {
        Some(mut collection) => {
            collection.book_ids = book_ids(conn, id)?;
            Ok(Some(collection))
        }
        None => Ok(None),
    }
}

fn book_ids(conn: &Connection, collection_id: &str) -> Result<Vec<String>> {
    let mut stmt = conn.prepare(
        "SELECT ci.book_id FROM collection_items ci
         JOIN books b ON b.id = ci.book_id AND b.deleted_at IS NULL
         WHERE ci.collection_id = ?1
         ORDER BY ci.position, b.sort_title",
    )?;
    let ids = stmt.query_map([collection_id], |row| row.get(0))?;
    Ok(ids.collect::<rusqlite::Result<Vec<_>>>()?)
}

/// Create a collection, or update the name of an existing id.
///
/// # Errors
///
/// Returns a `400` error for an empty name, or an internal error when the
/// insert fails.
pub fn create(conn: &Connection, new: &NewCollection) -> Result<Collection> {
    let name = clean_name(&new.name)?;
    let id = new
        .id
        .as_deref()
        .map(str::trim)
        .filter(|id| !id.is_empty())
        .map_or_else(|| uuid::Uuid::now_v7().to_string(), ToOwned::to_owned);
    let now = crate::state::now_ms();
    let sort_order: i64 = conn.query_row(
        "SELECT COALESCE(MAX(sort_order) + 1, 0) FROM collections",
        [],
        |row| row.get(0),
    )?;

    conn.execute(
        "INSERT INTO collections (id, name, sort_order, created_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?4)
         ON CONFLICT(id) DO UPDATE SET name = excluded.name, updated_at = excluded.updated_at,
                                       deleted_at = NULL",
        params![id, name, sort_order, now],
    )?;
    get(conn, &id)?.ok_or_else(|| AppError::Config("collection vanished after insert".to_owned()))
}

/// Rename a live collection.
///
/// Returns `None` when the collection does not exist.
///
/// # Errors
///
/// Returns a `400` error for an empty name, or an internal error when the
/// update fails.
pub fn rename(conn: &Connection, id: &str, name: &str) -> Result<Option<Collection>> {
    let name = clean_name(name)?;
    let changed = conn.execute(
        "UPDATE collections SET name = ?2, updated_at = ?3
         WHERE id = ?1 AND deleted_at IS NULL",
        params![id, name, crate::state::now_ms()],
    )?;
    if changed == 0 {
        return Ok(None);
    }
    get(conn, id)
}

/// Soft-delete a collection.
///
/// # Errors
///
/// Returns an error when the update fails.
pub fn soft_delete(conn: &Connection, id: &str) -> Result<bool> {
    let now = crate::state::now_ms();
    let changed = conn.execute(
        "UPDATE collections SET deleted_at = ?2, updated_at = ?2
         WHERE id = ?1 AND deleted_at IS NULL",
        params![id, now],
    )?;
    if changed > 0 {
        conn.execute(
            "DELETE FROM collection_items WHERE collection_id = ?1",
            [id],
        )?;
    }
    Ok(changed > 0)
}

/// Add a live book to a live collection.
///
/// # Errors
///
/// Returns a `404` error when either record does not exist, or an internal
/// error when the insert fails.
pub fn add_book(conn: &Connection, collection_id: &str, book_id: &str) -> Result<()> {
    if get(conn, collection_id)?.is_none() {
        return Err(AppError::not_found("collection not found"));
    }
    let book_live: bool = conn
        .query_row(
            "SELECT 1 FROM books WHERE id = ?1 AND deleted_at IS NULL",
            [book_id],
            |_| Ok(true),
        )
        .optional()?
        .unwrap_or(false);
    if !book_live {
        return Err(AppError::not_found("book not found"));
    }

    let position: i64 = conn.query_row(
        "SELECT COALESCE(MAX(position) + 1, 0) FROM collection_items WHERE collection_id = ?1",
        [collection_id],
        |row| row.get(0),
    )?;
    conn.execute(
        "INSERT OR IGNORE INTO collection_items (collection_id, book_id, position)
         VALUES (?1, ?2, ?3)",
        params![collection_id, book_id, position],
    )?;
    Ok(())
}

/// Remove a book from a collection.
///
/// # Errors
///
/// Returns an error when the delete fails.
pub fn remove_book(conn: &Connection, collection_id: &str, book_id: &str) -> Result<bool> {
    let changed = conn.execute(
        "DELETE FROM collection_items WHERE collection_id = ?1 AND book_id = ?2",
        params![collection_id, book_id],
    )?;
    Ok(changed > 0)
}

fn clean_name(name: &str) -> Result<String> {
    let name = name.trim();
    if name.is_empty() {
        return Err(AppError::bad_request(
            "invalid_name",
            "a collection needs a name",
        ));
    }
    Ok(name.to_owned())
}
