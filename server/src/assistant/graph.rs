//! Choosing and running one graph query for a question.
//!
//! The model may pick a template and fill its slots with entity ids it was
//! shown; it can never write a query. Whatever comes back is validated against
//! the named entities and the known templates, and the engine applies the
//! reader's scope. The result is passages, which are then cited like any other
//! evidence.

use rusqlite::Connection;
use serde::Deserialize;

use crate::books::passages::{self, Passage};
use crate::error::Result;
use crate::llm::{GenerateRequest, Message, ModelRole};
use crate::state::AppState;
use crate::store::graph::GraphQuery;
use crate::store::model::{EntityRef, Predicate};
use crate::store::scope::Scope;

/// Most edges one query may contribute.
pub const MAX_EDGES: usize = 16;

#[derive(Debug, Deserialize)]
struct Choice {
    #[serde(default)]
    template: String,
    #[serde(default)]
    entity: Option<String>,
    #[serde(default)]
    from: Option<String>,
    #[serde(default)]
    to: Option<String>,
    #[serde(default)]
    predicate: Option<String>,
    #[serde(default)]
    via: Option<String>,
    #[serde(default)]
    left: Option<String>,
    #[serde(default)]
    right: Option<String>,
    #[serde(default)]
    limit: Option<usize>,
    #[serde(default)]
    from_section: Option<i64>,
    #[serde(default)]
    to_section: Option<i64>,
}

/// Ask the model which template answers the question, if any.
///
/// Returns `None` when no entity is named, when the model chooses no template,
/// or when its choice does not validate. A graph lookup is optional context;
/// it never fails an answer.
///
/// # Errors
///
/// Returns an error only when the model endpoint itself fails.
pub async fn select(
    state: &AppState,
    question: &str,
    named: &[EntityRef],
    scope: &Scope,
) -> Result<Option<GraphQuery>> {
    if named.is_empty() {
        return Ok(None);
    }
    let Some(llm) = state.llm.as_ref() else {
        return Ok(None);
    };
    let generated = llm
        .generate(GenerateRequest {
            role: ModelRole::Fast,
            stage: "graph_select".to_owned(),
            messages: vec![
                Message::system(system_prompt()),
                Message::user(user_prompt(question, named, scope)),
            ],
            temperature: 0.0,
            json: true,
        })
        .await?;
    Ok(validate(&generated.text, named, scope))
}

/// Turn the edges a query returned into passages.
///
/// # Errors
///
/// Returns an error when a passage cannot be read.
pub fn evidence(
    conn: &Connection,
    book: &str,
    edges: &[crate::store::model::Edge],
) -> Result<Vec<Passage>> {
    let mut seen = std::collections::HashSet::new();
    let mut passages = Vec::new();
    for edge in edges.iter().take(MAX_EDGES) {
        if !seen.insert(edge.passage_id.clone()) {
            continue;
        }
        if let Some(passage) = passages::get(conn, book, &edge.passage_id)? {
            passages.push(passage);
        }
    }
    Ok(passages)
}

fn validate(text: &str, named: &[EntityRef], scope: &Scope) -> Option<GraphQuery> {
    let start = text.find('{')?;
    let end = text.rfind('}')?;
    let choice: Choice = serde_json::from_str(&text[start..=end]).ok()?;
    let known = |id: &Option<String>| {
        id.as_deref()
            .is_some_and(|id| named.iter().any(|entity| entity.id == id))
    };
    let limit = choice.limit.unwrap_or(8).clamp(1, MAX_EDGES);
    match choice.template.as_str() {
        "neighbours" if known(&choice.entity) => Some(GraphQuery::Neighbours {
            entity: choice.entity?,
            limit,
        }),
        "two_hop" if known(&choice.entity) => Some(GraphQuery::TwoHop {
            entity: choice.entity?,
            via: choice
                .via
                .as_deref()
                .map(Predicate::parse)
                .filter(|predicate| *predicate != Predicate::RelatedTo),
            limit,
        }),
        "path_between" if known(&choice.from) && known(&choice.to) => {
            Some(GraphQuery::PathBetween {
                from: choice.from?,
                to: choice.to?,
                max_hops: 4,
            })
        }
        "by_predicate" => {
            let predicate = Predicate::parse(choice.predicate.as_deref()?);
            (predicate != Predicate::RelatedTo)
                .then_some(GraphQuery::ByPredicate { predicate, limit })
        }
        "shared_neighbours" if known(&choice.left) && known(&choice.right) => {
            Some(GraphQuery::SharedNeighbours {
                left: choice.left?,
                right: choice.right?,
            })
        }
        "chapter_window" if known(&choice.entity) => Some(GraphQuery::ChapterWindow {
            entity: choice.entity?,
            from_section: choice.from_section.unwrap_or(0),
            to_section: choice
                .to_section
                .or_else(|| scope.cap(named.first().map_or("", |entity| entity.id.as_str())))
                .unwrap_or(i64::MAX),
        }),
        _ => None,
    }
}

fn system_prompt() -> String {
    let templates = "neighbours {entity}, two_hop {entity, via?}, path_between {from, to}, \
                     by_predicate {predicate}, shared_neighbours {left, right}, \
                     chapter_window {entity, from_section?, to_section?}";
    let predicates = Predicate::ALL
        .iter()
        .map(|predicate| predicate.as_str())
        .collect::<Vec<_>>()
        .join(", ");
    format!(
        "Choose at most one graph query that could help answer the question.
Templates: {templates}.
Predicates: {predicates}.
Use only entity ids from the list. If the graph would not help, reply {{\"template\":\"none\"}}.
Reply with JSON only, for example {{\"template\":\"neighbours\",\"entity\":\"...\",\"limit\":8}}."
    )
}

fn user_prompt(question: &str, named: &[EntityRef], scope: &Scope) -> String {
    let entities = named
        .iter()
        .map(|entity| format!("{} — {}", entity.id, entity.name))
        .collect::<Vec<_>>()
        .join("\n");
    let cap = named
        .first()
        .and_then(|entity| scope.cap(&entity.id))
        .map_or_else(|| "none".to_owned(), |cap| cap.to_string());
    format!("Question: {question}\nReader position cap: {cap}\nEntities:\n{entities}")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::model::EntityKind;

    fn named() -> Vec<EntityRef> {
        vec![
            EntityRef {
                id: "entity:mira".into(),
                name: "Mira Voss".into(),
                kind: EntityKind::Person,
            },
            EntityRef {
                id: "entity:tam".into(),
                name: "Old Tam".into(),
                kind: EntityKind::Person,
            },
        ]
    }

    #[test]
    fn valid_choices_become_templates() {
        let query = validate(
            r#"{"template":"neighbours","entity":"entity:mira","limit":5}"#,
            &named(),
            &Scope::single("book", Some(2)),
        )
        .expect("query");
        assert_eq!(
            query,
            GraphQuery::Neighbours {
                entity: "entity:mira".into(),
                limit: 5
            }
        );
        let query = validate(
            r#"{"template":"shared_neighbours","left":"entity:mira","right":"entity:tam"}"#,
            &named(),
            &Scope::single("book", None),
        )
        .expect("query");
        assert!(matches!(query, GraphQuery::SharedNeighbours { .. }));
    }

    #[test]
    fn unknown_entities_templates_and_predicates_are_refused() {
        let scope = Scope::single("book", None);
        assert!(
            validate(
                r#"{"template":"neighbours","entity":"entity:anselm"}"#,
                &named(),
                &scope
            )
            .is_none()
        );
        assert!(validate(r#"{"template":"MATCH (n)"}"#, &named(), &scope).is_none());
        assert!(
            validate(
                r#"{"template":"by_predicate","predicate":"related_to"}"#,
                &named(),
                &scope
            )
            .is_none()
        );
        assert!(
            validate(
                r#"{"template":"path_between","from":"entity:mira","to":"entity:anselm"}"#,
                &named(),
                &scope
            )
            .is_none()
        );
    }

    #[test]
    fn a_free_form_query_is_not_a_template() {
        assert!(
            validate(
                r#"{"template":"none"}"#,
                &named(),
                &Scope::single("book", None)
            )
            .is_none()
        );
        assert!(validate("no json", &named(), &Scope::single("book", None)).is_none());
    }
}
