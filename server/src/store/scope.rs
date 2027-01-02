//! What a request is allowed to see.
//!
//! Every query against the catalog, the graph and the vectors takes a
//! `Scope`. A single-book scope with a section cap is what the assistant
//! builds today; the shape already carries several books and per-book caps so
//! the signature does not change when cross-book reading arrives.
//!
//! Spoiler protection is a property of this type: a request for a reader at
//! section 7 can never name section 8 in a query.

use std::collections::HashMap;

use rusqlite::{Connection, OptionalExtension, params};

use crate::error::Result;

/// A deduplicated set of book ids in a stable order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BookSet(Vec<String>);

impl BookSet {
    /// Build a set, keeping the first occurrence of each id.
    #[must_use]
    pub fn new(books: impl IntoIterator<Item = String>) -> Self {
        let mut seen = Vec::new();
        for book in books {
            if !book.trim().is_empty() && !seen.contains(&book) {
                seen.push(book);
            }
        }
        Self(seen)
    }

    /// Whether the set contains a book.
    #[must_use]
    pub fn contains(&self, book: &str) -> bool {
        self.0.iter().any(|candidate| candidate == book)
    }

    /// Books in scope.
    pub fn iter(&self) -> impl Iterator<Item = &String> {
        self.0.iter()
    }

    /// Number of books.
    #[must_use]
    pub fn len(&self) -> usize {
        self.0.len()
    }

    /// Whether no book is in scope.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

/// The books and section caps a query may read.
#[derive(Debug, Clone)]
pub struct Scope {
    /// Visible books.
    books: BookSet,
    /// Highest visible section per book; absent means the whole book.
    caps: HashMap<String, i64>,
}

impl Scope {
    /// One book, visible through `through_section` inclusive.
    #[must_use]
    pub fn single(book: impl Into<String>, through_section: Option<i64>) -> Self {
        let book = book.into();
        let mut caps = HashMap::new();
        if let Some(section) = through_section {
            caps.insert(book.clone(), section);
        }
        Self {
            books: BookSet::new([book]),
            caps,
        }
    }

    /// Several books, each with its own cap.
    #[must_use]
    pub fn across(books: BookSet, caps: HashMap<String, i64>) -> Self {
        Self { books, caps }
    }

    /// Books in scope.
    #[must_use]
    pub fn books(&self) -> &BookSet {
        &self.books
    }

    /// Highest visible section of a book, if capped.
    #[must_use]
    pub fn cap(&self, book: &str) -> Option<i64> {
        self.caps.get(book).copied()
    }

    /// The scope a reader currently has: their stored progress, or the first
    /// section when they have not read anything yet.
    ///
    /// # Errors
    ///
    /// Returns an error when progress or passages cannot be read.
    pub fn for_reader(conn: &Connection, book_id: &str) -> Result<Self> {
        let href = crate::books::progress::get(conn, book_id)?.and_then(|row| row.section_href);
        let cap = match href {
            Some(href) => conn
                .query_row(
                    "SELECT MIN(section_index) FROM passages
                     WHERE book_id = ?1 AND section_href = ?2",
                    params![book_id, href],
                    |row| row.get::<_, Option<i64>>(0),
                )
                .optional()?
                .flatten()
                .unwrap_or(0),
            None => 0,
        };
        Ok(Self::single(book_id, Some(cap)))
    }

    /// Whether a section of a book is visible.
    #[must_use]
    pub fn sees(&self, book: &str, section: i64) -> bool {
        self.books.contains(book) && self.cap(book).is_none_or(|cap| section <= cap)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_single_scope_sees_through_its_cap() {
        let scope = Scope::single("book", Some(3));
        assert!(scope.sees("book", 0));
        assert!(scope.sees("book", 3));
        assert!(!scope.sees("book", 4));
        assert!(!scope.sees("other", 0));
    }

    #[test]
    fn a_scope_without_a_cap_sees_the_whole_book() {
        let scope = Scope::single("book", None);
        assert!(scope.sees("book", 9_999));
    }

    #[test]
    fn book_sets_deduplicate_and_keep_order() {
        let set = BookSet::new(["b".to_owned(), "a".to_owned(), "b".to_owned()]);
        assert_eq!(set.iter().collect::<Vec<_>>(), vec!["b", "a"]);
        assert!(set.contains("a"));
        assert!(!set.contains("c"));
    }
}
