//! Snapshot directories, their manifest, and the pointer that makes one active.
//!
//! A build writes a new version under `data/kb/<book>/<version>/` and only
//! then moves `books.kb_version` to it, in one SQLite transaction. Readers
//! keep using the previous version until that commit, and a build that fails
//! or is abandoned leaves the active pointer alone.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use super::graph::Graph;
use super::memory::{MemoryGraph, MemoryVectors};
use super::model::{BookId, GraphBatch, KbVersion, VectorRow};
use super::vectors::Vectors;
use crate::db::Db;
use crate::error::{AppError, Result};
use crate::state::now_ms;

/// What a finished build contains. Counts are checked against the engines
/// before a snapshot may be sealed; the hashes identify the content the
/// builder produced, whatever engine stored it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Manifest {
    /// Book the snapshot belongs to.
    pub book_id: BookId,
    /// Version the snapshot is stored under.
    pub version: KbVersion,
    /// Text version the passages were built from.
    pub text_version: i64,
    /// Embedding model the vectors were produced with.
    pub embed_model: String,
    /// Number of entities.
    pub entities: usize,
    /// Number of relations.
    pub edges: usize,
    /// Number of passage vectors.
    pub passage_vectors: usize,
    /// Number of entity vectors.
    pub entity_vectors: usize,
    /// SHA-256 over the graph content.
    pub graph_sha256: String,
    /// SHA-256 over the vector content.
    pub vectors_sha256: String,
    /// When the build finished, in Unix milliseconds.
    pub created_at: i64,
}

impl Manifest {
    /// Describe a finished build.
    #[must_use]
    pub fn describe(
        book_id: &str,
        version: KbVersion,
        text_version: i64,
        batch: &GraphBatch,
        embed_model: &str,
        rows: &[VectorRow],
    ) -> Self {
        let passage_vectors = rows
            .iter()
            .filter(|row| row.kind == super::model::VectorKind::Passage)
            .count();
        Self {
            book_id: book_id.to_owned(),
            version,
            text_version,
            embed_model: embed_model.to_owned(),
            entities: batch.entities.len(),
            edges: batch.edges.len(),
            passage_vectors,
            entity_vectors: rows.len() - passage_vectors,
            graph_sha256: digest(batch),
            vectors_sha256: digest(&rows),
            created_at: now_ms(),
        }
    }

    fn check(&self, graph: &dyn Graph, vectors: &dyn Vectors) -> Result<()> {
        let (entities, edges) = graph.counts()?;
        let (passages, entity_vectors) = vectors.counts()?;
        if (entities, edges) != (self.entities, self.edges) {
            return Err(AppError::conflict(
                "snapshot_mismatch",
                format!(
                    "graph holds {entities} entities and {edges} edges, manifest says {} and {}",
                    self.entities, self.edges
                ),
            ));
        }
        if (passages, entity_vectors) != (self.passage_vectors, self.entity_vectors) {
            return Err(AppError::conflict(
                "snapshot_mismatch",
                "vector counts do not match the manifest",
            ));
        }
        if vectors.model()? != self.embed_model {
            return Err(AppError::conflict(
                "snapshot_mismatch",
                "the vectors were built with another model",
            ));
        }
        Ok(())
    }
}

/// The snapshot directory of one book and the pointer to its active version.
#[derive(Clone)]
pub struct SnapshotStore {
    root: PathBuf,
    db: Db,
}

impl SnapshotStore {
    /// Open the store for a data directory.
    #[must_use]
    pub fn new(data_dir: &Path, db: Db) -> Self {
        Self {
            root: data_dir.join("kb"),
            db,
        }
    }

    /// Directory of one version.
    ///
    /// # Errors
    ///
    /// Returns an error when the book id could escape the snapshot root.
    pub fn dir(&self, book: &str, version: KbVersion) -> Result<PathBuf> {
        if !safe_id(book) {
            return Err(AppError::bad_request(
                "invalid_book_id",
                "a book id cannot be used as a directory name",
            ));
        }
        Ok(self.root.join(book).join(version.0.to_string()))
    }

    /// Start a new version and return it. The directory is created empty.
    ///
    /// # Errors
    ///
    /// Returns an error when the book does not exist or the directory cannot
    /// be created.
    pub fn begin(&self, book: &str) -> Result<KbVersion> {
        let conn = self.db.conn()?;
        ensure_book(&conn, book)?;
        let next: i64 = conn.query_row(
            "SELECT COALESCE(MAX(version), 0) + 1 FROM kb_versions WHERE book_id = ?1",
            [book],
            |row| row.get(0),
        )?;
        let version = KbVersion(next);
        std::fs::create_dir_all(self.dir(book, version)?)?;
        conn.execute(
            "INSERT INTO kb_versions (book_id, version, manifest, created_at, state)
             VALUES (?1, ?2, '{}', ?3, 'building')",
            params![book, version.0, now_ms()],
        )?;
        Ok(version)
    }

    /// Open the graph of one version.
    ///
    /// # Errors
    ///
    /// Returns an error when the snapshot cannot be opened.
    pub fn open_graph(&self, book: &str, version: KbVersion) -> Result<Arc<dyn Graph>> {
        let path = self.dir(book, version)?.join("graph.json");
        Ok(Arc::new(MemoryGraph::open(book.to_owned(), path)?))
    }

    /// Open the vectors of one version.
    ///
    /// # Errors
    ///
    /// Returns an error when the snapshot cannot be opened.
    pub fn open_vectors(&self, book: &str, version: KbVersion) -> Result<Arc<dyn Vectors>> {
        let path = self.dir(book, version)?.join("vectors.json");
        Ok(Arc::new(MemoryVectors::open(book.to_owned(), path)?))
    }

    /// Check a finished build against its engines and write its manifest.
    ///
    /// # Errors
    ///
    /// Returns an error when the counts or the model do not match, or when the
    /// manifest cannot be written.
    pub fn seal(&self, manifest: &Manifest) -> Result<()> {
        let graph = self.open_graph(&manifest.book_id, manifest.version)?;
        let vectors = self.open_vectors(&manifest.book_id, manifest.version)?;
        manifest.check(graph.as_ref(), vectors.as_ref())?;
        let path = self
            .dir(&manifest.book_id, manifest.version)?
            .join("manifest.json");
        let text = serde_json::to_vec_pretty(manifest)
            .map_err(|error| AppError::internal("manifest_write", error.to_string()))?;
        let temporary = path.with_extension("json.tmp");
        std::fs::write(&temporary, text)?;
        std::fs::rename(&temporary, &path)?;
        let conn = self.db.conn()?;
        conn.execute(
            "UPDATE kb_versions SET manifest = ?3 WHERE book_id = ?1 AND version = ?2",
            params![
                manifest.book_id,
                manifest.version.0,
                serde_json::to_string(manifest).unwrap_or_else(|_| "{}".to_owned())
            ],
        )?;
        Ok(())
    }

    /// Make a sealed version the one readers see.
    ///
    /// # Errors
    ///
    /// Returns an error when the version is unknown or has no readable
    /// manifest.
    pub fn activate(&self, book: &str, version: KbVersion) -> Result<()> {
        if self.manifest(book, version)?.is_none() {
            return Err(AppError::conflict(
                "snapshot_unsealed",
                format!("version {} has no readable manifest", version.0),
            ));
        }
        let mut conn = self.db.conn()?;
        let tx = conn.transaction()?;
        // Demote first, then promote, or the new version would supersede itself.
        tx.execute(
            "UPDATE kb_versions SET state = 'superseded' WHERE book_id = ?1 AND state = 'active'",
            [book],
        )?;
        let changed = tx.execute(
            "UPDATE kb_versions SET state = 'active'
             WHERE book_id = ?1 AND version = ?2 AND state != 'pruned'",
            params![book, version.0],
        )?;
        if changed != 1 {
            return Err(AppError::not_found(format!(
                "version {} was never started for this book",
                version.0
            )));
        }
        tx.execute(
            "UPDATE books SET kb_version = ?2 WHERE id = ?1 AND deleted_at IS NULL",
            params![book, version.0],
        )?;
        tx.commit()?;
        Ok(())
    }

    /// Go back to the newest superseded version that is still intact.
    ///
    /// # Errors
    ///
    /// Returns an error when a version cannot be activated.
    pub fn rollback(&self, book: &str) -> Result<Option<KbVersion>> {
        let conn = self.db.conn()?;
        let mut stmt = conn.prepare(
            "SELECT version FROM kb_versions
             WHERE book_id = ?1 AND state = 'superseded' ORDER BY version DESC",
        )?;
        let versions = stmt
            .query_map([book], |row| row.get::<_, i64>(0))?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        for version in versions {
            let version = KbVersion(version);
            if self.manifest(book, version)?.is_some() {
                self.activate(book, version)?;
                return Ok(Some(version));
            }
        }
        Ok(None)
    }

    /// The active version, or [`KbVersion::NONE`] when there is none or its
    /// snapshot is missing or damaged. A damaged snapshot is a reason to fall
    /// back to text search, never to fail a request.
    ///
    /// # Errors
    ///
    /// Returns an error when the book cannot be read.
    pub fn active(&self, book: &str) -> Result<KbVersion> {
        let conn = self.db.conn()?;
        let Some(version) = conn
            .query_row(
                "SELECT kb_version FROM books WHERE id = ?1 AND deleted_at IS NULL",
                [book],
                |row| row.get::<_, i64>(0),
            )
            .optional()?
        else {
            return Ok(KbVersion::NONE);
        };
        let version = KbVersion(version);
        if !version.exists() {
            return Ok(KbVersion::NONE);
        }
        if self.manifest(book, version)?.is_none() {
            tracing::warn!(
                book,
                version = version.0,
                "active snapshot is missing or damaged"
            );
            return Ok(KbVersion::NONE);
        }
        Ok(version)
    }

    /// The manifest of one version, when it is readable.
    ///
    /// # Errors
    ///
    /// Returns an error when the directory cannot be inspected.
    pub fn manifest(&self, book: &str, version: KbVersion) -> Result<Option<Manifest>> {
        let path = self.dir(book, version)?.join("manifest.json");
        let text = match std::fs::read_to_string(path) {
            Ok(text) => text,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(error) => return Err(error.into()),
        };
        Ok(serde_json::from_str(&text).ok())
    }

    /// Delete superseded versions older than `keep_days`. The active version
    /// and versions still being built are never touched.
    ///
    /// # Errors
    ///
    /// Returns an error when the version list cannot be read.
    pub fn prune(&self, book: &str, keep_days: i64) -> Result<usize> {
        let cutoff = now_ms() - keep_days * 24 * 60 * 60 * 1000;
        let conn = self.db.conn()?;
        let mut stmt = conn.prepare(
            "SELECT version FROM kb_versions
             WHERE book_id = ?1 AND state = 'superseded' AND created_at < ?2",
        )?;
        let versions = stmt
            .query_map(params![book, cutoff], |row| row.get::<_, i64>(0))?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        for version in &versions {
            let dir = self.dir(book, KbVersion(*version))?;
            if let Err(error) = std::fs::remove_dir_all(&dir)
                && error.kind() != std::io::ErrorKind::NotFound
            {
                tracing::warn!(book, version, %error, "could not remove an old snapshot");
                continue;
            }
            conn.execute(
                "UPDATE kb_versions SET state = 'pruned' WHERE book_id = ?1 AND version = ?2",
                params![book, version],
            )?;
        }
        Ok(versions.len())
    }
}

fn ensure_book(conn: &Connection, book: &str) -> Result<()> {
    let found = conn
        .query_row(
            "SELECT 1 FROM books WHERE id = ?1 AND deleted_at IS NULL",
            [book],
            |_| Ok(()),
        )
        .optional()?;
    if found.is_none() {
        return Err(AppError::not_found("book not found"));
    }
    Ok(())
}

/// A book id is used as a directory name, so it may only be a plain token.
fn safe_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 128
        && id
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || ch == '-' || ch == '_')
}

fn digest<T: Serialize>(value: &T) -> String {
    let bytes = serde_json::to_vec(value).unwrap_or_default();
    let mut out = String::with_capacity(64);
    for byte in Sha256::digest(&bytes) {
        use std::fmt::Write as _;
        let _ = write!(out, "{byte:02x}");
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_plain_tokens_are_directory_names() {
        assert!(safe_id("0199a1b2-c3d4-7e5f-8a9b-0c1d2e3f4a5b"));
        assert!(!safe_id("../escape"));
        assert!(!safe_id("with/slash"));
        assert!(!safe_id(""));
    }
}
