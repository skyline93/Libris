//! Cross-book full-text search, backed by SQLite FTS5 and jieba.
//!
//! Chapter text is split into jieba tokens at index time and stored as a
//! space-separated string, which the `unicode61` tokenizer indexes one
//! token at a time. Queries are segmented the same way and quoted, so FTS5
//! syntax in the user's input cannot change the query.

use std::collections::HashSet;
use std::sync::OnceLock;

use jieba_rs::Jieba;
use rusqlite::{Connection, params};
use serde::Serialize;

use crate::books::epub_text::SectionText;
use crate::error::Result;

/// One matching chapter, with a snippet around the first match.
#[derive(Debug, Serialize)]
pub struct SearchHit {
    /// Id of the book the match belongs to.
    pub book_id: String,
    /// Title of that book.
    pub book_title: String,
    /// Authors of that book.
    pub book_authors: Vec<String>,
    /// Cover extension of that book, when it has a cover.
    pub cover_ext: Option<String>,
    /// Spine position of the matching chapter.
    pub section_index: i64,
    /// Path of the matching chapter, usable as a reader target.
    pub section_href: String,
    /// Table-of-contents label of the chapter, when known.
    pub section_title: String,
    /// Text around the first match, with matches wrapped in `<mark>`.
    pub snippet: String,
    /// The first matched query term, used by the reader to find the exact hit.
    pub match_text: String,
    /// Passage containing the match, once the book has been passage-indexed.
    pub passage_id: String,
}

fn jieba() -> &'static Jieba {
    static JIEBA: OnceLock<Jieba> = OnceLock::new();
    JIEBA.get_or_init(Jieba::new)
}

/// One query token per word, lowercased and without pure punctuation.
fn query_terms(query: &str) -> Vec<String> {
    let mut seen = HashSet::new();
    jieba()
        .cut(query, true)
        .into_iter()
        .map(|token| token.word.to_lowercase())
        .filter(|term| is_word(term))
        .filter(|term| seen.insert(term.clone()))
        .collect()
}

/// The index form of a text: every jieba token, including sub-words, joined by
/// spaces.
pub(crate) fn index_tokens(text: &str) -> String {
    jieba()
        .cut_for_search(text, true)
        .into_iter()
        .map(|token| token.word.to_lowercase())
        .filter(|term| is_word(term))
        .collect::<Vec<_>>()
        .join(" ")
}

fn is_word(term: &str) -> bool {
    term.chars().any(char::is_alphanumeric) && term.len() <= 64
}

/// Replace the search index entries of a book with the given sections.
///
/// The caller owns the transaction, so the book row and its index commit or
/// roll back together.
pub fn index_book(conn: &Connection, book_id: &str, sections: &[SectionText]) -> Result<()> {
    conn.execute("DELETE FROM book_text WHERE book_id = ?1", [book_id])?;
    let mut insert = conn.prepare(
        "INSERT INTO book_text
           (book_id, section_index, section_href, section_title, title, tokens, raw_text)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
    )?;
    for section in sections {
        insert.execute(params![
            book_id,
            i64::try_from(section.index).unwrap_or(i64::MAX),
            section.href,
            section.title,
            index_tokens(&section.title),
            index_tokens(&section.text),
            section.text,
        ])?;
    }
    Ok(())
}

/// Search every indexed book for the given query.
///
/// # Errors
///
/// Returns an error when the query fails.
pub fn search(conn: &Connection, query: &str, limit: usize) -> Result<Vec<SearchHit>> {
    let terms = query_terms(query);
    if terms.is_empty() {
        return Ok(Vec::new());
    }
    let expression = terms
        .iter()
        .map(|term| format!("\"{}\"", term.replace('"', "\"\"")))
        .collect::<Vec<_>>()
        .join(" AND ");

    let mut stmt = conn.prepare(
        "SELECT passages.book_id, books.title, books.authors, books.cover_ext,
                passages.section_index, passages.section_href, passages.section_title,
                passages.text, passages.id
         FROM passage_fts
         JOIN passages ON passages.id = passage_fts.passage_id
         JOIN books ON books.id = passages.book_id AND books.deleted_at IS NULL
         WHERE passage_fts MATCH ?1
         ORDER BY bm25(passage_fts, 1.0, 0.0, 0.0, 0.0)
         LIMIT ?2",
    )?;
    let rows = stmt.query_map(
        params![expression, i64::try_from(limit).unwrap_or(i64::MAX)],
        |row| {
            let authors: String = row.get(2)?;
            let raw: String = row.get(7)?;
            Ok(SearchHit {
                book_id: row.get(0)?,
                book_title: row.get(1)?,
                book_authors: serde_json::from_str(&authors).unwrap_or_default(),
                cover_ext: row.get(3)?,
                section_index: row.get(4)?,
                section_href: row.get(5)?,
                section_title: row.get(6)?,
                snippet: snippet(&raw, &terms),
                match_text: first_match(&raw, &terms)
                    .map(|(_, term)| term.to_owned())
                    .unwrap_or_default(),
                passage_id: row.get(8)?,
            })
        },
    )?;
    let mut hits = rows.collect::<rusqlite::Result<Vec<_>>>()?;
    if hits.len() < limit {
        hits.extend(section_fallback(
            conn,
            &expression,
            &terms,
            limit - hits.len(),
        )?);
    }
    Ok(hits)
}

/// Section-level hits for books whose passages have not been rebuilt yet.
///
/// A book upgraded from a server without passages still has its `book_text`
/// rows. Until the background rebuild reaches it, those rows keep search
/// working; once it does, the passage index answers and this query matches
/// nothing for that book.
fn section_fallback(
    conn: &Connection,
    expression: &str,
    terms: &[String],
    remaining: usize,
) -> Result<Vec<SearchHit>> {
    let mut stmt = conn.prepare(
        "SELECT book_text.book_id, books.title, books.authors, books.cover_ext,
                book_text.section_index, book_text.section_href, book_text.section_title,
                book_text.raw_text
         FROM book_text
         JOIN books ON books.id = book_text.book_id AND books.deleted_at IS NULL
         WHERE book_text MATCH ?1
           AND books.text_version < ?2
         ORDER BY bm25(book_text, 0.0, 0.0, 0.0, 0.0, 5.0, 1.0, 0.0)
         LIMIT ?3",
    )?;
    let rows = stmt.query_map(
        params![
            expression,
            crate::books::passages::TEXT_VERSION,
            i64::try_from(remaining).unwrap_or(i64::MAX)
        ],
        |row| {
            let authors: String = row.get(2)?;
            let raw: String = row.get(7)?;
            Ok(SearchHit {
                book_id: row.get(0)?,
                book_title: row.get(1)?,
                book_authors: serde_json::from_str(&authors).unwrap_or_default(),
                cover_ext: row.get(3)?,
                section_index: row.get(4)?,
                section_href: row.get(5)?,
                section_title: row.get(6)?,
                snippet: snippet(&raw, terms),
                match_text: first_match(&raw, terms)
                    .map(|(_, term)| term.to_owned())
                    .unwrap_or_default(),
                passage_id: String::new(),
            })
        },
    )?;
    Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
}

const SNIPPET_BEFORE: usize = 40;
const SNIPPET_LENGTH: usize = 160;
const ELLIPSIS: char = '…';

fn first_match<'a>(raw: &str, terms: &'a [String]) -> Option<(usize, &'a str)> {
    let lower = raw.to_lowercase();
    let matches = terms
        .iter()
        .filter_map(|term| lower.find(term).map(|index| (index, term.as_str())));
    // Prefer a multi-character term so a query like "paragraph 1" lands on the
    // word, not on the first lone digit in a chapter heading.
    matches
        .clone()
        .filter(|(_, term)| term.chars().count() > 1)
        .min_by_key(|(index, _)| *index)
        .or_else(|| matches.min_by_key(|(index, _)| *index))
}

fn snippet(raw: &str, terms: &[String]) -> String {
    let anchor = first_match(raw, terms).map_or(0, |(index, _)| index);
    let start = floor_boundary(raw, anchor.saturating_sub(SNIPPET_BEFORE));
    let end = ceil_boundary(raw, (anchor + SNIPPET_LENGTH).min(raw.len()));

    let mut out = String::new();
    if start > 0 {
        out.push(ELLIPSIS);
    }
    out.push_str(&mark(&raw[start..end], terms));
    if end < raw.len() {
        out.push(ELLIPSIS);
    }
    out
}

/// Largest char boundary of `text` that is not past `index`.
///
/// Slicing a string at a byte offset that falls inside a character panics;
/// every offset that comes from a byte limit must pass through here first.
pub(crate) fn floor_boundary(text: &str, mut index: usize) -> usize {
    while index > 0 && !text.is_char_boundary(index) {
        index -= 1;
    }
    index
}

fn ceil_boundary(text: &str, mut index: usize) -> usize {
    while index < text.len() && !text.is_char_boundary(index) {
        index += 1;
    }
    index
}

/// Escape a snippet and wrap every term occurrence in `<mark>`.
///
/// The result is safe to render as HTML: only the `<mark>` tags are markup.
fn mark(text: &str, terms: &[String]) -> String {
    let lower = text.to_lowercase();
    let mut ranges = Vec::new();
    for term in terms {
        let mut from = 0;
        while let Some(offset) = lower[from..].find(term.as_str()) {
            let start = floor_boundary(text, from + offset);
            let end = ceil_boundary(text, from + offset + term.len());
            if end > start {
                ranges.push((start, end));
            }
            from = (start + 1).max(from + offset + term.len());
        }
    }
    ranges.sort_unstable();

    let mut merged: Vec<(usize, usize)> = Vec::with_capacity(ranges.len());
    for (start, end) in ranges {
        if let Some(last) = merged.last_mut()
            && start <= last.1
        {
            last.1 = last.1.max(end);
            continue;
        }
        merged.push((start, end));
    }

    let mut out = String::new();
    let mut cursor = 0;
    for (start, end) in merged {
        if start < cursor || end > text.len() {
            continue;
        }
        out.push_str(&escape(&text[cursor..start]));
        out.push_str("<mark>");
        out.push_str(&escape(&text[start..end]));
        out.push_str("</mark>");
        cursor = end;
    }
    out.push_str(&escape(&text[cursor..]));
    out
}

fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for ch in text.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            _ => out.push(ch),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn segments_chinese_and_english() {
        let terms = query_terms("风暴 stormy");
        assert!(terms.contains(&"风暴".to_owned()));
        assert!(terms.contains(&"stormy".to_owned()));
    }

    #[test]
    fn drops_punctuation_only_terms() {
        assert_eq!(query_terms("—— ！"), Vec::<String>::new());
    }

    #[test]
    fn marks_matches_and_escapes_markup() {
        let marked = mark("a <b> stormy night", &["stormy".to_owned()]);
        assert_eq!(marked, "a &lt;b&gt; <mark>stormy</mark> night");
    }

    #[test]
    fn snippet_is_windowed() {
        let raw = "x".repeat(500) + " needle " + &"y".repeat(500);
        let snippet = snippet(&raw, &["needle".to_owned()]);
        assert!(snippet.starts_with(ELLIPSIS));
        assert!(snippet.contains("<mark>needle</mark>"));
        assert!(snippet.ends_with(ELLIPSIS));
        assert!(snippet.chars().count() < 220);
    }
}
