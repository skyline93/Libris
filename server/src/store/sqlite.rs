//! The catalog on SQLite.

use rusqlite::OptionalExtension;

use super::catalog::Catalog;
use super::model::KbVersion;
use super::scope::Scope;
use crate::assistant::retrieval::{self, Hit};
use crate::books::passages::{self, Passage};
use crate::db::Db;
use crate::error::Result;

/// The catalog backed by the server database.
#[derive(Clone)]
pub struct SqliteCatalog {
    db: Db,
}

impl SqliteCatalog {
    /// Wrap a database handle.
    #[must_use]
    pub fn new(db: Db) -> Self {
        Self { db }
    }
}

impl Catalog for SqliteCatalog {
    fn passages(&self, book: &str, section: i64) -> Result<Vec<Passage>> {
        let conn = self.db.conn()?;
        passages::for_section(&conn, book, section)
    }

    fn search_fts(&self, question: &str, scope: &Scope, limit: usize) -> Result<Vec<Hit>> {
        let conn = self.db.conn()?;
        retrieval::search_fts(&conn, question, scope, limit)
    }

    fn active_kb(&self, book: &str) -> Result<KbVersion> {
        let conn = self.db.conn()?;
        Ok(conn
            .query_row(
                "SELECT kb_version FROM books WHERE id = ?1 AND deleted_at IS NULL",
                [book],
                |row| row.get::<_, i64>(0),
            )
            .optional()?
            .map_or(KbVersion::NONE, KbVersion))
    }
}
