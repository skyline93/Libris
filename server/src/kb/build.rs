//! Building one book's knowledge layer and switching to it.
//!
//! The build is synchronous and one book at a time: embed every passage,
//! extract each passage once, resolve names, write a new snapshot version,
//! seal it and activate it. Nothing is pointed at until the snapshot is
//! complete, so a failed build leaves the previous version serving readers.

use std::collections::HashMap;

use serde::Serialize;

use super::extract::{self, Extracted};
use super::resolve::Resolver;
use super::similarity;
use super::{jobs, resolve};
use crate::books::passages::{self, Passage};
use crate::error::{AppError, Result};
use crate::state::AppState;
use crate::store::model::{Entity, GraphBatch, VectorKind, VectorRow};
use crate::store::snapshot::{Manifest, SnapshotStore};

/// Passages embedded or extracted per batch before writing.
const BATCH: usize = 16;

/// How much of the book to process.
#[derive(Debug, Clone, Default)]
pub struct BuildOptions {
    /// Stop after this many passages; `None` means the whole book.
    pub limit: Option<usize>,
    /// Rebuild even when a finished version exists.
    pub force: bool,
}

/// What a build did.
#[derive(Debug, Clone, Default, Serialize)]
pub struct BuildReport {
    /// Version the build produced.
    pub version: i64,
    /// Passages considered.
    pub passages: usize,
    /// Passages extracted in this run; the rest were already done.
    pub extracted: usize,
    /// Passages whose extraction failed twice.
    pub failed: usize,
    /// Entities in the snapshot.
    pub entities: usize,
    /// Relations in the snapshot.
    pub edges: usize,
    /// Mentions in the snapshot.
    pub mentions: usize,
    /// Passage vectors.
    pub passage_vectors: usize,
    /// Entity vectors.
    pub entity_vectors: usize,
    /// Extraction candidates dropped by quote validation.
    pub dropped_candidates: usize,
    /// Whether the snapshot was activated.
    pub activated: bool,
    /// Entities merged by embedding similarity.
    pub merged_similar: usize,
    /// Boundary questions asked during resolution.
    pub boundary_asked: usize,
}

/// An estimate of what a build would do, before spending anything.
#[derive(Debug, Clone, Serialize)]
pub struct Estimate {
    /// Passages that would be extracted.
    pub passages: usize,
    /// Model calls: one extraction per passage, plus embedding batches.
    pub extraction_calls: usize,
    /// Embedding calls.
    pub embedding_calls: usize,
    /// Rough input tokens for extraction, from character counts.
    pub extraction_tokens: u64,
}

/// Estimate a build for one book.
///
/// # Errors
///
/// Returns an error when the book's passages cannot be read.
pub fn estimate(state: &AppState, book: &str) -> Result<Estimate> {
    let conn = state.db.conn()?;
    ensure_book(&conn, book)?;
    let passages = all_passages(&conn, book)?;
    let chars: usize = passages.iter().map(|passage| passage.text.len()).sum();
    let extraction_tokens = u64::try_from(chars / 3).unwrap_or(u64::MAX);
    Ok(Estimate {
        passages: passages.len(),
        extraction_calls: passages.len(),
        // One batch of passages plus one batch of entity names.
        embedding_calls: passages.len().div_ceil(BATCH) + 1,
        extraction_tokens,
    })
}

/// Build and activate a new version of a book's knowledge layer.
///
/// # Errors
///
/// Returns `503` when no model is configured, `404` for an unknown book, or an
/// error when a snapshot cannot be written. A passage whose extraction fails
/// twice is recorded and skipped; if no entity survives, the build fails and
/// the previous version stays active.
pub async fn build(state: &AppState, book: &str, options: &BuildOptions) -> Result<BuildReport> {
    if state.llm.is_none() {
        return Err(AppError::from(crate::llm::LlmError::NotConfigured));
    }
    let store = SnapshotStore::new(&state.config.data_dir, state.db.clone());
    let (all, text_version) = {
        let conn = state.db.conn()?;
        ensure_book(&conn, book)?;
        (all_passages(&conn, book)?, text_version(&conn, book)?)
    };
    let passages = all
        .iter()
        .take(options.limit.unwrap_or(usize::MAX))
        .cloned()
        .collect::<Vec<_>>();
    if passages.is_empty() {
        return Err(AppError::conflict("empty_book", "the book has no passages"));
    }

    let version = store.begin(book)?;
    let mut report = BuildReport {
        version: version.0,
        passages: passages.len(),
        ..BuildReport::default()
    };

    let (extracted, extracted_count, failed) =
        extract_passages(state, book, version, &passages, options).await?;
    report.extracted = extracted_count;
    report.failed = failed;
    report.dropped_candidates = extracted.iter().map(|(_, found)| found.dropped).sum();

    let (resolver, resolution) = resolve_entities(state, book, &extracted).await?;
    let batch = collect(book, &extracted, &resolver);
    report.merged_similar = resolution.merged;
    report.boundary_asked = resolution.asked;
    if batch.entities.is_empty() {
        return Err(AppError::conflict(
            "empty_extraction",
            "no entity survived quote validation; the previous version stays active",
        ));
    }

    let (passage_rows, entity_rows) = embed(state, &passages, &batch).await?;
    let mut rows = passage_rows;
    rows.extend(entity_rows);

    let graph = store.open_graph(book, version)?;
    graph.write(&batch)?;
    let vectors = store.open_vectors(book, version)?;
    let model = state
        .llm
        .as_ref()
        .map_or_else(String::new, |llm| llm.embedding_model().to_owned());
    vectors.write(&model, &rows)?;

    let manifest = Manifest::describe(book, version, text_version, &batch, &model, &rows);
    store.seal(&manifest)?;
    store.activate(book, version)?;

    report.entities = batch.entities.len();
    report.edges = batch.edges.len();
    report.mentions = batch.mentions.len();
    report.passage_vectors = manifest.passage_vectors;
    report.entity_vectors = manifest.entity_vectors;
    report.activated = true;
    tracing::info!(
        book,
        version = version.0,
        entities = report.entities,
        edges = report.edges,
        "knowledge layer built"
    );
    Ok(report)
}

/// Extract every passage once for this version.
///
/// Returns the validated extractions, how many ran in this run and how many
/// failed. Finished units are skipped, so an interrupted build resumes.
async fn extract_passages(
    state: &AppState,
    book: &str,
    version: crate::store::model::KbVersion,
    passages: &[Passage],
    options: &BuildOptions,
) -> Result<(Vec<(Passage, Extracted)>, usize, usize)> {
    let mut extracted = Vec::with_capacity(passages.len());
    let mut done = 0;
    let mut failed = 0;
    for passage in passages {
        if !options.force {
            let conn = state.db.conn()?;
            if jobs::done(&conn, book, jobs::EXTRACT, &passage.id, version)? {
                continue;
            }
        }
        {
            let conn = state.db.conn()?;
            jobs::begin(&conn, book, jobs::EXTRACT, &passage.id, version)?;
        }
        match extract::extract(state, passage).await {
            Ok(Some(found)) => {
                let conn = state.db.conn()?;
                jobs::finish(&conn, book, jobs::EXTRACT, &passage.id, version)?;
                done += 1;
                extracted.push((passage.clone(), found));
            }
            Ok(None) => {
                let conn = state.db.conn()?;
                jobs::fail(&conn, book, jobs::EXTRACT, &passage.id, version, "bad_json")?;
                failed += 1;
            }
            Err(error) => {
                let conn = state.db.conn()?;
                jobs::fail(
                    &conn,
                    book,
                    jobs::EXTRACT,
                    &passage.id,
                    version,
                    &error.to_string(),
                )?;
                return Err(error);
            }
        }
    }
    Ok((extracted, done, failed))
}

/// Run the exact pass, embed every name and merge what the classifier agrees on.
///
/// Returns the resolver the recording step must use and what the merge did.
async fn resolve_entities(
    state: &AppState,
    book: &str,
    extracted: &[(Passage, Extracted)],
) -> Result<(Resolver, similarity::Resolution)> {
    // A name first seen without aliases can gain them later; resolve the union
    // so the first id wins consistently.
    let mut aliases: HashMap<String, Vec<String>> = HashMap::new();
    let mut order = Vec::new();
    for (_, found) in extracted {
        for entity in &found.entities {
            let key = resolve::key(&entity.name);
            if !aliases.contains_key(&key) {
                order.push(entity.name.clone());
            }
            aliases
                .entry(key)
                .or_default()
                .extend(entity.aliases.iter().cloned());
        }
    }
    let mut resolver = Resolver::default();
    for name in &order {
        let key = resolve::key(name);
        resolver.resolve(name, aliases.get(&key).map_or(&[], Vec::as_slice));
    }

    let llm = state
        .llm
        .as_ref()
        .ok_or_else(|| AppError::from(crate::llm::LlmError::NotConfigured))?;
    let mut embedded = Vec::with_capacity(order.len());
    for chunk in order.chunks(BATCH) {
        let result = llm.embed(chunk).await.map_err(AppError::from)?;
        for (name, vector) in chunk.iter().zip(result.vectors) {
            embedded.push((name.clone(), vector));
        }
    }
    let groups = {
        let conn = state.db.conn()?;
        similarity::groups(&conn, book, &embedded, &resolver)
    };
    let resolution = similarity::merge(state, &mut resolver, &groups).await?;
    Ok((resolver, resolution))
}

/// Turn extractions into records using the resolver's ids.
fn collect(book: &str, extracted: &[(Passage, Extracted)], resolver: &Resolver) -> GraphBatch {
    let mut entities: HashMap<String, Entity> = HashMap::new();
    let mut mentions = Vec::new();
    let mut edges = Vec::new();
    for (passage, found) in extracted {
        let (found_entities, found_mentions, found_edges) =
            extract::records(book, passage, found, |name| {
                resolver
                    .id_of(name)
                    .cloned()
                    .unwrap_or_else(|| resolve::slug(name))
            });
        for entity in found_entities {
            entities.entry(entity.id.clone()).or_insert(entity);
        }
        mentions.extend(found_mentions);
        edges.extend(found_edges);
    }
    let mut entities = entities.into_values().collect::<Vec<_>>();
    entities.sort_by(|left, right| left.id.cmp(&right.id));
    mentions.sort_by(|left, right| {
        (left.section_index, &left.passage_id, &left.entity_id).cmp(&(
            right.section_index,
            &right.passage_id,
            &right.entity_id,
        ))
    });
    edges.sort_by(|left, right| {
        (
            left.section_index,
            &left.passage_id,
            &left.from,
            &left.to,
            left.predicate.as_str(),
        )
            .cmp(&(
                right.section_index,
                &right.passage_id,
                &right.from,
                &right.to,
                right.predicate.as_str(),
            ))
    });
    GraphBatch {
        entities,
        mentions,
        edges,
    }
}

/// Vectors for every passage and every entity.
async fn embed(
    state: &AppState,
    passages: &[Passage],
    batch: &GraphBatch,
) -> Result<(Vec<VectorRow>, Vec<VectorRow>)> {
    let Some(llm) = state.llm.as_ref() else {
        return Err(AppError::from(crate::llm::LlmError::NotConfigured));
    };
    let mut passage_rows = Vec::with_capacity(passages.len());
    for chunk in passages.chunks(BATCH) {
        let texts = chunk
            .iter()
            .map(|passage| passage.text.clone())
            .collect::<Vec<_>>();
        let embedded = llm.embed(&texts).await.map_err(AppError::from)?;
        for (passage, vector) in chunk.iter().zip(embedded.vectors) {
            passage_rows.push(VectorRow {
                id: passage.id.clone(),
                kind: VectorKind::Passage,
                book_id: passage.book_id.clone(),
                section_index: passage.section_index,
                seq: passage.seq,
                vector,
                entity_ids: batch
                    .mentions
                    .iter()
                    .filter(|mention| mention.passage_id == passage.id)
                    .map(|mention| mention.entity_id.clone())
                    .collect(),
            });
        }
    }

    let mut entity_rows = Vec::with_capacity(batch.entities.len());
    for chunk in batch.entities.chunks(BATCH) {
        let texts = chunk
            .iter()
            .map(|entity| {
                if entity.aliases.is_empty() {
                    entity.name.clone()
                } else {
                    format!("{} ({})", entity.name, entity.aliases.join(", "))
                }
            })
            .collect::<Vec<_>>();
        let embedded = llm.embed(&texts).await.map_err(AppError::from)?;
        for (entity, vector) in chunk.iter().zip(embedded.vectors) {
            entity_rows.push(VectorRow {
                id: entity.id.clone(),
                kind: VectorKind::Entity,
                book_id: entity.book_id.clone(),
                section_index: 0,
                seq: 0,
                vector,
                entity_ids: vec![entity.id.clone()],
            });
        }
    }
    Ok((passage_rows, entity_rows))
}

fn all_passages(conn: &rusqlite::Connection, book: &str) -> Result<Vec<Passage>> {
    let mut stmt = conn.prepare(
        "SELECT id, book_id, section_index, section_href, section_title, seq,
                char_start, char_end, text
         FROM passages WHERE book_id = ?1 ORDER BY section_index, seq",
    )?;
    let rows = stmt.query_map([book], passages::map_passage)?;
    Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
}

fn text_version(conn: &rusqlite::Connection, book: &str) -> Result<i64> {
    Ok(passages::text_version(conn, book)?.unwrap_or(0))
}

fn ensure_book(conn: &rusqlite::Connection, book: &str) -> Result<()> {
    let found = crate::books::repo::get(conn, book)?;
    if found.is_none() {
        return Err(AppError::not_found("book not found"));
    }
    Ok(())
}
