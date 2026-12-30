//! Export a book's annotations as Markdown or JSON.

use std::collections::HashMap;
use std::fmt::Write as _;

use serde::Serialize;

use crate::books::annotations::Annotation;
use crate::books::epub_meta::TocItem;
use crate::books::repo::BookDetail;
use crate::error::{AppError, Result};

/// Export format chosen by the client.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    /// Markdown grouped by chapter, with stable block ids.
    Markdown,
    /// The raw annotation rows as JSON.
    Json,
}

impl Format {
    /// Parse the `format` query value.
    ///
    /// # Errors
    ///
    /// Returns a `400` for an unknown format.
    pub fn parse(raw: &str) -> Result<Self> {
        match raw {
            "markdown" | "md" => Ok(Self::Markdown),
            "json" => Ok(Self::Json),
            other => Err(AppError::bad_request(
                "invalid_format",
                format!("unknown format {other}"),
            )),
        }
    }
}

#[derive(Serialize)]
struct JsonExport<'a> {
    book: &'a BookDetail,
    annotations: &'a [Annotation],
}

/// Render the export body and its content type.
#[must_use]
pub fn render(
    book: &BookDetail,
    annotations: &[Annotation],
    format: Format,
) -> (String, &'static str) {
    match format {
        Format::Markdown => (markdown(book, annotations), "text/markdown; charset=utf-8"),
        Format::Json => {
            let body = serde_json::to_string_pretty(&JsonExport { book, annotations })
                .unwrap_or_else(|_| "{}".to_owned());
            (body, "application/json")
        }
    }
}

fn markdown(book: &BookDetail, annotations: &[Annotation]) -> String {
    let titles = chapter_titles(&book.toc);
    let mut out = String::new();
    let authors = book.summary.authors.join(", ");

    out.push_str("---\n");
    let _ = writeln!(out, "libris_book_id: {}", book.summary.id);
    let _ = writeln!(out, "title: {}", yaml_scalar(&book.summary.title));
    let _ = writeln!(out, "authors: [{}]", yaml_scalar(&authors));
    let _ = writeln!(out, "status: {}", book.summary.status);
    out.push_str("tags: [libris, reading]\n");
    out.push_str("---\n\n");
    let _ = writeln!(out, "# {}\n", book.summary.title);

    let mut current: Option<String> = None;
    for annotation in annotations {
        let chapter = annotation
            .section_href
            .as_deref()
            .and_then(|href| titles.get(href).cloned());
        if chapter != current {
            if let Some(title) = &chapter {
                let _ = writeln!(out, "## {title}\n");
            } else if current.is_some() {
                out.push_str("## Other\n\n");
            }
            current = chapter;
        }

        if annotation.kind == "bookmark" {
            let _ = writeln!(out, "- Bookmark · p.{:.0}%", annotation.fraction * 100.0);
            continue;
        }
        let text = annotation.text.trim();
        let _ = writeln!(out, "> {text} ^libris-{}\n", annotation.id);
        if let Some(note) = annotation
            .note
            .as_deref()
            .map(str::trim)
            .filter(|n| !n.is_empty())
        {
            let _ = writeln!(out, "{note}\n");
        }
    }

    out
}

fn chapter_titles(toc: &[TocItem]) -> HashMap<String, String> {
    let mut map = HashMap::new();
    for item in toc {
        if let Some(href) = &item.href {
            map.entry(normalize_href(href))
                .or_insert_with(|| item.label.clone());
        }
    }
    map
}

fn normalize_href(href: &str) -> String {
    href.rsplit('/').next().unwrap_or(href).to_owned()
}

fn yaml_scalar(value: &str) -> String {
    let escaped = value.replace('"', "\\\"");
    format!("\"{escaped}\"")
}
