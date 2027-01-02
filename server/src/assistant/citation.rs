//! Verbatim citations.
//!
//! A claim is only allowed to leave the server when its quote appears in the
//! passage text. Comparison ignores how whitespace was folded, because
//! extraction and the model may disagree about line breaks; it does not ignore
//! words, punctuation or order.

use serde::Serialize;

use crate::store::Scope;

/// Longest quote accepted, in characters.
pub const MAX_QUOTE_CHARS: usize = 4_000;

/// A citation a claim points at.
#[derive(Debug, Clone, Serialize)]
pub struct Citation {
    /// Book id.
    pub book_id: String,
    /// Zero-based spine position.
    pub section_index: i64,
    /// Section path, usable as a reader target.
    pub section_href: String,
    /// Position inside the section.
    pub seq: i64,
    /// Passage id, `<book>:<section>:<seq>`.
    pub passage_id: String,
    /// Passage text version the quote was checked against.
    pub text_version: i64,
    /// Verbatim quote.
    pub quote: String,
}

impl Citation {
    /// Build a citation for a passage.
    #[must_use]
    pub fn new(
        passage: &crate::books::passages::Passage,
        text_version: i64,
        quote: impl Into<String>,
    ) -> Self {
        Self {
            book_id: passage.book_id.clone(),
            section_index: passage.section_index,
            section_href: passage.section_href.clone(),
            seq: passage.seq,
            passage_id: passage.id.clone(),
            text_version,
            quote: quote.into(),
        }
    }

    /// Canonical `libris://` URI.
    #[must_use]
    pub fn uri(&self) -> String {
        format!(
            "libris://b/{}/s/{}/p/{}?v={}&q={}",
            encode(&self.book_id),
            self.section_index,
            self.seq,
            self.text_version,
            encode(&self.quote)
        )
    }

    /// The same citation as an HTTPS link under the canonical origin.
    #[must_use]
    pub fn https_uri(&self, canonical_origin: &str) -> String {
        format!(
            "{canonical_origin}/books/{}/read?section={}&passage={}#q={}",
            encode(&self.book_id),
            self.section_index,
            encode(&self.passage_id),
            encode(&self.quote)
        )
    }
}

/// Why a quote was rejected.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum CitationProblem {
    /// The quote is empty after trimming.
    EmptyQuote,
    /// The quote is longer than [`MAX_QUOTE_CHARS`].
    QuoteTooLong,
    /// The quote is not a verbatim part of the passage.
    QuoteNotInPassage,
    /// The passage is outside the reader's visible range.
    OutsideScope,
    /// The passage belongs to a different book than the citation says.
    WrongBook,
}

impl CitationProblem {
    /// Stable code used in logs and tests.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::EmptyQuote => "empty_quote",
            Self::QuoteTooLong => "quote_too_long",
            Self::QuoteNotInPassage => "quote_not_in_passage",
            Self::OutsideScope => "outside_scope",
            Self::WrongBook => "wrong_book",
        }
    }
}

/// Check a quote against the passage it claims to come from.
pub fn check_quote(passage_text: &str, quote: &str) -> Result<(), CitationProblem> {
    let quote = quote.trim();
    if quote.is_empty() {
        return Err(CitationProblem::EmptyQuote);
    }
    if quote.chars().count() > MAX_QUOTE_CHARS {
        return Err(CitationProblem::QuoteTooLong);
    }
    if contains_folded(passage_text, quote) {
        Ok(())
    } else {
        Err(CitationProblem::QuoteNotInPassage)
    }
}

/// Validate a citation against its passage and the reader's scope.
pub fn validate(
    citation: &Citation,
    passage: &crate::books::passages::Passage,
    scope: &Scope,
) -> Result<(), CitationProblem> {
    if passage.book_id != citation.book_id {
        return Err(CitationProblem::WrongBook);
    }
    if !scope.sees(&passage.book_id, passage.section_index) {
        return Err(CitationProblem::OutsideScope);
    }
    check_quote(&passage.text, &citation.quote)
}

/// Whether `needle` appears in `haystack` after folding whitespace runs to a
/// single space and trimming.
#[must_use]
pub fn contains_folded(haystack: &str, needle: &str) -> bool {
    let haystack = fold(haystack);
    let needle = fold(needle);
    !needle.is_empty() && haystack.contains(&needle)
}

fn fold(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Percent-encode a URI component, keeping only RFC 3986 unreserved bytes.
fn encode(value: &str) -> String {
    use std::fmt::Write as _;
    value
        .chars()
        .fold(String::with_capacity(value.len()), |mut out, ch| {
            if ch.is_ascii_alphanumeric() || matches!(ch, '-' | '.' | '_' | '~') {
                out.push(ch);
            } else {
                let mut buffer = [0u8; 4];
                for byte in ch.encode_utf8(&mut buffer).as_bytes() {
                    let _ = write!(out, "%{byte:02X}");
                }
            }
            out
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn passage(text: &str) -> crate::books::passages::Passage {
        crate::books::passages::Passage {
            id: "book:2:1".to_owned(),
            book_id: "book".to_owned(),
            section_index: 2,
            section_href: "ch.xhtml".to_owned(),
            section_title: "Chapter".to_owned(),
            seq: 1,
            char_start: 0,
            char_end: i64::try_from(text.len()).unwrap_or(0),
            text: text.to_owned(),
        }
    }

    #[test]
    fn accepts_a_verbatim_quote_across_line_breaks() {
        assert!(check_quote("It was a dark\n\nand stormy night.", "dark and stormy").is_ok());
        assert!(check_quote("这是一个风暴之夜。", "风暴之夜").is_ok());
    }

    #[test]
    fn rejects_changed_words_and_punctuation() {
        assert_eq!(
            check_quote("the cat sat", "a cat sat"),
            Err(CitationProblem::QuoteNotInPassage)
        );
        assert_eq!(
            check_quote("wait, what", "wait what"),
            Err(CitationProblem::QuoteNotInPassage)
        );
    }

    #[test]
    fn rejects_empty_and_huge_quotes() {
        assert_eq!(check_quote("text", "   "), Err(CitationProblem::EmptyQuote));
        assert_eq!(
            check_quote("text", &"a".repeat(MAX_QUOTE_CHARS + 1)),
            Err(CitationProblem::QuoteTooLong)
        );
    }

    #[test]
    fn citations_encode_their_query_and_build_both_uris() {
        let citation = Citation {
            book_id: "book-1".to_owned(),
            section_index: 2,
            section_href: "ch.xhtml".to_owned(),
            seq: 1,
            passage_id: "book-1:2:1".to_owned(),
            text_version: 7,
            quote: "a & b".to_owned(),
        };
        assert_eq!(
            citation.uri(),
            "libris://b/book-1/s/2/p/1?v=7&q=a%20%26%20b"
        );
        assert_eq!(
            citation.https_uri("https://libris.example.com"),
            "https://libris.example.com/books/book-1/read?section=2&passage=book-1%3A2%3A1#q=a%20%26%20b"
        );
    }

    #[test]
    fn validation_enforces_scope_and_book() {
        let text = "the cat sat on the mat";
        let found = passage(text);
        let scope = Scope::single("book", Some(1));
        let citation = Citation::new(&found, 1, "the cat");
        assert_eq!(
            validate(&citation, &found, &scope),
            Err(CitationProblem::OutsideScope)
        );

        let scope = Scope::single("book", Some(2));
        assert_eq!(validate(&citation, &found, &scope), Ok(()));

        let mut other = citation.clone();
        other.book_id = "other".to_owned();
        assert_eq!(
            validate(&other, &found, &scope),
            Err(CitationProblem::WrongBook)
        );
    }
}
