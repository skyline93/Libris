//! Loading an evaluation book into a throwaway server state.

use std::path::{Path, PathBuf};

use libris_server::books::epub_text::{self, SectionText};
use libris_server::books::import;
use libris_server::config::Config;
use libris_server::state::AppState;
use tempfile::TempDir;

/// One evaluation book, imported and indexed.
pub struct Fixture {
    /// Name used in question sets, the file stem of the EPUB.
    pub name: String,
    /// Id the import assigned to the book.
    pub book_id: String,
    /// Section text in spine order, indexed by section index.
    pub sections: Vec<SectionText>,
    /// Live state; kept so the temporary directory outlives it.
    pub state: AppState,
    _dir: TempDir,
}

impl Fixture {
    /// Number of sections in the book.
    #[must_use]
    pub fn section_count(&self) -> i64 {
        i64::try_from(self.sections.len()).unwrap_or(0)
    }

    /// Text of one section, or an empty string when out of range.
    #[must_use]
    pub fn section_text(&self, section: i64) -> &str {
        usize::try_from(section)
            .ok()
            .and_then(|index| self.sections.get(index))
            .map_or("", |section| section.text.as_str())
    }
}

/// Directory holding the committed books.
#[must_use]
pub fn fixtures_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("reading/fixtures")
}

/// Import a book by name and return it with its section text.
///
/// # Errors
///
/// Returns a message when the file is missing, cannot be imported, or its
/// sections cannot be read.
pub async fn load(name: &str) -> Result<Fixture, String> {
    let path = fixtures_dir().join(format!("{name}.epub"));
    let bytes = std::fs::read(&path).map_err(|error| format!("{}: {error}", path.display()))?;
    let sections = epub_text::sections(&path).map_err(|error| error.to_string())?;

    let dir = TempDir::new().map_err(|error| error.to_string())?;
    let config = Config {
        data_dir: dir.path().to_path_buf(),
        bind: "127.0.0.1:0".parse().map_err(|error| format!("{error}"))?,
        web_dir: dir.path().join("web"),
        max_upload_mb: 32,
        canonical_origin: None,
        features_ai: false,
        llm: None,
    };
    let state = AppState::new(config).map_err(|error| error.to_string())?;
    let imported = import::import_bytes(&state, bytes, name.to_owned())
        .await
        .map_err(|error| error.to_string())?;

    Ok(Fixture {
        name: name.to_owned(),
        book_id: imported.book.id,
        sections,
        state,
        _dir: dir,
    })
}
