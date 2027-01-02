//! Resolving the passage a reader selected.

use super::answer::Selection;
use super::citation;
use super::fusion::Fused;
use crate::assistant::grounded::CONTEXT_LIMIT;
use crate::books::passages;
use crate::error::Result;

/// Find the passage a selection was made in.
///
/// Passages of the named section are preferred; otherwise the first passage of
/// the book that contains the text is used, so a reader who jumped ahead is
/// still understood.
///
/// # Errors
///
/// Returns an error when the passages cannot be read.
pub fn resolve_selection(
    conn: &rusqlite::Connection,
    book_id: &str,
    selection: &Selection,
) -> Result<Option<passages::Passage>> {
    let needle = selection.text.trim();
    if needle.is_empty() {
        return Ok(None);
    }
    let wanted = selection
        .section_href
        .as_deref()
        .map(normalize_href)
        .filter(|href| !href.is_empty());
    let mut stmt = conn.prepare(
        "SELECT id, book_id, section_index, section_href, section_title, seq,
                char_start, char_end, text
         FROM passages WHERE book_id = ?1 ORDER BY section_index, seq",
    )?;
    let rows = stmt.query_map([book_id], passages::map_passage)?;
    let mut fallback = None;
    for row in rows {
        let passage = row?;
        if !citation::contains_folded(&passage.text, needle) {
            continue;
        }
        if wanted
            .as_deref()
            .is_some_and(|href| same_section(&passage.section_href, href))
        {
            return Ok(Some(passage));
        }
        if fallback.is_none() {
            fallback = Some(passage);
        }
    }
    Ok(fallback)
}

/// Book-relative path without a fragment, the form passages are stored in.
fn normalize_href(href: &str) -> String {
    href.split('#')
        .next()
        .unwrap_or_default()
        .trim_start_matches('/')
        .to_owned()
}

/// Whether a stored section path names the requested one. A table-of-contents
/// href may be relative to the package directory, so a suffix counts.
fn same_section(stored: &str, wanted: &str) -> bool {
    stored == wanted || stored.ends_with(&format!("/{wanted}"))
}

/// Put the selected passage first and keep the rest of the fused order.
#[must_use]
pub fn pin(fused: Vec<Fused>, selected: Option<&passages::Passage>) -> Vec<Fused> {
    let Some(selected) = selected else {
        return fused;
    };
    let mut context = vec![Fused {
        passage: selected.clone(),
        score: 1.0,
        keyword_rank: None,
        vector_rank: None,
    }];
    context.extend(
        fused
            .into_iter()
            .filter(|hit| hit.passage.id != selected.id)
            .take(CONTEXT_LIMIT.saturating_sub(1)),
    );
    context
}
