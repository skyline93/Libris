//! The append-only record of user-visible writes.
//!
//! Every write that changes library data appends a row here in the same
//! transaction. Nothing reads it yet; it exists so a future client can catch
//! up without the server growing a second write path. Derived data such as
//! search indexes and passages is rebuilt from the book file and stays out.

use rusqlite::{Connection, params};
use serde::Serialize;

use crate::error::Result;

/// What happened to an entity.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Op {
    /// The entity was created.
    Create,
    /// The entity was changed.
    Update,
    /// The entity was deleted.
    Delete,
}

impl Op {
    /// Name stored in the table.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Create => "create",
            Self::Update => "update",
            Self::Delete => "delete",
        }
    }
}

/// One change to append.
#[derive(Debug, Clone)]
pub struct Change {
    /// Entity kind, such as `book` or `annotation`.
    pub entity: &'static str,
    /// Entity id, or a compound key for join rows.
    pub id: String,
    /// What happened.
    pub op: Op,
    /// Server milliseconds when the change was accepted.
    pub updated_at: i64,
}

impl Change {
    /// Build a change.
    #[must_use]
    pub fn new(entity: &'static str, id: impl Into<String>, op: Op, updated_at: i64) -> Self {
        Self {
            entity,
            id: id.into(),
            op,
            updated_at,
        }
    }
}

/// A row as stored.
#[derive(Debug, Serialize)]
pub struct Entry {
    /// Monotonic sequence number.
    pub seq: i64,
    /// Entity kind.
    pub entity: String,
    /// Entity id.
    pub id: String,
    /// Operation name.
    pub op: String,
    /// Server milliseconds.
    pub updated_at: i64,
}

/// Append one change. The caller owns the transaction.
pub fn record(conn: &Connection, change: &Change) -> Result<()> {
    conn.execute(
        "INSERT INTO change_log (entity, id, op, updated_at) VALUES (?1, ?2, ?3, ?4)",
        params![
            change.entity,
            change.id,
            change.op.as_str(),
            change.updated_at
        ],
    )?;
    Ok(())
}

/// Entries after `after`, oldest first, limited.
pub fn since(conn: &Connection, after: i64, limit: usize) -> Result<Vec<Entry>> {
    let mut stmt = conn.prepare(
        "SELECT seq, entity, id, op, updated_at FROM change_log
         WHERE seq > ?1 ORDER BY seq LIMIT ?2",
    )?;
    let rows = stmt.query_map(
        params![after, i64::try_from(limit).unwrap_or(i64::MAX)],
        |row| {
            Ok(Entry {
                seq: row.get(0)?,
                entity: row.get(1)?,
                id: row.get(2)?,
                op: row.get(3)?,
                updated_at: row.get(4)?,
            })
        },
    )?;
    Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::Db;

    #[test]
    fn appends_and_reads_in_order() {
        let db = Db::open_in_memory().expect("database");
        let conn = db.conn().expect("connection");
        record(&conn, &Change::new("book", "b1", Op::Create, 1)).expect("record");
        record(&conn, &Change::new("book", "b1", Op::Update, 2)).expect("record");
        record(&conn, &Change::new("book", "b1", Op::Delete, 3)).expect("record");
        let entries = since(&conn, 1, 10).expect("since");
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[0].op, "update");
        assert_eq!(entries[1].op, "delete");
        assert_eq!(entries[1].updated_at, 3);
    }
}
