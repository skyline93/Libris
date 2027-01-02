//! The vector engine: nearest neighbours of passages and entities.

use super::model::{VectorHit, VectorKind, VectorRow};
use super::scope::Scope;
use crate::error::Result;

/// One immutable vector snapshot of one book.
///
/// A handle is bound to a book and a version. Every search takes a [`Scope`];
/// rows past the reader's position are filtered by the engine, not by the
/// caller.
pub trait Vectors: Send + Sync {
    /// Replace the snapshot's rows and record the model that produced them.
    ///
    /// # Errors
    ///
    /// Returns an error when the rows cannot be stored.
    fn write(&self, model: &str, rows: &[VectorRow]) -> Result<()>;

    /// The `k` nearest rows of one kind within the scope.
    ///
    /// Rows whose width differs from the query are ignored, so a snapshot
    /// built with another model can never be searched by accident.
    ///
    /// # Errors
    ///
    /// Returns an error when the snapshot cannot be read.
    fn search(
        &self,
        query: &[f32],
        kind: VectorKind,
        scope: &Scope,
        k: usize,
    ) -> Result<Vec<VectorHit>>;

    /// Embedding model the rows were built with.
    ///
    /// # Errors
    ///
    /// Returns an error when the snapshot cannot be read.
    fn model(&self) -> Result<String>;

    /// Number of passage rows and entity rows stored.
    ///
    /// # Errors
    ///
    /// Returns an error when the snapshot cannot be read.
    fn counts(&self) -> Result<(usize, usize)>;
}
