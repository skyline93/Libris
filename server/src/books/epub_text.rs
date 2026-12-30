//! Chapter text extraction for the full-text index.

use std::cell::RefCell;
use std::collections::HashMap;
use std::path::Path;
use std::rc::Rc;

use lol_html::{RewriteStrSettings, element, end_tag, rewrite_str, text};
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
    /// Visible text with whitespace collapsed.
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
/// Block boundaries become spaces so words from adjacent paragraphs do not run
/// together. A document that cannot be parsed yields an empty string.
fn extract_text(html: &str) -> String {
    let out = Rc::new(RefCell::new(String::new()));
    let settings = RewriteStrSettings::new()
        .append_element_content_handler(text!("body", {
            let out = Rc::clone(&out);
            move |chunk| {
                out.borrow_mut().push_str(chunk.as_str());
                Ok(())
            }
        }))
        .append_element_content_handler(element!("br", {
            let out = Rc::clone(&out);
            move |_el| {
                out.borrow_mut().push(' ');
                Ok(())
            }
        }))
        .append_element_content_handler(element!(
            "p, div, li, h1, h2, h3, h4, h5, h6, blockquote, tr, td, th, section, article",
            {
                let out = Rc::clone(&out);
                move |el| {
                    let out = Rc::clone(&out);
                    el.on_end_tag(end_tag!(move |_| {
                        out.borrow_mut().push(' ');
                        Ok(())
                    }))
                }
            }
        ));

    if rewrite_str(html, settings).is_err() {
        return String::new();
    }
    out.borrow()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn separates_paragraphs_and_drops_markup() {
        let html = "<html><body><h1>Title</h1><p>Hello <em>world</em>.</p><p>Bye</p></body></html>";
        assert_eq!(extract_text(html), "Title Hello world. Bye");
    }

    #[test]
    fn keeps_cjk_text_intact() {
        let html = "<body><p>这是第一段。</p><p>第二段。</p></body>";
        assert_eq!(extract_text(html), "这是第一段。 第二段。");
    }

    #[test]
    fn normalizes_hrefs() {
        assert_eq!(normalize("/OEBPS/ch1.xhtml#top"), "OEBPS/ch1.xhtml");
    }
}
