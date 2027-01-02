//! One database handle per snapshot file.
//!
//! Ladybug refuses a second read-write open of the same path inside one
//! process, and a snapshot is opened again whenever it is read or sealed, so
//! handles are shared here. An entry lives until the snapshot is pruned.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};

use lbug::{Connection, Database, SystemConfig};

use super::cypher;
use crate::error::Result;

static OPEN: Mutex<Vec<(PathBuf, Arc<Database>)>> = Mutex::new(Vec::new());

/// The tables a snapshot is stored in.
///
/// A mention is a node of its own because an entity is named in many
/// passages. It carries no key of its own: the engine numbers the rows.
const SCHEMA: [&str; 3] = [
    "CREATE NODE TABLE IF NOT EXISTS Entity(id STRING, book_id STRING, name STRING, kind STRING, \
     aliases STRING[], ord INT64, series_id STRING, canonical_id STRING, PRIMARY KEY(id))",
    "CREATE NODE TABLE IF NOT EXISTS Mention(id SERIAL, entity_id STRING, passage_id STRING, \
     section_index INT64, quote STRING, ord INT64, PRIMARY KEY(id))",
    "CREATE REL TABLE IF NOT EXISTS REL(FROM Entity TO Entity, predicate STRING, raw STRING, \
     passage_id STRING, section_index INT64, quote STRING, confidence DOUBLE)",
];

/// Largest buffer pool one snapshot may use. A snapshot is small; the default
/// would size the pool from the machine's memory and be paid per open file.
const BUFFER_POOL_BYTES: u64 = 64 * 1024 * 1024;

/// Open the database stored at `path`, creating it with its schema.
///
/// # Errors
///
/// Returns an error when the database cannot be opened or its schema cannot
/// be created.
pub(super) fn open(path: &Path) -> Result<Arc<Database>> {
    let key = key(path);
    let mut open = OPEN.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some((_, db)) = open.iter().find(|(known, _)| *known == key) {
        return Ok(db.clone());
    }
    let db = Arc::new(
        Database::new(path, config()).map_err(|error| cypher::fail("graph_open", &error))?,
    );
    let conn = Connection::new(&db).map_err(|error| cypher::fail("graph_connect", &error))?;
    for statement in SCHEMA {
        cypher::run(&conn, statement, Vec::new())?;
    }
    drop(conn);
    open.push((key, db.clone()));
    Ok(db)
}

/// Forget the handle of a snapshot that is about to be deleted.
///
/// A handle that is still in use keeps working until it is dropped.
pub(super) fn release(path: &Path) {
    let key = key(path);
    OPEN.lock()
        .unwrap_or_else(PoisonError::into_inner)
        .retain(|(known, _)| *known != key);
}

/// The name two handles of the same file agree on, whatever path they were
/// given: the real directory plus the file name.
fn key(path: &Path) -> PathBuf {
    let name = path.file_name().unwrap_or_default();
    path.parent()
        .and_then(|parent| std::fs::canonicalize(parent).ok())
        .map_or_else(|| path.to_path_buf(), |parent| parent.join(name))
}

fn config() -> SystemConfig {
    SystemConfig::default()
        // A snapshot is read by one request at a time on small data; a thread
        // per core would only be idle threads per open file.
        .max_num_threads(1)
        .buffer_pool_size(BUFFER_POOL_BYTES)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_path_and_its_resolved_form_share_a_key() {
        let dir = tempfile::TempDir::new().expect("tempdir");
        let file = dir.path().join("graph.lbug");
        std::fs::write(&file, b"").expect("write");
        let resolved = std::fs::canonicalize(dir.path()).expect("canonical");
        assert_eq!(key(&file), key(&resolved.join("graph.lbug")));
        assert_ne!(key(&file), key(&resolved.join("other.lbug")));
    }
}
