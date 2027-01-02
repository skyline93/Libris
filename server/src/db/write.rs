//! The single entry point for writes that change library data.

use rusqlite::Connection;

use crate::error::Result;

use super::change_log::{self, Change};

/// Run a write and append its change-log rows in one transaction.
///
/// The closure receives a transaction; every read and write it performs either
/// commits together with the log or rolls back. Return one [`Change`] per
/// entity the action created, changed or deleted, and none when nothing was
/// written (a stale write, or a replay that matched the stored row).
///
/// # Errors
///
/// Returns an error when the action fails or the transaction cannot commit.
pub fn write<T>(
    conn: &Connection,
    action: impl FnOnce(&Connection) -> Result<(T, Vec<Change>)>,
) -> Result<T> {
    let tx = conn.unchecked_transaction()?;
    let (value, changes) = action(&tx)?;
    for change in &changes {
        change_log::record(&tx, change)?;
    }
    tx.commit()?;
    Ok(value)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::Db;
    use crate::db::change_log::{self, Op};

    #[test]
    fn writes_and_logs_together() {
        let db = Db::open_in_memory().expect("database");
        let conn = db.conn().expect("connection");
        write(&conn, |tx| {
            tx.execute(
                "INSERT INTO settings (id, value, updated_at) VALUES (1, '{}', 1)",
                [],
            )
            .expect("insert");
            Ok(((), vec![Change::new("settings", "1", Op::Update, 1)]))
        })
        .expect("write");
        let entries = change_log::since(&conn, 0, 10).expect("log");
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].entity, "settings");
    }

    #[test]
    fn a_failed_action_rolls_back_its_log() {
        let db = Db::open_in_memory().expect("database");
        let conn = db.conn().expect("connection");
        let result = write(&conn, |tx| -> crate::error::Result<((), Vec<Change>)> {
            tx.execute(
                "INSERT INTO settings (id, value, updated_at) VALUES (1, '{}', 1)",
                [],
            )
            .expect("insert");
            Err(crate::error::AppError::Config("boom".to_owned()))
        });
        assert!(result.is_err());
        let count: i64 = conn
            .query_row("SELECT COUNT(*) FROM change_log", [], |row| row.get(0))
            .expect("count");
        assert_eq!(count, 0);
        let rows: i64 = conn
            .query_row("SELECT COUNT(*) FROM settings", [], |row| row.get(0))
            .expect("count");
        assert_eq!(rows, 0);
    }
}
