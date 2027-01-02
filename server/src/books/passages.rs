//! Paragraph-level passages: the unit of citation, retrieval and evaluation.
//!
//! A passage is a run of paragraphs, roughly one scene, cut on paragraph
//! boundaries so it never starts or ends mid-sentence. Ids are stable for a
//! given text version: `<book_id>:<section_index>:<seq>`.

use rusqlite::{Connection, OptionalExtension, params};
use serde::Serialize;

use crate::error::Result;
use crate::search::{self, floor_boundary};

/// Version of the paragraph splitting and passage layout.
///
/// Books indexed with an older version are rebuilt in the background. Bump it
/// whenever extraction, splitting or passage ids change.
pub const TEXT_VERSION: i64 = 1;

/// Largest passage in bytes, unless a single paragraph is longer than this.
///
/// The limit is in bytes, not characters: a passage of Chinese text holds
/// about a third of the characters an English one of the same size does.
const MAX_BYTES: usize = 1500;

/// One passage ready to be stored.
#[derive(Debug, Clone)]
pub struct Draft {
    /// Zero-based spine position of the section.
    pub section_index: i64,
    /// Section path, usable as a reader target.
    pub section_href: String,
    /// Table-of-contents label of the section, when known.
    pub section_title: String,
    /// Position inside the section, from zero.
    pub seq: i64,
    /// Byte offset of the first character in the section text.
    pub char_start: i64,
    /// Byte offset just past the last character.
    pub char_end: i64,
    /// Passage text.
    pub text: String,
}

/// A stored passage.
#[derive(Debug, Clone, Serialize)]
pub struct Passage {
    /// Stable id, `<book_id>:<section_index>:<seq>`.
    pub id: String,
    /// Book the passage belongs to.
    pub book_id: String,
    /// Zero-based spine position of the section.
    pub section_index: i64,
    /// Section path, usable as a reader target.
    pub section_href: String,
    /// Table-of-contents label of the section, when known.
    pub section_title: String,
    /// Position inside the section.
    pub seq: i64,
    /// Byte offset of the first character in the section text.
    pub char_start: i64,
    /// Byte offset just past the last character.
    pub char_end: i64,
    /// Passage text.
    pub text: String,
}

/// Cut one section into passages.
///
/// Paragraph boundaries are preserved; a paragraph longer than [`MAX_BYTES`]
/// is split at sentence or word boundaries.
#[must_use]
pub fn split(section_index: usize, href: &str, title: &str, text: &str) -> Vec<Draft> {
    let meta = SectionMeta {
        index: i64::try_from(section_index).unwrap_or(i64::MAX),
        href,
        title,
    };
    let mut drafts = Vec::new();
    let mut current: Option<(usize, usize)> = None;

    for (start, end) in blocks(text) {
        if end - start > MAX_BYTES {
            if let Some((begin, finish)) = current.take() {
                push_draft(&mut drafts, &meta, text, begin, finish);
            }
            for (begin, finish) in cut_long(text, start, end) {
                push_draft(&mut drafts, &meta, text, begin, finish);
            }
            continue;
        }
        match current {
            Some((begin, _)) if end - begin <= MAX_BYTES => current = Some((begin, end)),
            _ => {
                if let Some((begin, finish)) = current.take() {
                    push_draft(&mut drafts, &meta, text, begin, finish);
                }
                current = Some((start, end));
            }
        }
    }
    if let Some((begin, finish)) = current {
        push_draft(&mut drafts, &meta, text, begin, finish);
    }
    drafts
}

/// Section-level values every passage in a section shares.
struct SectionMeta<'a> {
    index: i64,
    href: &'a str,
    title: &'a str,
}

/// Byte ranges of the non-empty paragraphs in a section.
fn blocks(text: &str) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    let mut cursor = 0;
    for block in text.split("\n\n") {
        let start = cursor + block.len() - block.trim_start().len();
        let end = cursor + block.trim_end().len();
        if end > start {
            out.push((start, end));
        }
        cursor += block.len() + 2;
    }
    out
}

/// Split an oversized paragraph, preferring sentence ends and then words.
fn cut_long(text: &str, start: usize, end: usize) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    let mut cursor = start;
    while end - cursor > MAX_BYTES {
        // `cursor` is a char boundary, `cursor + MAX_BYTES` need not be: in
        // multibyte text it regularly lands inside a character.
        let limit = floor_boundary(text, cursor + MAX_BYTES);
        let window = &text[cursor..limit];
        let cut = sentence_end(window)
            .or_else(|| window.rfind(char::is_whitespace))
            .filter(|offset| *offset > window.len() / 2)
            .map_or(limit, |offset| cursor + offset);
        let cut = if cut <= cursor { limit } else { cut };
        push_range(&mut out, text, cursor, cut);
        cursor = cut;
    }
    push_range(&mut out, text, cursor, end);
    out
}

/// Byte offset just past the last sentence terminator in a window.
fn sentence_end(window: &str) -> Option<usize> {
    window
        .char_indices()
        .filter(|(_, ch)| matches!(ch, '。' | '！' | '？' | '；' | '.' | '!' | '?' | ';'))
        .map(|(index, ch)| index + ch.len_utf8())
        .next_back()
}

fn push_range(out: &mut Vec<(usize, usize)>, text: &str, start: usize, end: usize) {
    debug_assert!(text.is_char_boundary(start) && text.is_char_boundary(end));
    let piece = &text[start..end];
    let lead = piece.len() - piece.trim_start().len();
    let begin = start + lead;
    let finish = start + piece.trim_end().len();
    if finish > begin {
        out.push((begin, finish));
    }
}

fn push_draft(
    drafts: &mut Vec<Draft>,
    meta: &SectionMeta<'_>,
    text: &str,
    start: usize,
    end: usize,
) {
    let seq = i64::try_from(drafts.len()).unwrap_or(i64::MAX);
    drafts.push(Draft {
        section_index: meta.index,
        section_href: meta.href.to_owned(),
        section_title: meta.title.to_owned(),
        seq,
        char_start: i64::try_from(start).unwrap_or(i64::MAX),
        char_end: i64::try_from(end).unwrap_or(i64::MAX),
        text: text[start..end].to_owned(),
    });
}

/// Id of a passage.
#[must_use]
pub fn id(book_id: &str, section_index: i64, seq: i64) -> String {
    format!("{book_id}:{section_index}:{seq}")
}

/// Replace every stored passage and passage index entry of a book.
///
/// The caller owns the transaction, so a rebuild becomes visible atomically
/// and readers keep using the previous version until it commits.
pub fn replace(conn: &Connection, book_id: &str, drafts: &[Draft]) -> Result<()> {
    conn.execute("DELETE FROM passage_fts WHERE book_id = ?1", [book_id])?;
    conn.execute("DELETE FROM passages WHERE book_id = ?1", [book_id])?;
    let mut passage = conn.prepare(
        "INSERT INTO passages
           (id, book_id, section_index, section_href, section_title, seq,
            char_start, char_end, text)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
    )?;
    let mut index = conn.prepare(
        "INSERT INTO passage_fts (tokens, passage_id, book_id, section_index)
         VALUES (?1, ?2, ?3, ?4)",
    )?;
    for draft in drafts {
        let passage_id = id(book_id, draft.section_index, draft.seq);
        passage.execute(params![
            passage_id,
            book_id,
            draft.section_index,
            draft.section_href,
            draft.section_title,
            draft.seq,
            draft.char_start,
            draft.char_end,
            draft.text,
        ])?;
        index.execute(params![
            search::index_tokens(&draft.text),
            passage_id,
            book_id,
            draft.section_index,
        ])?;
    }
    Ok(())
}

/// Passages of one section, in reading order.
pub fn for_section(conn: &Connection, book_id: &str, section_index: i64) -> Result<Vec<Passage>> {
    let mut stmt = conn.prepare(
        "SELECT id, book_id, section_index, section_href, section_title, seq,
                char_start, char_end, text
         FROM passages WHERE book_id = ?1 AND section_index = ?2 ORDER BY seq",
    )?;
    let rows = stmt.query_map(params![book_id, section_index], map_passage)?;
    Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
}

/// One passage by id, for citation resolution.
pub fn get(conn: &Connection, book_id: &str, passage_id: &str) -> Result<Option<Passage>> {
    Ok(conn
        .query_row(
            "SELECT id, book_id, section_index, section_href, section_title, seq,
                    char_start, char_end, text
             FROM passages WHERE book_id = ?1 AND id = ?2",
            params![book_id, passage_id],
            map_passage,
        )
        .optional()?)
}

fn map_passage(row: &rusqlite::Row<'_>) -> rusqlite::Result<Passage> {
    Ok(Passage {
        id: row.get(0)?,
        book_id: row.get(1)?,
        section_index: row.get(2)?,
        section_href: row.get(3)?,
        section_title: row.get(4)?,
        seq: row.get(5)?,
        char_start: row.get(6)?,
        char_end: row.get(7)?,
        text: row.get(8)?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn short_sections_become_one_passage() {
        let text = "First paragraph.\n\nSecond paragraph.";
        let drafts = split(3, "ch.xhtml", "Chapter", text);
        assert_eq!(drafts.len(), 1);
        assert_eq!(drafts[0].text, text);
        assert_eq!(drafts[0].section_index, 3);
        assert_eq!(drafts[0].seq, 0);
        assert_eq!(drafts[0].char_start, 0);
        assert_eq!(i64::try_from(text.len()).unwrap_or(0), drafts[0].char_end);
    }

    #[test]
    fn groups_paragraphs_whose_combined_size_fits() {
        let paragraph = "word ".repeat(60).trim_end().to_owned();
        let text = [paragraph.as_str(); 10].join("\n\n");
        let drafts = split(0, "ch.xhtml", "Chapter", &text);
        assert!(drafts.len() > 1);
        for draft in &drafts {
            assert!(draft.text.len() <= MAX_BYTES);
            assert!(!draft.text.starts_with(' '));
            assert!(!draft.text.ends_with(' '));
            let start = usize::try_from(draft.char_start).expect("offset");
            let end = usize::try_from(draft.char_end).expect("offset");
            assert_eq!(&text[start..end], draft.text);
        }
        let joined = drafts
            .iter()
            .map(|draft| draft.text.as_str())
            .collect::<Vec<_>>()
            .join("\n\n");
        assert_eq!(joined, text);
    }

    #[test]
    fn splits_a_paragraph_that_is_longer_than_a_passage() {
        let sentence = "This is one sentence. ";
        let text = sentence.repeat(200);
        let drafts = split(0, "ch.xhtml", "Chapter", &text);
        assert!(drafts.len() > 1);
        for draft in &drafts {
            assert!(draft.text.len() <= MAX_BYTES);
            let start = usize::try_from(draft.char_start).expect("offset");
            let end = usize::try_from(draft.char_end).expect("offset");
            assert_eq!(&text[start..end], draft.text);
        }
    }

    #[test]
    fn keeps_a_large_paragraph_together_with_neighbours_only_up_to_the_limit() {
        let long = "a".repeat(1000);
        let text = format!("{long}\n\n{}\n\n{long}", "b".repeat(30));
        let drafts = split(0, "ch.xhtml", "Chapter", &text);
        // 1000 + 30 fits, adding another 1000 does not.
        assert_eq!(drafts.len(), 2);
        assert!(drafts[0].text.starts_with('a'));
        assert!(drafts[0].text.ends_with('b'));
        assert!(drafts[1].text.starts_with('a'));
    }

    #[test]
    fn ids_are_stable() {
        let drafts = split(2, "ch.xhtml", "Chapter", "A.\n\nB.");
        assert_eq!(
            id("book", drafts[0].section_index, drafts[0].seq),
            "book:2:0"
        );
    }

    #[test]
    fn splits_a_long_paragraph_of_multibyte_text() {
        // 1499 ASCII bytes put the 1500-byte cut inside the first CJK character.
        let text = format!("{}{}", "a".repeat(1499), "绪".repeat(400));
        let drafts = split(0, "ch.xhtml", "Chapter", &text);
        assert!(drafts.len() > 1);
        assert_drafts_match_text(&text, &drafts);
    }

    #[test]
    fn cuts_a_long_chinese_paragraph_at_sentence_ends() {
        let text = "这是第一句话。".repeat(400);
        let drafts = split(0, "ch.xhtml", "Chapter", &text);
        assert!(drafts.len() > 1);
        for draft in &drafts {
            assert!(draft.text.ends_with('。'));
        }
        assert_drafts_match_text(&text, &drafts);
    }

    #[test]
    fn keeps_every_byte_of_arbitrary_multibyte_text() {
        // Byte offsets drift against multibyte characters in ways no fixed
        // example covers, so sweep alignments with a deterministic generator.
        // The second alphabet has no sentence end or whitespace, which forces
        // the cut onto the byte limit every time.
        let alphabets: [&[&str]; 2] = [
            &["a", " ", "绪", "。", "😀", "é", "\n\n", "word ", "…"],
            &["a", "绪", "😀", "é"],
        ];
        for pieces in alphabets {
            for seed in 0..400_u64 {
                let mut rng = Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15).wrapping_add(1));
                let target = rng.below(6_000);
                let mut text = String::new();
                while text.len() < target {
                    let index = rng.below(pieces.len());
                    text.push_str(pieces[index]);
                }
                let drafts = split(0, "ch.xhtml", "Chapter", &text);
                assert_drafts_match_text(&text, &drafts);
            }
        }
    }

    /// The invariants every split keeps, whatever the text.
    fn assert_drafts_match_text(text: &str, drafts: &[Draft]) {
        let mut content = String::new();
        for draft in drafts {
            let start = usize::try_from(draft.char_start).expect("offset");
            let end = usize::try_from(draft.char_end).expect("offset");
            assert!(start < end && end <= text.len(), "range inside the text");
            assert!(
                text.is_char_boundary(start) && text.is_char_boundary(end),
                "range on char boundaries"
            );
            assert_eq!(&text[start..end], draft.text);
            assert!(draft.text.len() <= MAX_BYTES, "passage within the limit");
            assert_eq!(draft.text.trim(), draft.text, "passage is trimmed");
            content.extend(draft.text.chars().filter(|ch| !ch.is_whitespace()));
        }
        let expected: String = text.chars().filter(|ch| !ch.is_whitespace()).collect();
        assert_eq!(content, expected, "no text is lost or duplicated");
    }

    /// A tiny deterministic generator: enough to explore byte alignments.
    struct Rng(u64);

    impl Rng {
        fn next(&mut self) -> u64 {
            self.0 = self
                .0
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            self.0 >> 33
        }

        fn below(&mut self, bound: usize) -> usize {
            let bound = u64::try_from(bound).unwrap_or(u64::MAX).max(1);
            usize::try_from(self.next() % bound).unwrap_or(0)
        }
    }
}
