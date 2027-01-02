//! Which engine reads and writes a snapshot directory.
//!
//! A snapshot names the engine that wrote it by the file it holds: a
//! directory with `graph.lbug` is opened with `Ladybug`, one with
//! `graph.json` with the memory engine. A directory that holds neither is a
//! build that has not written yet and takes the engine this binary was built
//! with, so a server without a feature still reads what the memory engines
//! wrote and sees an empty knowledge layer for what it cannot open.

use std::path::Path;
use std::sync::Arc;

use super::graph::Graph;
use super::memory::{MemoryGraph, MemoryVectors};
use super::vectors::Vectors;
use crate::error::Result;

/// The file the memory engine stores a snapshot's graph in.
const GRAPH_JSON: &str = "graph.json";
/// The file the memory engine stores a snapshot's vectors in.
const VECTORS_JSON: &str = "vectors.json";
/// The database file the `Ladybug` engine stores a snapshot's graph in.
const GRAPH_LBUG: &str = "graph.lbug";
/// The manifest that marks a snapshot as sealed.
#[cfg(feature = "backend-lbug")]
const MANIFEST_JSON: &str = "manifest.json";

/// Open the graph of the snapshot in `dir`.
///
/// # Errors
///
/// Returns an error when the snapshot cannot be opened.
pub(crate) fn open_graph(book: &str, dir: &Path) -> Result<Arc<dyn Graph>> {
    let native = dir.join(GRAPH_LBUG);
    #[cfg(feature = "backend-lbug")]
    if native.exists() || unwritten(dir, GRAPH_JSON) {
        return Ok(Arc::new(super::lbug::LbugGraph::open(
            book.to_owned(),
            &native,
        )?));
    }
    #[cfg(not(feature = "backend-lbug"))]
    if native.exists() {
        tracing::warn!(
            book,
            "the graph snapshot was built with backend-lbug and reads as empty; \
             rebuild it with `libris process`"
        );
    }
    Ok(Arc::new(MemoryGraph::open(
        book.to_owned(),
        dir.join(GRAPH_JSON),
    )?))
}

/// Open the vectors of the snapshot in `dir`.
///
/// # Errors
///
/// Returns an error when the snapshot cannot be opened.
pub(crate) fn open_vectors(book: &str, dir: &Path) -> Result<Arc<dyn Vectors>> {
    Ok(Arc::new(MemoryVectors::open(
        book.to_owned(),
        dir.join(VECTORS_JSON),
    )?))
}

/// Let go of the native handles on a directory that is about to be deleted.
pub(crate) fn close(dir: &Path) {
    #[cfg(feature = "backend-lbug")]
    super::lbug::LbugGraph::release(&dir.join(GRAPH_LBUG));
    #[cfg(not(feature = "backend-lbug"))]
    let _ = dir;
}

/// Whether a snapshot directory is a build that has not written its engine
/// file yet. A sealed directory without one is damaged, not new, and is never
/// written to again.
#[cfg(feature = "backend-lbug")]
fn unwritten(dir: &Path, memory_file: &str) -> bool {
    dir.is_dir() && !dir.join(memory_file).exists() && !dir.join(MANIFEST_JSON).exists()
}
