//! Passage retrieval inside a reading scope.
//!
//! Questions are not keyword queries: "who kept the light at Corrow Point"
//! must not require every word, because "who" never appears in the book. The
//! keyword path therefore drops function words and matches any remaining
//! term, ranked by bm25; the vector path carries meaning. Both take a
//! [`Scope`], so the position filter cannot be forgotten.

use rusqlite::types::Value;
use rusqlite::{Connection, params_from_iter};

use crate::books::passages::{self, Passage};
use crate::error::Result;
use crate::search;
use crate::store::Scope;

/// A passage and how well it matched.
#[derive(Debug, Clone)]
pub struct Hit {
    /// The passage.
    pub passage: Passage,
    /// Higher is better; the negative bm25 rank.
    pub score: f64,
}

/// Words that carry no retrieval signal in a question.
const STOPWORDS: &[&str] = &[
    "a",
    "an",
    "and",
    "are",
    "as",
    "at",
    "be",
    "by",
    "did",
    "do",
    "does",
    "for",
    "from",
    "had",
    "has",
    "have",
    "he",
    "her",
    "his",
    "how",
    "in",
    "is",
    "it",
    "its",
    "of",
    "on",
    "or",
    "she",
    "that",
    "the",
    "their",
    "them",
    "there",
    "this",
    "to",
    "was",
    "were",
    "what",
    "when",
    "where",
    "which",
    "who",
    "whom",
    "why",
    "will",
    "with",
    "的",
    "了",
    "是",
    "在",
    "和",
    "与",
    "也",
    "都",
    "就",
    "被",
    "把",
    "给",
    "对",
    "从",
    "到",
    "上",
    "下",
    "里",
    "中",
    "这",
    "那",
    "有",
    "没",
    "吗",
    "呢",
    "吧",
    "啊",
    "什么",
    "谁",
    "何时",
    "哪里",
    "为什么",
    "怎么",
    "怎样",
];

/// The content words of a question.
///
/// Returns an empty list when nothing but function words was asked, so the
/// keyword path stays silent instead of matching half the book.
#[must_use]
pub fn question_terms(question: &str) -> Vec<String> {
    search::query_terms(question)
        .into_iter()
        .filter(|term| !STOPWORDS.contains(&term.as_str()))
        .collect()
}

/// Search the passage index for a question within a scope.
pub fn search_fts(conn: &Connection, query: &str, scope: &Scope, limit: usize) -> Result<Vec<Hit>> {
    let terms = question_terms(query);
    if terms.is_empty() || scope.books().is_empty() || limit == 0 {
        return Ok(Vec::new());
    }
    let expression = terms
        .iter()
        .map(|term| format!("\"{}\"", term.replace('"', "\"\"")))
        .collect::<Vec<_>>()
        .join(" OR ");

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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn drops_function_words_and_keeps_content_words() {
        assert_eq!(
            question_terms("Who kept the light at Corrow Point?"),
            vec!["kept", "light", "corrow", "point"]
        );
        assert_eq!(question_terms("这是谁的故事？"), vec!["故事"]);
    }

    #[test]
    fn a_question_of_only_function_words_has_no_terms() {
        assert_eq!(question_terms("Who is it?"), Vec::<String>::new());
        assert_eq!(question_terms("——"), Vec::<String>::new());
    }
}
