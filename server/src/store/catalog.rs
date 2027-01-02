//! The catalog: books and their text.
//!
//! SQLite is the only implementation and is not going to be replaced. The
//! trait exists so the knowledge layer can be written against the catalog
//! rather than against a connection.

use super::model::KbVersion;
use super::scope::Scope;
use crate::assistant::retrieval::Hit;
use crate::books::passages::Passage;
use crate::error::Result;

/// Books, passages and the active knowledge-base version.
pub trait Catalog: Send + Sync {
    /// Passages of one section, in reading order.
    ///
    /// # Errors
    ///
    /// Returns an error when the section cannot be read.
    fn passages(&self, book: &str, section: i64) -> Result<Vec<Passage>>;

    /// Passages matching a question, within the scope.
    ///
    /// # Errors
    ///
    /// Returns an error when the index cannot be read.
    fn search_fts(&self, question: &str, scope: &Scope, limit: usize) -> Result<Vec<Hit>>;

    /// The active knowledge-base version, or [`KbVersion::NONE`].
    ///
    /// # Errors
    ///
    /// Returns an error when the book cannot be read.
    fn active_kb(&self, book: &str) -> Result<KbVersion>;
}
