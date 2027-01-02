//! Passage embeddings: storage, brute-force search and fusion input.
//!
//! Stage 2 keeps vectors in SQLite and scans them in Rust. The `memory/`
//! stand-in never leaves this module, so replacing it with `LanceDB` later does
//! not touch callers.

use std::cmp::Ordering;

use rusqlite::types::Value;
use rusqlite::{Connection, OptionalExtension, params_from_iter};

use crate::books::passages::{self, Passage};
use crate::error::Result;
use crate::state::{AppState, now_ms};
use crate::store::Scope;

/// Smallest cosine similarity a vector hit must reach.
///
/// bge-m3 scores unrelated passages well below this; the value is checked
/// against the eval set before it is treated as final.
pub const RELEVANCE_FLOOR: f32 = 0.30;

/// A passage and its similarity to the query.
#[derive(Debug, Clone)]
pub struct VectorHit {
    /// The passage.
    pub passage: Passage,
    /// Cosine similarity, higher is better.
    pub score: f32,
}

/// Store one passage vector, replacing an older vector for the same model.
pub fn store(conn: &Connection, passage_id: &str, model: &str, vector: &[f32]) -> Result<()> {
    conn.execute(
        "INSERT INTO passage_embeddings (passage_id, model, dim, vector, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5)
         ON CONFLICT(passage_id, model) DO UPDATE SET
           dim = excluded.dim,
           vector = excluded.vector,
           created_at = excluded.created_at",
        rusqlite::params![
            passage_id,
            model,
            i32::try_from(vector.len()).unwrap_or(i32::MAX),
            encode(vector),
            now_ms()
        ],
    )?;
    Ok(())
}

/// Passages of a book that have no vector for a model yet.
pub fn missing(conn: &Connection, book_id: &str, model: &str) -> Result<Vec<Passage>> {
    let mut stmt = conn.prepare(
        "SELECT p.id, p.book_id, p.section_index, p.section_href, p.section_title, p.seq,
                p.char_start, p.char_end, p.text
         FROM passages p
         LEFT JOIN passage_embeddings e ON e.passage_id = p.id AND e.model = ?2
         WHERE p.book_id = ?1 AND e.passage_id IS NULL
         ORDER BY p.section_index, p.seq",
    )?;
    let rows = stmt.query_map(rusqlite::params![book_id, model], passages::map_passage)?;
    Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
}

/// Search the stored vectors inside a scope.
pub fn search(
    conn: &Connection,
    model: &str,
    query: &[f32],
    scope: &Scope,
    limit: usize,
) -> Result<Vec<VectorHit>> {
    if query.is_empty() || scope.books().is_empty() || limit == 0 {
        return Ok(Vec::new());
    }
    let query_norm = norm(query);
    if query_norm == 0.0 {
        return Ok(Vec::new());
    }

    let mut values = vec![Value::Text(model.to_owned())];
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
    let sql = format!(
        "SELECT p.id, p.book_id, p.section_index, p.section_href, p.section_title, p.seq,
                p.char_start, p.char_end, p.text, e.dim, e.vector
         FROM passage_embeddings e
         JOIN passages p ON p.id = e.passage_id
         JOIN books b ON b.id = p.book_id AND b.deleted_at IS NULL
         WHERE e.model = ?1 AND ({})
         ORDER BY p.book_id, p.section_index, p.seq",
        predicates.join(" OR ")
    );
    let mut stmt = conn.prepare(&sql)?;
    let rows = stmt.query_map(params_from_iter(values), |row| {
        let dim: i32 = row.get(9)?;
        let raw: Vec<u8> = row.get(10)?;
        Ok((passages::map_passage(row)?, dim, raw))
    })?;

    let mut hits = Vec::new();
    for row in rows {
        let (passage, dim, raw) = row?;
        let vector = decode(&raw);
        if usize::try_from(dim).ok() != Some(vector.len()) || vector.len() != query.len() {
            continue;
        }
        let similarity = cosine(query, query_norm, &vector);
        if similarity >= RELEVANCE_FLOOR {
            hits.push(VectorHit {
                passage,
                score: similarity,
            });
        }
    }
    hits.sort_by(|left, right| {
        right
            .score
            .partial_cmp(&left.score)
            .unwrap_or(Ordering::Equal)
            .then_with(|| left.passage.id.cmp(&right.passage.id))
    });
    hits.truncate(limit);
    Ok(hits)
}

/// Embed every passage of a book that has no vector for the configured model.
///
/// Returns the number of passages embedded; zero when no model is configured
/// or every passage already has a vector.
///
/// # Errors
///
/// Returns an error when passages cannot be read or stored, or when the
/// embedding endpoint fails.
pub async fn embed_missing(state: &AppState, book_id: &str) -> Result<usize> {
    let Some(llm) = state.llm.as_ref() else {
        return Ok(0);
    };
    let model = llm.embedding_model().to_owned();
    let pending = {
        let conn = state.db.conn()?;
        missing(&conn, book_id, &model)?
    };
    if pending.is_empty() {
        return Ok(0);
    }

    let mut embedded = 0;
    for batch in pending.chunks(16) {
        let texts = batch
            .iter()
            .map(|passage| passage.text.clone())
            .collect::<Vec<_>>();
        let result = llm.embed(&texts).await?;
        let conn = state.db.conn()?;
        let tx = conn.unchecked_transaction()?;
        for (passage, vector) in batch.iter().zip(result.vectors) {
            store(&tx, &passage.id, &result.model, &vector)?;
        }
        tx.commit()?;
        embedded += batch.len();
    }
    Ok(embedded)
}

/// Whether a passage already has a vector for a model.
pub fn has(conn: &Connection, passage_id: &str, model: &str) -> Result<bool> {
    Ok(conn
        .query_row(
            "SELECT 1 FROM passage_embeddings WHERE passage_id = ?1 AND model = ?2",
            rusqlite::params![passage_id, model],
            |_| Ok(true),
        )
        .optional()?
        .unwrap_or(false))
}

fn encode(vector: &[f32]) -> Vec<u8> {
    let mut out = Vec::with_capacity(vector.len() * 4);
    for value in vector {
        out.extend_from_slice(&value.to_le_bytes());
    }
    out
}

fn decode(raw: &[u8]) -> Vec<f32> {
    raw.as_chunks::<4>()
        .0
        .iter()
        .map(|chunk| f32::from_le_bytes(*chunk))
        .collect()
}

fn norm(vector: &[f32]) -> f32 {
    vector.iter().map(|value| value * value).sum::<f32>().sqrt()
}

fn cosine(query: &[f32], query_norm: f32, vector: &[f32]) -> f32 {
    let vector_norm = norm(vector);
    if vector_norm == 0.0 {
        return 0.0;
    }
    let dot = query
        .iter()
        .zip(vector)
        .map(|(left, right)| left * right)
        .sum::<f32>();
    dot / (query_norm * vector_norm)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::Db;

    fn vector(seed: f32) -> Vec<f32> {
        let mut values = vec![seed, 1.0, 0.0];
        let length = norm(&values);
        for value in &mut values {
            *value /= length;
        }
        values
    }

    #[test]
    fn blobs_round_trip() {
        let original = vec![0.1, -0.2, 3.5];
        assert_eq!(decode(&encode(&original)), original);
    }

    #[test]
    fn cosine_prefers_the_same_direction() {
        let a = vector(0.0);
        let b = vector(0.0);
        let c = vector(1.0);
        assert!((cosine(&a, norm(&a), &b) - 1.0).abs() < 1e-5);
        assert!(cosine(&a, norm(&a), &c) < 0.99);
    }

    #[test]
    fn stores_and_replaces_one_vector_per_model() {
        let db = Db::open_in_memory().expect("database");
        let conn = db.conn().expect("connection");
        conn.execute(
            "INSERT INTO books (id, file_hash, file_size, title, sort_title, added_at, updated_at)
             VALUES ('b', 'h', 1, 'T', 't', 0, 0)",
            [],
        )
        .expect("book");
        conn.execute(
            "INSERT INTO passages (id, book_id, section_index, section_href, section_title, seq,
                                   char_start, char_end, text)
             VALUES ('b:0:0', 'b', 0, 'c.xhtml', '', 0, 0, 1, 'text')",
            [],
        )
        .expect("passage");
        store(&conn, "b:0:0", "m", &[1.0, 0.0]).expect("store");
        store(&conn, "b:0:0", "m", &[0.0, 1.0]).expect("store");
        let count: i64 = conn
            .query_row("SELECT COUNT(*) FROM passage_embeddings", [], |row| {
                row.get(0)
            })
            .expect("count");
        assert_eq!(count, 1);
        assert!(has(&conn, "b:0:0", "m").expect("has"));
    }
}
