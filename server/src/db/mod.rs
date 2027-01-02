//! SQLite access: a small connection pool and schema migrations.

pub mod change_log;
pub mod migrate;
pub mod write;

use std::path::Path;

use r2d2::Pool;
use r2d2_sqlite::SqliteConnectionManager;
use rusqlite::Connection;

use crate::error::Result;

/// Shared database handle.
#[derive(Clone)]
pub struct Db {
    pool: Pool<SqliteConnectionManager>,
}

impl Db {
    /// Open (or create) the database and bring its schema up to date.
    ///
    /// # Errors
    ///
    /// Returns an error when the data directory cannot be created, the
    /// database cannot be opened, or a migration fails.
    pub fn open(path: &Path) -> Result<Self> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }

        let manager = SqliteConnectionManager::file(path).with_init(|conn| configure(conn));
        let pool = Pool::builder().max_size(4).build(manager)?;
        let mut conn = pool.get()?;
        migrate::run(&mut conn)?;

        Ok(Self { pool })
    }

    /// Get a pooled connection.
    ///
    /// # Errors
    ///
    /// Returns an error when no connection is available.
    pub fn conn(&self) -> Result<r2d2::PooledConnection<SqliteConnectionManager>> {
        Ok(self.pool.get()?)
    }

    /// Open an in-memory database, for tests.
    ///
    /// # Errors
    ///
    /// Returns an error when the schema cannot be created.
    #[cfg(test)]
    pub fn open_in_memory() -> Result<Self> {
        let manager = SqliteConnectionManager::memory();
        let pool = Pool::builder().max_size(1).build(manager)?;
        let mut conn = pool.get()?;
        configure(&conn)?;
        migrate::run(&mut conn)?;
        Ok(Self { pool })
    }
}

fn configure(conn: &Connection) -> rusqlite::Result<()> {
    conn.execute_batch(
        "PRAGMA journal_mode = WAL;
         PRAGMA synchronous = NORMAL;
         PRAGMA foreign_keys = ON;
         PRAGMA busy_timeout = 5000;",
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn migrates_an_empty_database() {
        let db = Db::open_in_memory().expect("database opens");
        let conn = db.conn().expect("connection");
        let version: i64 = conn
            .query_row("PRAGMA user_version", [], |row| row.get(0))
            .expect("version");
        assert_eq!(version, migrate::LATEST);
    }
}
