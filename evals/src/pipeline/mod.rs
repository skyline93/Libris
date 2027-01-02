//! The extraction baseline: what the model actually pulls out of a book.
//!
//! The question sets measure the answers; this measures the knowledge layer
//! under them: the entities and relations the model finds, the beats it
//! writes and the summaries it gives, all against what a careful reader of
//! the same book would say.

mod gold;

use std::collections::{BTreeMap, HashMap};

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

/// Whether a quote appears in the book, whitespace folded.
fn quoted(book_text: &str, quote: &str) -> bool {
    let fold = |text: &str| text.split_whitespace().collect::<Vec<_>>().join(" ");
    fold(book_text).contains(&fold(quote))
}

/// Measure what the model found against what the book holds.
fn grade(
    index: &Index,
    batch: &GraphBatch,
    chapters: &BTreeMap<i64, ChapterMap>,
    book_text: &str,
) -> Vec<Metric> {
    let mapped = map_entities(index, batch);
    let mut metrics = entity_metrics(index, batch, gold_entities_found(index, batch));
    metrics.extend(relation_metrics(index, batch, &mapped, book_text));
    metrics.extend(story_metrics(index, chapters));
    metrics
}

/// The gold entity every extracted entity names.
fn map_entities(index: &Index, batch: &GraphBatch) -> HashMap<String, usize> {
    let mut mapped = HashMap::new();
    for entity in &batch.entities {
        if let Some(gold) = index.entity_of(entity) {
            mapped.insert(entity.id.clone(), gold);
        }
    }
    mapped
}

/// The gold entities the model named.
fn gold_entities_found(index: &Index, batch: &GraphBatch) -> usize {
    let mut found = std::collections::BTreeSet::new();
    for entity in &batch.entities {
        if let Some(gold) = index.entity_of(entity) {
            found.insert(gold);
        }
    }
    found.len()
}

/// What the model found of the entities the book names.
fn entity_metrics(index: &Index, batch: &GraphBatch, found: usize) -> Vec<Metric> {
    let gold = index.gold().entities.len();
    let named = map_entities(index, batch).len();
    vec![
        Metric {
            name: "entity_recall",
            value: ratio(found, gold),
            detail: format!("{found} of {gold} entities named"),
        },
        Metric {
            name: "entity_precision",
            value: ratio(named, batch.entities.len()),
            detail: format!(
                "{named} of {} entities name one of them",
                batch.entities.len()
            ),
        },
    ]
}

/// What the model found of the relations the book states.
fn relation_metrics(
    index: &Index,
    batch: &GraphBatch,
    mapped: &HashMap<String, usize>,
    book_text: &str,
) -> Vec<Metric> {
    let gold = index.gold().relations.len();
    let mut matched = 0;
    let mut with_predicate = 0;
    let mut supported = 0;
    for edge in &batch.edges {
        if quoted(book_text, &edge.quote) {
            supported += 1;
        }
        if let Some(found) = index.relation_of(edge, mapped) {
            matched += 1;
            if index
                .relation(found)
                .predicates
                .iter()
                .any(|predicate| predicate == edge.predicate.as_str())
            {
                with_predicate += 1;
            }
        }
    }
    vec![
        Metric {
            name: "relation_recall",
            value: ratio(matched, gold),
            detail: format!("{matched} of {gold} relations found"),
        },
        Metric {
            name: "relation_in_gold",
            value: ratio(matched, batch.edges.len()),
            detail: format!(
                "{matched} of {} relations the gold lists",
                batch.edges.len()
            ),
        },
        Metric {
            name: "predicate_accuracy",
            value: ratio(with_predicate, matched),
            detail: format!(
                "{with_predicate} of {matched} relations use a predicate the text supports"
            ),
        },
        Metric {
            name: "relation_support",
            value: ratio(supported, batch.edges.len()),
            detail: format!(
                "{supported} of {} relations quote the book",
                batch.edges.len()
            ),
        },
    ]
}

/// What the model found of the events and summaries of the book.
fn story_metrics(index: &Index, chapters: &BTreeMap<i64, ChapterMap>) -> Vec<Metric> {
    let beats = batch_beats(chapters);
    let covered_beats = index
        .gold()
        .beats
        .iter()
        .filter(|beat| {
            beats
                .iter()
                .filter(|(section, _)| *section == beat.section)
                .any(|(_, text)| {
                    beat.phrases
                        .iter()
                        .any(|phrase| gold::Index::mentions(text, phrase))
                })
        })
        .count();
    let covered_summaries = index
        .gold()
        .summaries
        .iter()
        .filter(|summary| {
            chapters.get(&summary.section).is_some_and(|chapter| {
                summary
                    .phrases
                    .iter()
                    .any(|phrase| gold::Index::mentions(&chapter.summary, phrase))
            })
        })
        .count();
    vec![
        Metric {
            name: "beats_coverage",
            value: ratio(covered_beats, index.gold().beats.len()),
            detail: format!(
                "{covered_beats} of {} events found",
                index.gold().beats.len()
            ),
        },
        Metric {
            name: "summary_coverage",
            value: ratio(covered_summaries, index.gold().summaries.len()),
            detail: format!(
                "{covered_summaries} of {} chapter summaries say what happens",
                index.gold().summaries.len()
            ),
        },
    ]
}

/// The beats of every chapter, in reading order.
fn batch_beats(chapters: &BTreeMap<i64, ChapterMap>) -> Vec<(i64, String)> {
    chapters
        .iter()
        .flat_map(|(section, chapter)| {
            chapter
                .beats
                .iter()
                .map(move |beat| (*section, beat.text.clone()))
                .collect::<Vec<_>>()
        })
        .collect()
}

/// A share of a whole, as a number between 0 and 1.
fn ratio(part: usize, whole: usize) -> f64 {
    if whole == 0 {
        return 1.0;
    }
    #[allow(clippy::cast_precision_loss)]
    {
        part as f64 / whole as f64
    }
}
