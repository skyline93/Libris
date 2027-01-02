//! Passage retrieval inside a reading scope.
//!
//! Stage 2 uses the passage FTS index. Vector search and fusion land next; the
//! signature already takes a [`Scope`], so callers do not change when they do.

use rusqlite::types::Value;
use rusqlite::{Connection, params_from_iter};

use super::Scope;
use crate::books::passages::{self, Passage};
use crate::error::Result;
use crate::search;

/// A passage and how well it matched.
#[derive(Debug, Clone)]
pub struct Hit {
    /// The passage.
    pub passage: Passage,
    /// Higher is better; the negative bm25 rank.
    pub score: f64,
}

/// Search the passage index for a query within a scope.
pub fn search_fts(conn: &Connection, query: &str, scope: &Scope, limit: usize) -> Result<Vec<Hit>> {
    let terms = search::query_terms(query);
    if terms.is_empty() || scope.books().is_empty() || limit == 0 {
        return Ok(Vec::new());
    }
    let expression = terms
        .iter()
        .map(|term| format!("\"{}\"", term.replace('"', "\"\"")))
        .collect::<Vec<_>>()
        .join(" AND ");

    let mut values = vec![Value::Text(expression)];
    let mut predicates = Vec::new();
    for book in scope.books().iter() {
        values.push(Value::Text(book.clone()));
        let book_index = values.len();
        match scope.cap(book) {
            Some(cap) => {
                values.push(Value::Integer(cap));
                let cap_index = values.len();
                predicates.push(format!(
                    "(p.book_id = ?{book_index} AND p.section_index <= ?{cap_index})"
                ));
            }
            None => predicates.push(format!("p.book_id = ?{book_index}")),
        }
    }
    values.push(Value::Integer(i64::try_from(limit).unwrap_or(i64::MAX)));
    let limit_index = values.len();

    let sql = format!(
        "SELECT p.id, p.book_id, p.section_index, p.section_href, p.section_title, p.seq,
                p.char_start, p.char_end, p.text,
                bm25(passage_fts, 1.0, 0.0, 0.0, 0.0)
         FROM passage_fts
         JOIN passages p ON p.id = passage_fts.passage_id
         JOIN books b ON b.id = p.book_id AND b.deleted_at IS NULL
         WHERE passage_fts MATCH ?1 AND ({})
         ORDER BY bm25(passage_fts, 1.0, 0.0, 0.0, 0.0)
         LIMIT ?{limit_index}",
        predicates.join(" OR ")
    );

    let mut stmt = conn.prepare(&sql)?;
    let rows = stmt.query_map(params_from_iter(values), |row| {
        let rank: f64 = row.get(9)?;
        Ok(Hit {
            passage: passages::map_passage(row)?,
            score: -rank,
        })
    })?;
    Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
}
