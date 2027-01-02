//! The book's map: chapter beats, chapter summaries and entity cards.
//!
//! These are derived text, not evidence. Every bullet carries a passage id and
//! a verbatim quote, checked here against the stored passage, and every read
//! filters on the reader's scope before anything reaches a prompt.

use std::collections::{BTreeMap, HashMap};

use rusqlite::params;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::assistant::citation;
use crate::books::passages::{self, Passage};
use crate::error::{AppError, Result};
use crate::llm::{GenerateRequest, Message, ModelRole};
use crate::state::{AppState, now_ms};
use crate::store::model::KbVersion;
use crate::store::scope::Scope;
use crate::store::snapshot::SnapshotStore;

/// Most beats kept per chapter.
const MAX_BEATS: usize = 12;
/// Most entities given a card.
const MAX_CARDS: usize = 24;
/// Passages of a chapter shown in the chapter prompt.
const CHAPTER_CONTEXT_CHARS: usize = 8_000;

/// One event in a chapter.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Beat {
    /// What happened, one sentence.
    pub text: String,
    /// Passage the event is stated in.
    pub passage_id: String,
    /// Spine position of that passage.
    pub section_index: i64,
    /// Verbatim quote.
    pub quote: String,
}

/// A chapter's map.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ChapterMap {
    /// Events, in reading order.
    pub beats: Vec<Beat>,
    /// Two to four sentences.
    pub summary: String,
    /// Model that produced it.
    #[serde(default)]
    pub model: String,
}

/// One bullet of an entity card.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CardBullet {
    /// What the book says about the entity.
    pub text: String,
    /// Passage that says it.
    pub passage_id: String,
    /// Spine position.
    pub section_index: i64,
    /// Verbatim quote.
    pub quote: String,
}

/// What the book says about one entity.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct EntityCardText {
    /// Bullets, in reading order.
    pub bullets: Vec<CardBullet>,
    /// Model that produced it.
    #[serde(default)]
    pub model: String,
}

/// What generation produced.
#[derive(Debug, Clone, Default, Serialize)]
pub struct MapReport {
    /// Chapters with a summary.
    pub summaries: usize,
    /// Beats kept.
    pub beats: usize,
    /// Entity cards written.
    pub cards: usize,
    /// Card bullets kept.
    pub bullets: usize,
}

#[derive(Debug, Deserialize)]
struct ChapterReply {
    #[serde(default)]
    beats: Vec<Candidate>,
    #[serde(default)]
    summary: String,
}

#[derive(Debug, Deserialize)]
struct CardReply {
    #[serde(default)]
    bullets: Vec<Candidate>,
}

#[derive(Debug, Deserialize)]
struct Candidate {
    text: String,
    #[serde(default)]
    passage_id: String,
    quote: String,
}

/// Generate the map for one active version.
///
/// One call per chapter, and one per entity card for the entities that occur
/// most. A quote that is not verbatim in the named passage is dropped; a card
/// or chapter with nothing left is still stored, so a later run can skip it.
///
/// # Errors
///
/// Returns `503` without a model and an error when the snapshot cannot be read.
pub async fn generate(state: &AppState, book: &str, version: KbVersion) -> Result<MapReport> {
    let llm = state
        .llm
        .as_ref()
        .ok_or_else(|| AppError::from(crate::llm::LlmError::NotConfigured))?;
    let store = SnapshotStore::new(&state.config.data_dir, state.db.clone());
    let mut report = MapReport::default();

    for section in sections(state, book)? {
        let found = {
            let conn = state.db.conn()?;
            passages::for_section(&conn, book, section)?
        };
        if found.is_empty() {
            continue;
        }
        let reply: ChapterReply = ask_json(
            state,
            "chapter_map",
            system_chapter_prompt(),
            chapter_prompt(section, &found),
        )
        .await?;
        let chapter = validate_chapter(reply, &found, llm.model(ModelRole::Mid));
        report.beats += chapter.beats.len();
        if !chapter.summary.trim().is_empty() {
            report.summaries += 1;
        }
        let conn = state.db.conn()?;
        store_chapter(&conn, book, version, section, &chapter)?;
    }

    let scope = Scope::single(book.to_owned(), None);
    let mut ranked = {
        let graph = store.open_graph(book, version)?;
        graph
            .entities(&scope)?
            .into_iter()
            .filter_map(|entity| {
                let card = graph.entity(&entity.id, &scope).ok().flatten()?;
                Some((
                    entity.id,
                    entity.name,
                    card.mentions
                        .into_iter()
                        .map(|mention| (mention.passage_id, mention.section_index, mention.quote))
                        .collect::<Vec<_>>(),
                ))
            })
            .collect::<Vec<_>>()
    };
    ranked.sort_by(|left, right| {
        right
            .2
            .len()
            .cmp(&left.2.len())
            .then_with(|| left.0.cmp(&right.0))
    });
    for (entity_id, name, mentions) in ranked.into_iter().take(MAX_CARDS) {
        let reply: CardReply = ask_json(
            state,
            "entity_card",
            system_card_prompt(),
            card_prompt(&name, &mentions),
        )
        .await?;
        let card = {
            let conn = state.db.conn()?;
            validate_card(reply, book, &conn, llm.model(ModelRole::Mid))?
        };
        report.bullets += card.bullets.len();
        report.cards += 1;
        let conn = state.db.conn()?;
        store_card(&conn, book, version, &entity_id, &card)?;
    }

    Ok(report)
}

/// One chapter's map, straight from storage.
///
/// # Errors
///
/// Returns an error when the map cannot be read.
pub fn chapter_map(
    conn: &rusqlite::Connection,
    book: &str,
    version: KbVersion,
    section: i64,
) -> Result<Option<ChapterMap>> {
    let text: Option<String> = conn
        .query_row(
            "SELECT map FROM chapter_maps
             WHERE book_id = ?1 AND kb_version = ?2 AND section_index = ?3",
            params![book, version.0, section],
            |row| row.get(0),
        )
        .ok();
    Ok(text.and_then(|text| serde_json::from_str(&text).ok()))
}

/// One entity's card, straight from storage.
///
/// # Errors
///
/// Returns an error when the card cannot be read.
pub fn entity_card(
    conn: &rusqlite::Connection,
    book: &str,
    version: KbVersion,
    entity_id: &str,
) -> Result<Option<EntityCardText>> {
    let text: Option<String> = conn
        .query_row(
            "SELECT card FROM entity_cards
             WHERE book_id = ?1 AND kb_version = ?2 AND entity_id = ?3",
            params![book, version.0, entity_id],
            |row| row.get(0),
        )
        .ok();
    Ok(text.and_then(|text| serde_json::from_str(&text).ok()))
}

fn store_chapter(
    conn: &rusqlite::Connection,
    book: &str,
    version: KbVersion,
    section: i64,
    chapter: &ChapterMap,
) -> Result<()> {
    let text = serde_json::to_string(chapter)
        .map_err(|error| AppError::internal("chapter_map", error.to_string()))?;
    conn.execute(
        "INSERT INTO chapter_maps (book_id, kb_version, section_index, map, model, prompt_hash, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
         ON CONFLICT(book_id, kb_version, section_index) DO UPDATE SET
           map = excluded.map, model = excluded.model,
           prompt_hash = excluded.prompt_hash, created_at = excluded.created_at",
        params![
            book,
            version.0,
            section,
            text,
            chapter.model,
            prompt_hash(&chapter.summary),
            now_ms()
        ],
    )?;
    Ok(())
}

fn store_card(
    conn: &rusqlite::Connection,
    book: &str,
    version: KbVersion,
    entity_id: &str,
    card: &EntityCardText,
) -> Result<()> {
    let text = serde_json::to_string(card)
        .map_err(|error| AppError::internal("entity_card", error.to_string()))?;
    conn.execute(
        "INSERT INTO entity_cards (book_id, kb_version, entity_id, card, model, prompt_hash, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
         ON CONFLICT(book_id, kb_version, entity_id) DO UPDATE SET
           card = excluded.card, model = excluded.model,
           prompt_hash = excluded.prompt_hash, created_at = excluded.created_at",
        params![
            book,
            version.0,
            entity_id,
            text,
            card.model,
            prompt_hash(entity_id),
            now_ms()
        ],
    )?;
    Ok(())
}

fn validate_chapter(reply: ChapterReply, found: &[Passage], model: &str) -> ChapterMap {
    let by_id = found
        .iter()
        .map(|passage| (passage.id.as_str(), passage))
        .collect::<HashMap<_, _>>();
    let mut beats = Vec::new();
    for candidate in reply.beats.into_iter().take(MAX_BEATS) {
        let Some(passage) = by_id.get(candidate.passage_id.as_str()) else {
            continue;
        };
        if !citation::contains_folded(&passage.text, &candidate.quote) {
            continue;
        }
        beats.push(Beat {
            text: candidate.text.trim().to_owned(),
            passage_id: passage.id.clone(),
            section_index: passage.section_index,
            quote: candidate.quote.trim().to_owned(),
        });
    }
    beats.sort_by_key(|beat| beat.section_index);
    ChapterMap {
        beats,
        summary: reply.summary.trim().to_owned(),
        model: model.to_owned(),
    }
}

fn validate_card(
    reply: CardReply,
    book: &str,
    conn: &rusqlite::Connection,
    model: &str,
) -> Result<EntityCardText> {
    let mut bullets = Vec::new();
    for candidate in reply.bullets {
        let Some(passage) = passages::get(conn, book, &candidate.passage_id)? else {
            continue;
        };
        if !citation::contains_folded(&passage.text, &candidate.quote) {
            continue;
        }
        bullets.push(CardBullet {
            text: candidate.text.trim().to_owned(),
            passage_id: passage.id,
            section_index: passage.section_index,
            quote: candidate.quote.trim().to_owned(),
        });
    }
    bullets.sort_by_key(|bullet| bullet.section_index);
    Ok(EntityCardText {
        bullets,
        model: model.to_owned(),
    })
}

fn sections(state: &AppState, book: &str) -> Result<Vec<i64>> {
    let conn = state.db.conn()?;
    let mut stmt = conn.prepare(
        "SELECT DISTINCT section_index FROM passages WHERE book_id = ?1 ORDER BY section_index",
    )?;
    let rows = stmt.query_map([book], |row| row.get::<_, i64>(0))?;
    Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
}

async fn ask_json<T: serde::de::DeserializeOwned>(
    state: &AppState,
    step: &str,
    system: String,
    user: String,
) -> Result<T> {
    let llm = state
        .llm
        .as_ref()
        .ok_or_else(|| AppError::from(crate::llm::LlmError::NotConfigured))?;
    let mut last = String::new();
    for _ in 0..2 {
        let generated = llm
            .generate(GenerateRequest {
                role: ModelRole::Mid,
                stage: step.to_owned(),
                messages: vec![Message::system(system.clone()), Message::user(user.clone())],
                temperature: 0.0,
                json: true,
            })
            .await?;
        let start = generated.text.find('{');
        let end = generated.text.rfind('}');
        if let (Some(start), Some(end)) = (start, end) {
            match serde_json::from_str::<T>(&generated.text[start..=end]) {
                Ok(value) => return Ok(value),
                Err(error) => last = error.to_string(),
            }
        } else {
            "no JSON object".clone_into(&mut last);
        }
    }
    Err(AppError::Request {
        status: axum::http::StatusCode::BAD_GATEWAY,
        code: "model_bad_response",
        message: format!("the model did not return the expected JSON: {last}"),
    })
}

fn system_chapter_prompt() -> String {
    "You map one chapter of a novel.
Return JSON only:
{\"beats\":[{\"text\":\"what happened\",\"passage_id\":\"...\",\"quote\":\"verbatim words\"}],
 \"summary\":\"two to four sentences\"}
Rules:
- Every beat needs a passage id from the list and a quote copied exactly from that passage.
- Beats are events that move the story, in reading order.
- The summary says what changed in this chapter; no outside knowledge, no speculation."
        .to_owned()
}

fn chapter_prompt(section: i64, passages: &[Passage]) -> String {
    use std::fmt::Write as _;
    let mut context = String::new();
    for passage in passages {
        let entry = format!("[{}] {}\n\n", passage.id, passage.text);
        if context.len() + entry.len() > CHAPTER_CONTEXT_CHARS {
            break;
        }
        let _ = write!(context, "{entry}");
    }
    format!("Chapter {section}. Passages:\n{context}")
}

fn system_card_prompt() -> String {
    "You write a character file from one novel.
Return JSON only: {\"bullets\":[{\"text\":\"what the book says\",\"passage_id\":\"...\",\"quote\":\"verbatim words\"}]}
Rules:
- Only facts stated in the supplied passages; quote them exactly.
- Do not guess, do not use outside knowledge, do not add later events.
- One bullet per fact; prefer what makes the person who they are."
        .to_owned()
}

fn card_prompt(name: &str, mentions: &[(String, i64, String)]) -> String {
    use std::fmt::Write as _;
    let mut context = String::new();
    for (passage_id, _section, quote) in mentions {
        let _ = writeln!(context, "[{passage_id}] {quote}");
    }
    format!("Entity: {name}\nPassages:\n{context}")
}

fn prompt_hash(text: &str) -> String {
    let digest = Sha256::digest(text.as_bytes());
    digest.iter().fold(String::new(), |mut out, byte| {
        use std::fmt::Write as _;
        let _ = write!(out, "{byte:02x}");
        out
    })
}

/// Every chapter's map for a version, in section order.
///
/// # Errors
///
/// Returns an error when the maps cannot be read.
pub fn all_chapters(
    conn: &rusqlite::Connection,
    book: &str,
    version: KbVersion,
) -> Result<BTreeMap<i64, ChapterMap>> {
    let mut stmt = conn.prepare(
        "SELECT section_index, map FROM chapter_maps
         WHERE book_id = ?1 AND kb_version = ?2 ORDER BY section_index",
    )?;
    let rows = stmt.query_map(params![book, version.0], |row| {
        Ok((row.get::<_, i64>(0)?, row.get::<_, String>(1)?))
    })?;
    let mut maps = BTreeMap::new();
    for row in rows {
        let (section, text) = row?;
        if let Ok(map) = serde_json::from_str(&text) {
            maps.insert(section, map);
        }
    }
    Ok(maps)
}
