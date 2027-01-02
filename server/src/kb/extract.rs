//! One passage at a time: entities, relations and the words that state them.
//!
//! Extraction is deliberately narrow. The model is shown one passage and the
//! allowed predicates, and must answer with quotes copied from that passage.
//! Anything that does not validate is dropped here, so a bad extraction can
//! lower recall but never invent an entity or a relation.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use crate::books::passages::Passage;
use crate::error::{AppError, Result};
use crate::llm::{GenerateRequest, Message, ModelRole};
use crate::state::AppState;
use crate::store::model::{Edge, Entity, EntityKind, Mention, Predicate};

/// Most entities accepted from one passage.
const MAX_ENTITIES: usize = 24;
/// Most relations accepted from one passage.
const MAX_RELATIONS: usize = 32;

/// What the model is asked to return.
#[derive(Debug, Deserialize)]
pub(crate) struct Reply {
    #[serde(default)]
    entities: Vec<EntityCandidate>,
    #[serde(default)]
    relations: Vec<RelationCandidate>,
}

#[derive(Debug, Deserialize)]
pub(crate) struct EntityCandidate {
    name: String,
    #[serde(default)]
    kind: String,
    #[serde(default)]
    aliases: Vec<String>,
    quote: String,
}

#[derive(Debug, Deserialize)]
pub(crate) struct RelationCandidate {
    from: String,
    to: String,
    #[serde(default)]
    predicate: String,
    #[serde(default)]
    raw: String,
    quote: String,
}

/// What one passage's extraction produced after validation.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Extracted {
    /// Entities named in the passage, with the quote that names them.
    pub entities: Vec<ExtractedEntity>,
    /// Relations stated in the passage, with the quote that states them.
    pub relations: Vec<ExtractedRelation>,
    /// Candidates dropped because their quote was not in the passage.
    pub dropped: usize,
}

/// One validated entity.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ExtractedEntity {
    /// Name as written.
    pub name: String,
    /// What kind of thing it is.
    pub kind: EntityKind,
    /// Other names the passage uses.
    pub aliases: Vec<String>,
    /// Verbatim quote naming it.
    pub quote: String,
}

/// One validated relation.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ExtractedRelation {
    /// Source name.
    pub from: String,
    /// Target name.
    pub to: String,
    /// Controlled predicate.
    pub predicate: Predicate,
    /// Verb the passage used.
    pub raw: String,
    /// Verbatim quote stating the relation.
    pub quote: String,
}

/// Ask the model to extract one passage.
///
/// Returns `None` when the endpoint answers with unreadable JSON twice; the
/// caller records that passage as a failure and moves on.
///
/// # Errors
///
/// Returns an error when the endpoint itself fails.
pub async fn extract(state: &AppState, passage: &Passage) -> Result<Option<Extracted>> {
    let messages = vec![
        Message::system(system_prompt()),
        Message::user(user_prompt(passage)),
    ];
    let mut last = String::new();
    for _ in 0..2 {
        let request = GenerateRequest {
            role: ModelRole::Mid,
            stage: "extract".to_owned(),
            messages: messages.clone(),
            temperature: 0.0,
            json: true,
        };
        let reply: Reply = match state.llm.as_ref() {
            Some(llm) => match llm.generate(request).await {
                Ok(generated) => match parse(&generated.text) {
                    Ok(reply) => reply,
                    Err(error) => {
                        last = error;
                        continue;
                    }
                },
                Err(error) => return Err(AppError::from(error)),
            },
            None => {
                return Err(AppError::from(crate::llm::LlmError::NotConfigured));
            }
        };
        return Ok(Some(validate(reply, passage)));
    }
    tracing::warn!(passage = %passage.id, error = %last, "extraction returned unreadable JSON");
    Ok(None)
}

/// Keep only candidates whose quote is verbatim in the passage, and whose
/// names are actually used in it.
#[must_use]
pub(crate) fn validate(reply: Reply, passage: &Passage) -> Extracted {
    let mut dropped = 0;
    let mut names = BTreeSet::new();
    let mut entities = Vec::new();
    for candidate in reply.entities.into_iter().take(MAX_ENTITIES) {
        let name = candidate.name.trim();
        if name.is_empty()
            || !crate::assistant::citation::contains_folded(&passage.text, &candidate.quote)
        {
            dropped += 1;
            continue;
        }
        if !crate::assistant::citation::contains_folded(&passage.text, name)
            && !candidate
                .aliases
                .iter()
                .any(|alias| crate::assistant::citation::contains_folded(&passage.text, alias))
        {
            dropped += 1;
            continue;
        }
        if !names.insert(name.to_lowercase()) {
            continue;
        }
        entities.push(ExtractedEntity {
            name: name.to_owned(),
            kind: kind_of(&candidate.kind),
            aliases: candidate
                .aliases
                .into_iter()
                .map(|alias| alias.trim().to_owned())
                .filter(|alias| !alias.is_empty())
                .collect(),
            quote: candidate.quote.trim().to_owned(),
        });
    }

    let mut relations = Vec::new();
    for candidate in reply.relations.into_iter().take(MAX_RELATIONS) {
        let (from, to) = (candidate.from.trim(), candidate.to.trim());
        if from.is_empty()
            || to.is_empty()
            || from.eq_ignore_ascii_case(to)
            || !names.contains(&from.to_lowercase())
            || !names.contains(&to.to_lowercase())
            || !crate::assistant::citation::contains_folded(&passage.text, &candidate.quote)
        {
            dropped += 1;
            continue;
        }
        relations.push(ExtractedRelation {
            from: from.to_owned(),
            to: to.to_owned(),
            predicate: Predicate::parse(&candidate.predicate),
            raw: if candidate.raw.trim().is_empty() {
                candidate.predicate.trim().to_owned()
            } else {
                candidate.raw.trim().to_owned()
            },
            quote: candidate.quote.trim().to_owned(),
        });
    }

    Extracted {
        entities,
        relations,
        dropped,
    }
}

/// Turn one passage's extraction into store records.
///
/// `entity_id` maps a name to the id resolution chose for it; it must return
/// an id for every entity the extraction kept.
#[must_use]
pub fn records(
    book: &str,
    passage: &Passage,
    extracted: &Extracted,
    entity_id: impl Fn(&str) -> String,
) -> (Vec<Entity>, Vec<Mention>, Vec<Edge>) {
    let mut entities = Vec::new();
    let mut mentions = Vec::new();
    for found in &extracted.entities {
        let id = entity_id(&found.name);
        entities.push(Entity {
            id: id.clone(),
            book_id: book.to_owned(),
            name: found.name.clone(),
            kind: found.kind.clone(),
            aliases: found.aliases.clone(),
            series_id: None,
            canonical_id: None,
        });
        mentions.push(Mention {
            entity_id: id,
            passage_id: passage.id.clone(),
            section_index: passage.section_index,
            quote: found.quote.clone(),
        });
    }
    let edges = extracted
        .relations
        .iter()
        .map(|relation| Edge {
            from: entity_id(&relation.from),
            to: entity_id(&relation.to),
            predicate: relation.predicate,
            raw: relation.raw.clone(),
            passage_id: passage.id.clone(),
            section_index: passage.section_index,
            quote: relation.quote.clone(),
            confidence: 0.8,
        })
        .collect();
    (entities, mentions, edges)
}

fn kind_of(kind: &str) -> EntityKind {
    match kind.trim().to_ascii_lowercase().as_str() {
        "person" | "character" => EntityKind::Person,
        "place" | "location" => EntityKind::Place,
        "organization" | "group" | "house" => EntityKind::Organization,
        "object" | "item" => EntityKind::Object,
        _ => EntityKind::Concept,
    }
}

fn parse(text: &str) -> std::result::Result<Reply, String> {
    let start = text.find('{').ok_or_else(|| "no JSON object".to_owned())?;
    let end = text
        .rfind('}')
        .ok_or_else(|| "unterminated JSON object".to_owned())?;
    serde_json::from_str(&text[start..=end]).map_err(|error| error.to_string())
}

fn system_prompt() -> String {
    let predicates = Predicate::ALL
        .iter()
        .map(|predicate| predicate.as_str())
        .collect::<Vec<_>>()
        .join(", ");
    format!(
        "You extract a knowledge graph from one passage of a novel.
Rules:
- Only extract what the passage states. Never use outside knowledge.
- Every name and every relation needs a quote copied exactly from the passage.
- Use one of these predicates: {predicates}. Put the passage's own verb in raw.
- Names are the forms the passage uses; add other forms as aliases.
- No relations between a thing and itself.
Reply with JSON only:
{{\"entities\":[{{\"name\":\"...\",\"kind\":\"person|place|organization|object|concept\",\"aliases\":[],\"quote\":\"...\"}}],
  \"relations\":[{{\"from\":\"...\",\"to\":\"...\",\"predicate\":\"...\",\"raw\":\"...\",\"quote\":\"...\"}}]}}"
    )
}

fn user_prompt(passage: &Passage) -> String {
    format!(
        "Passage [{}] section {}, passage {}:\n{}\n\nExtract JSON.",
        passage.id, passage.section_index, passage.seq, passage.text
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn passage() -> Passage {
        Passage {
            id: "book:0:0".to_owned(),
            book_id: "book".to_owned(),
            section_index: 0,
            section_href: "ch1.xhtml".to_owned(),
            section_title: "One".to_owned(),
            seq: 0,
            char_start: 0,
            char_end: 1,
            text: "Old Tam kept the light at Corrow Point. Mira Voss commands the Halcyon."
                .to_owned(),
        }
    }

    fn reply() -> Reply {
        Reply {
            entities: vec![
                EntityCandidate {
                    name: "Old Tam".into(),
                    kind: "person".into(),
                    aliases: vec![],
                    quote: "Old Tam kept the light".into(),
                },
                EntityCandidate {
                    name: "Corrow Point".into(),
                    kind: "place".into(),
                    aliases: vec![],
                    quote: "the light at Corrow Point".into(),
                },
                EntityCandidate {
                    name: "Nobody".into(),
                    kind: "person".into(),
                    aliases: vec![],
                    quote: "Nobody is not here".into(),
                },
            ],
            relations: vec![
                RelationCandidate {
                    from: "Old Tam".into(),
                    to: "Corrow Point".into(),
                    predicate: "works_for".into(),
                    raw: "kept".into(),
                    quote: "kept the light at Corrow Point".into(),
                },
                RelationCandidate {
                    from: "Old Tam".into(),
                    to: "Nobody".into(),
                    predicate: "knows".into(),
                    raw: "knows".into(),
                    quote: "Old Tam kept the light".into(),
                },
            ],
        }
    }

    #[test]
    fn keeps_what_the_passage_states_and_drops_the_rest() {
        let extracted = validate(reply(), &passage());
        assert_eq!(extracted.entities.len(), 2);
        assert_eq!(extracted.entities[0].kind, EntityKind::Person);
        assert_eq!(extracted.entities[1].kind, EntityKind::Place);
        assert_eq!(extracted.relations.len(), 1);
        assert_eq!(extracted.relations[0].predicate, Predicate::WorksFor);
        assert_eq!(extracted.relations[0].raw, "kept");
        assert_eq!(extracted.dropped, 2, "the invented entity and its relation");
    }

    #[test]
    fn an_unknown_predicate_becomes_related_to() {
        let mut candidate = reply();
        candidate.relations[0].predicate = "smells like".into();
        let extracted = validate(candidate, &passage());
        assert_eq!(extracted.relations[0].predicate, Predicate::RelatedTo);
    }

    #[test]
    fn records_carry_the_passage_and_the_resolved_id() {
        let extracted = validate(reply(), &passage());
        let (entities, mentions, edges) =
            records("book", &passage(), &extracted, |name| format!("id:{name}"));
        assert_eq!(entities.len(), 2);
        assert_eq!(mentions[0].passage_id, "book:0:0");
        assert_eq!(edges.len(), 1);
        assert_eq!(edges[0].from, "id:Old Tam");
        assert_eq!(edges[0].to, "id:Corrow Point");
        assert_eq!(edges[0].section_index, 0);
    }

    #[test]
    fn duplicate_names_are_kept_once() {
        let mut candidate = reply();
        candidate.entities.push(EntityCandidate {
            name: "old tam".into(),
            kind: "person".into(),
            aliases: vec![],
            quote: "Old Tam kept".into(),
        });
        let extracted = validate(candidate, &passage());
        assert_eq!(extracted.entities.len(), 2);
    }
}
