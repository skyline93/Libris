//! The extraction baseline: what the model actually pulls out of a book.
//!
//! The question sets measure the answers; this measures the knowledge layer
//! under them: the entities and relations the model finds, the beats it
//! writes and the summaries it gives, all against what a careful reader of
//! the same book would say.

mod gold;
mod measure;

use std::collections::BTreeMap;

use libris_server::db::Db;
use libris_server::kb::storymap::{self, ChapterMap};
use libris_server::store::model::{GraphBatch, KbVersion};

use crate::client::Client;
use crate::endpoint::Endpoint;
use crate::fixture::fixtures_dir;
use crate::report::RunDir;
use crate::run::Source;
use crate::server;

use gold::{Gold, Index};
use measure::grade;

/// What to run.
pub struct Options {
    /// Upstream the models are asked at.
    pub upstream: String,
    /// Chat model the upstream is asked for.
    pub chat_model: Option<String>,
    /// Embedding model the upstream is asked for.
    pub embed_model: Option<String>,
    /// Directory name under `reading/runs`.
    pub label: String,
}

/// One measurement of the baseline.
pub struct Metric {
    /// What was measured.
    pub name: &'static str,
    /// The value, between 0 and 1.
    pub value: f64,
    /// What the value counts.
    pub detail: String,
}

/// Read the gold of a book.
///
/// # Errors
///
/// Returns a message when the gold file cannot be read.
pub fn read_gold(book: &str) -> Result<Gold, String> {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("reading/gold")
        .join(format!("relations-{book}.json"));
    let text =
        std::fs::read_to_string(&path).map_err(|error| format!("{}: {error}", path.display()))?;
    serde_json::from_str(&text).map_err(|error| format!("{}: {error}", path.display()))
}

/// Build the knowledge layer of the fixture book and measure it.
///
/// # Errors
///
/// Returns a message when the pipeline fails or the snapshot cannot be read.
pub async fn run(options: &Options) -> Result<(), String> {
    let book = "eval-story";
    let gold = read_gold(book)?;
    let index = Index::new(gold);
    let binary = server::find_binary()
        .ok_or_else(|| "no libris-server binary; build it or set LIBRIS_SERVER_BIN".to_owned())?;
    let endpoint = Endpoint::start(
        &Source::Live(options.upstream.clone()),
        options.chat_model.clone(),
        options.embed_model.clone(),
    )
    .await?;
    let (chat_model, embed_model) = endpoint.server_models();
    let managed = server::spawn(
        &binary,
        &endpoint.llm_base,
        crate::run::SECRET,
        chat_model,
        embed_model,
    )
    .await?;

    let bytes = std::fs::read(fixtures_dir().join(format!("{book}.epub")))
        .map_err(|error| error.to_string())?;
    let client = Client::new(&managed.base);
    let cookie = client.login(crate::run::SECRET).await?;
    let token = client.create_token(&cookie).await?;
    let client = client.with_token(&token);
    let book_id = client.ensure_book(bytes).await?;
    server::build_knowledge(&binary, &managed.base, &token, &book_id).await?;

    let fixture = crate::fixture::load(book).await?;
    let text = fixture
        .sections
        .iter()
        .map(|section| section.text.as_str())
        .collect::<Vec<_>>()
        .join("\n");
    let (batch, chapters) = read_snapshot(managed.data_dir(), &book_id)?;
    let metrics = grade(&index, &batch, &chapters, &text);

    let dir = RunDir::create(&options.label)?;
    let report = metrics
        .iter()
        .map(|metric| {
            serde_json::json!({
                "name": metric.name,
                "value": metric.value,
                "detail": metric.detail,
            })
        })
        .collect::<Vec<_>>();
    let json = serde_json::to_string_pretty(&report).map_err(|error| error.to_string())?;
    std::fs::write(dir.path().join("pipeline.json"), json)
        .map_err(|error| format!("pipeline.json: {error}"))?;
    // What the model found, so a reader can judge the numbers.
    let found = serde_json::to_string_pretty(&batch).map_err(|error| error.to_string())?;
    std::fs::write(dir.path().join("graph.json"), found)
        .map_err(|error| format!("graph.json: {error}"))?;
    let maps = serde_json::to_string_pretty(&chapters).map_err(|error| error.to_string())?;
    std::fs::write(dir.path().join("chapters.json"), maps)
        .map_err(|error| format!("chapters.json: {error}"))?;
    let markdown = metrics
        .iter()
        .map(|metric| {
            format!(
                "- {} = {:.3} ({})",
                metric.name, metric.value, metric.detail
            )
        })
        .collect::<Vec<_>>()
        .join("\n");
    std::fs::write(
        dir.path().join("pipeline.md"),
        format!("# Extraction baseline: {book}\n\n{markdown}\n"),
    )
    .map_err(|error| format!("pipeline.md: {error}"))?;
    for metric in &metrics {
        println!(
            "  {} = {:.3} ({})",
            metric.name, metric.value, metric.detail
        );
    }
    println!("wrote {}", dir.path().display());
    Ok(())
}

/// Read the snapshot the pipeline built: its graph, its chapter maps and the
/// text of the book.
fn read_snapshot(
    data_dir: &std::path::Path,
    book: &str,
) -> Result<(GraphBatch, BTreeMap<i64, ChapterMap>), String> {
    let db = Db::open(&data_dir.join("libris.db")).map_err(|error| error.to_string())?;
    let conn = db.conn().map_err(|error| error.to_string())?;
    let version: i64 = conn
        .query_row(
            "SELECT kb_version FROM books WHERE id = ?1",
            [book],
            |row| row.get(0),
        )
        .map_err(|error| error.to_string())?;
    if version == 0 {
        return Err("the pipeline built no knowledge layer".to_owned());
    }
    let path = data_dir
        .join("kb")
        .join(book)
        .join(version.to_string())
        .join("graph.json");
    let stored =
        std::fs::read_to_string(&path).map_err(|error| format!("{}: {error}", path.display()))?;
    let batch: GraphBatch =
        serde_json::from_str(&stored).map_err(|error| format!("{}: {error}", path.display()))?;
    let chapters = storymap::all_chapters(&conn, book, KbVersion(version))
        .map_err(|error| error.to_string())?;
    Ok((batch, chapters))
}
