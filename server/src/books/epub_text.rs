//! Chapter text extraction for the full-text index.

use std::collections::HashMap;
use std::path::Path;

use quick_xml::Reader;
use quick_xml::escape::{resolve_html5_entity, resolve_predefined_entity};
use quick_xml::events::Event;
use rbook::Epub;

use crate::error::{AppError, Result};

/// Plain text of one spine section.
#[derive(Debug, Clone)]
pub struct SectionText {
    /// Zero-based position in the spine.
    pub index: usize,
    /// Percent-decoded path of the section, relative to the EPUB root.
    pub href: String,
    /// Label of the matching table-of-contents entry, when there is one.
    pub title: String,
    /// Visible text, one paragraph per block separated by a blank line.
    pub text: String,
}

/// Read every linear spine section and extract its visible text.
///
/// Sections that cannot be read or have no text are skipped; the caller keeps
/// the spine index of whatever is returned.
///
/// # Errors
///
/// Returns a `400` error when the file is not a readable EPUB.
pub fn sections(path: &Path) -> Result<Vec<SectionText>> {
    let epub = Epub::open(path).map_err(|error| {
        AppError::bad_request("invalid_epub", format!("cannot read EPUB: {error}"))
    })?;
    let titles = toc_titles(&epub);

    let mut sections = Vec::with_capacity(epub.spine().len());
    for (index, entry) in epub.spine().iter().enumerate() {
        if !entry.is_linear() {
            continue;
        }
        let Some(item) = entry.manifest_entry() else {
            continue;
        };
        let Ok(html) = item.read_str() else {
            continue;
        };
        let href = normalize(&item.href().decode());
        let text = extract_text(&html);
        if text.is_empty() {
            continue;
        }
        let title = titles.get(&href).cloned().unwrap_or_default();
        sections.push(SectionText {
            index,
            href,
            title,
            text,
        });
    }
    Ok(sections)
}

/// Map normalized section hrefs to the first table-of-contents label pointing at them.
fn toc_titles(epub: &Epub) -> HashMap<String, String> {
    let mut titles = HashMap::new();
    for root in epub.toc() {
        for entry in root.flatten() {
            if let Some(href) = entry.href() {
                let href = normalize(&href.decode());
                titles
                    .entry(href)
                    .or_insert_with(|| entry.label().trim().to_owned());
            }
        }
    }
    titles
}

/// Make hrefs from rbook and from a renderer comparable: book-relative and
/// without a fragment.
fn normalize(href: &str) -> String {
    href.split('#')
        .next()
        .unwrap_or_default()
        .trim_start_matches('/')
        .to_owned()
}

/// Extract the visible text of an XHTML document.
///
/// Block boundaries become line breaks, whitespace inside a block is
/// collapsed, and blocks are joined with a blank line. Paragraphs are the unit
/// passages and citations are built from, so they must survive extraction.
/// A document that cannot be parsed yields the text collected so far.
fn extract_text(html: &str) -> String {
    let mut reader = Reader::from_str(html);
    let mut out = String::with_capacity(html.len() / 2);
    let mut skipped = 0_usize;

    loop {
        match reader.read_event() {
            Ok(Event::Start(event)) => {
                let name = event.name();
                let local = name.local_name();
                let local = local.as_ref();
                if IGNORED.contains(&local) {
                    skipped += 1;
                } else if skipped == 0 && is_breaking(local) {
                    out.push('\n');
                }
            }
            Ok(Event::End(event)) => {
                let name = event.name();
                let local = name.local_name();
                let local = local.as_ref();
                if IGNORED.contains(&local) {
                    skipped = skipped.saturating_sub(1);
                } else if skipped == 0 && is_breaking(local) {
                    out.push('\n');
                }
            }
            Ok(Event::Empty(event)) => {
                let name = event.name();
                if skipped == 0 && is_breaking(name.local_name().as_ref()) {
                    out.push('\n');
                }
            }
            Ok(Event::Text(text)) => {
                if skipped == 0 {
                    out.push_str(text.as_ref());
                }
            }
            Ok(Event::CData(text)) => {
                if skipped == 0 {
                    out.push_str(text.as_ref());
                }
            }
            Ok(Event::GeneralRef(reference)) => {
                if skipped == 0 {
                    push_reference(&reference, &mut out);
                }
            }
            Ok(Event::Eof) | Err(_) => break,
            Ok(_) => {}
        }
    }

    out.split('\n')
        .map(|block| block.split_whitespace().collect::<Vec<_>>().join(" "))
        .filter(|block| !block.is_empty())
        .collect::<Vec<_>>()
        .join("\n\n")
}

/// Elements whose contents are markup or metadata, not prose.
const IGNORED: [&str; 3] = ["head", "script", "style"];

/// Elements that end a run of words.
const BREAKING: [&str; 17] = [
    "p",
    "div",
    "br",
    "li",
    "h1",
    "h2",
    "h3",
    "h4",
    "h5",
    "h6",
    "blockquote",
    "tr",
    "td",
    "th",
    "section",
    "article",
    "pre",
];

fn is_breaking(local: &str) -> bool {
    BREAKING.contains(&local)
}

/// Append the replacement of a character or entity reference.
fn push_reference(reference: &quick_xml::events::BytesRef<'_>, out: &mut String) {
    if let Ok(Some(ch)) = reference.resolve_char_ref() {
        out.push(ch);
        return;
    }
    let name = reference.as_ref();
    if let Some(replacement) = resolve_predefined_entity(name) {
        out.push_str(replacement);
    } else if let Some(replacement) = resolve_html5_entity(name) {
        out.push_str(replacement);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn separates_paragraphs_and_drops_markup() {
        let html = "<html><body><h1>Title</h1><p>Hello <em>world</em>.</p><p>Bye</p></body></html>";
        assert_eq!(extract_text(html), "Title\n\nHello world.\n\nBye");
    }

    #[test]
    fn keeps_cjk_text_intact() {
        let html = "<body><p>这是第一段。</p><p>第二段。</p></body>";
        assert_eq!(extract_text(html), "这是第一段。\n\n第二段。");
    }

    #[test]
    fn decodes_entities_and_skips_metadata() {
        let html = "<html><head><title>Ignore me</title></head><body>\
                    <p>Tom &amp; Jerry&#39;s</p>\
                    <script>var secret = 1;</script><style>.a {}</style>\
                    <p>tail</p></body></html>";
        assert_eq!(extract_text(html), "Tom & Jerry's\n\ntail");
    }

    #[test]
    fn normalizes_hrefs() {
        assert_eq!(normalize("/OEBPS/ch1.xhtml#top"), "OEBPS/ch1.xhtml");
    }
}
