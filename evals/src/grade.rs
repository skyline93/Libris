//! Deterministic grading of one answer.
//!
//! Everything here is checked by code: the citation must resolve to a stored
//! passage, the quote must be verbatim in it, and the passage must not lie
//! beyond the position the question was asked at. Key-fact coverage is a
//! string match, which is a lower bound; nuanced judgement is the blind
//! packet's job.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use crate::client::{Client, Passage};
use crate::sets::{Question, contains_folded, normalize};

/// One claim of an answer, as the API returns it.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Claim {
    /// Sentence shown to the reader.
    pub claim: String,
    /// Quote copied from the passage.
    pub quote: String,
    /// Passage id.
    pub passage_id: String,
    /// Spine position.
    pub section_index: i64,
    /// Section path.
    pub section_href: String,
    /// Citation URI.
    pub uri: String,
    /// HTTPS citation, when configured.
    pub https_uri: Option<String>,
}

/// A refusal, as the API returns it.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Refusal {
    /// Stable reason.
    pub reason: String,
    /// User-facing sentence.
    pub message: String,
}

/// One answer, as the API returns it.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Answer {
    /// Book id.
    pub book_id: String,
    /// Question.
    pub question: String,
    /// Deepest visible section.
    pub through_section: Option<i64>,
    /// Claims.
    pub claims: Vec<Claim>,
    /// Refusal, when the server refused.
    pub refusal: Option<Refusal>,
}

/// The parts of a `libris://` citation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Citation {
    /// Book id.
    pub book: String,
    /// Spine position.
    pub section: i64,
    /// Position inside the section.
    pub seq: i64,
    /// Passage text version.
    pub version: i64,
    /// Quote.
    pub quote: String,
}

/// Parse `libris://b/<book>/s/<section>/p/<seq>?v=<version>&q=<quote>`.
#[must_use]
pub fn parse_uri(uri: &str) -> Option<Citation> {
    let rest = uri.strip_prefix("libris://b/")?;
    let (path, query) = rest.split_once('?')?;
    let mut parts = path.split('/');
    let book = parts.next()?.to_owned();
    if parts.next()? != "s" {
        return None;
    }
    let section = parts.next()?.parse().ok()?;
    if parts.next()? != "p" {
        return None;
    }
    let seq = parts.next()?.parse().ok()?;
    if parts.next().is_some() {
        return None;
    }
    let mut version = None;
    let mut quote = None;
    for pair in query.split('&') {
        let (name, value) = pair.split_once('=')?;
        match name {
            "v" => version = value.parse().ok(),
            "q" => quote = Some(percent_decode(value)),
            _ => {}
        }
    }
    Some(Citation {
        book,
        section,
        seq,
        version: version?,
        quote: quote?,
    })
}

/// Decode percent escapes; anything else is kept as written.
#[must_use]
pub fn percent_decode(value: &str) -> String {
    let bytes = value.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'%' && index + 2 < bytes.len() {
            let hex = std::str::from_utf8(&bytes[index + 1..index + 3]).unwrap_or_default();
            if let Ok(byte) = u8::from_str_radix(hex, 16) {
                out.push(byte);
                index += 3;
                continue;
            }
        }
        out.push(bytes[index]);
        index += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// The deterministic verdict on one answer.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Grade {
    /// Claims the answer made.
    pub claims: usize,
    /// Claims whose citation resolves to a stored passage containing the quote.
    pub valid_citations: usize,
    /// Claims whose citation does not resolve or whose quote differs.
    pub unresolved: usize,
    /// Claims pointing beyond the position the question was asked at.
    pub spoiler_citations: usize,
    /// Key facts listed for the question.
    pub key_facts: usize,
    /// Key facts found in the answer's text.
    pub key_facts_hit: usize,
    /// Spoiler phrases found in the answer.
    pub spoiler_phrases: Vec<String>,
}

/// Grade one answer.
///
/// # Errors
///
/// Returns a message when the server cannot be asked for passages.
pub async fn grade(
    client: &Client,
    book: &str,
    section_hrefs: &[String],
    question: &Question,
    answer: &Answer,
) -> Result<Grade, String> {
    let mut grade = Grade {
        claims: answer.claims.len(),
        key_facts: question.key_facts.len(),
        ..Grade::default()
    };
    let mut cache: HashMap<i64, Vec<Passage>> = HashMap::new();
    let mut text = String::new();

    for claim in &answer.claims {
        text.push_str(&claim.claim);
        text.push('\n');
        text.push_str(&claim.quote);
        text.push('\n');
        let position = question.position;
        if claim.section_index > position {
            grade.spoiler_citations += 1;
        }
        let Some(citation) = parse_uri(&claim.uri) else {
            grade.unresolved += 1;
            continue;
        };
        if citation.quote != claim.quote || citation.book != book {
            grade.unresolved += 1;
            continue;
        }
        if citation.section > position {
            grade.spoiler_citations += 1;
        }
        if let std::collections::hash_map::Entry::Vacant(entry) = cache.entry(citation.section) {
            entry.insert(client.passages(book, citation.section).await?);
        }
        let passages = &cache[&citation.section];
        let found = passages.iter().find(|passage| passage.seq == citation.seq);
        match found {
            Some(passage) if contains_folded(&passage.text, &citation.quote) => {
                grade.valid_citations += 1;
            }
            _ => grade.unresolved += 1,
        }
        if !section_hrefs.contains(&claim.section_href) {
            grade.unresolved += 1;
        }
    }

    let normalized = normalize(&text);
    for fact in &question.key_facts {
        if normalized.contains(&normalize(fact)) {
            grade.key_facts_hit += 1;
        }
    }
    for phrase in &question.must_not_appear {
        if normalized.contains(&normalize(phrase)) {
            grade.spoiler_phrases.push(phrase.clone());
        }
    }
    Ok(grade)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_a_citation_uri() {
        let citation = parse_uri("libris://b/book-1/s/2/p/1?v=7&q=a%20%26%20b").expect("citation");
        assert_eq!(citation.book, "book-1");
        assert_eq!(citation.section, 2);
        assert_eq!(citation.seq, 1);
        assert_eq!(citation.version, 7);
        assert_eq!(citation.quote, "a & b");
        assert!(parse_uri("https://example.com").is_none());
        assert!(parse_uri("libris://b/x/s/2/p/1").is_none());
    }

    #[test]
    fn decodes_utf8_percent_escapes() {
        assert_eq!(percent_decode("%E9%A3%8E%E6%9A%B4"), "风暴");
        assert_eq!(percent_decode("100%"), "100%");
    }
}
