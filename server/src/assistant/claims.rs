//! Proposing and checking claims with the model.
//!
//! The model is asked twice: once to propose claims tied to passages, and once
//! to judge whether each surviving claim is entailed by its passage. Both
//! replies are parsed leniently but typed, and nothing here decides whether a
//! claim is shown: [`screen`](screen) drops quotes that fail code validation
//! before the second call is made.

use std::collections::{HashMap, HashSet};

use serde::Deserialize;
use serde::de::DeserializeOwned;

use super::citation::{self, Citation};
use super::fusion::Fused;
use crate::books::passages::Passage;
use crate::error::{AppError, Result};
use crate::llm::{GenerateRequest, Message, ModelRole};
use crate::state::AppState;
use crate::store::Scope;

/// Most claims accepted from one reply.
const MAX_CLAIMS: usize = 12;
/// Context budget for the passages shown to the model, in characters.
const CONTEXT_CHARS: usize = 6_000;

/// A claim that passed quote and scope validation.
#[derive(Debug, Clone)]
pub struct Survivor {
    /// Sentence the reader will see.
    pub claim: String,
    /// Validated citation.
    pub citation: Citation,
    /// Passage the citation points at.
    pub passage: Passage,
}

/// What the model returned for the claim request.
#[derive(Debug, Deserialize)]
pub struct ClaimsReply {
    /// Whether the model declined to answer.
    #[serde(default)]
    pub refused: bool,
    /// Refusal reason as written by the model.
    #[serde(default)]
    pub reason: Option<String>,
    /// Proposed claims.
    #[serde(default)]
    pub claims: Vec<Candidate>,
}

/// One proposed claim.
#[derive(Debug, Deserialize)]
pub struct Candidate {
    /// Passage the claim is drawn from.
    pub passage_id: String,
    /// Verbatim quote.
    pub quote: String,
    /// Sentence.
    pub claim: String,
}

#[derive(Debug, Deserialize)]
struct VerificationReply {
    #[serde(default)]
    results: Vec<Verdict>,
}

#[derive(Debug, Deserialize)]
struct Verdict {
    #[serde(default)]
    index: usize,
    #[serde(default)]
    supported: bool,
}

/// Ask the model for claims grounded in the retrieved passages.
///
/// `selected` names the passage the reader highlighted, when there is one.
///
/// # Errors
///
/// Returns an error when the endpoint fails or keeps returning unreadable JSON.
pub async fn propose(
    state: &AppState,
    question: &str,
    passages: &[Fused],
    selected: Option<&str>,
) -> Result<ClaimsReply> {
    generate_json(
        state,
        "claims",
        vec![
            Message::system(claims_system_prompt()),
            Message::user(claims_user_prompt(question, passages, selected)),
        ],
    )
    .await
}

/// Drop claims whose quote is not verbatim in a retrieved, visible passage.
#[must_use]
pub fn screen(
    reply: ClaimsReply,
    passages: &[Fused],
    version: i64,
    scope: &Scope,
) -> Vec<Survivor> {
    let retrieved = passages
        .iter()
        .map(|hit| (hit.passage.id.as_str(), &hit.passage))
        .collect::<HashMap<_, _>>();
    let mut survivors = Vec::new();
    for candidate in reply.claims.into_iter().take(MAX_CLAIMS) {
        let Some(passage) = retrieved.get(candidate.passage_id.as_str()) else {
            continue;
        };
        let citation = Citation::new(passage, version, candidate.quote);
        if citation::validate(&citation, passage, scope).is_err() {
            continue;
        }
        survivors.push(Survivor {
            claim: candidate.claim,
            citation,
            passage: (*passage).clone(),
        });
    }
    survivors
}

/// Ask the model which survivors are supported by their passage.
///
/// Returns the indices of the supported survivors.
///
/// # Errors
///
/// Returns an error when the endpoint fails or keeps returning unreadable JSON.
pub async fn confirm(state: &AppState, survivors: &[Survivor]) -> Result<HashSet<usize>> {
    let reply: VerificationReply = generate_json(
        state,
        "faithfulness",
        vec![
            Message::system(verification_system_prompt()),
            Message::user(verification_user_prompt(survivors)),
        ],
    )
    .await?;
    Ok(reply
        .results
        .into_iter()
        .filter(|verdict| verdict.supported)
        .map(|verdict| verdict.index)
        .collect())
}

async fn generate_json<T: DeserializeOwned>(
    state: &AppState,
    step: &str,
    messages: Vec<Message>,
) -> Result<T> {
    let llm = state
        .llm
        .as_ref()
        .ok_or_else(|| AppError::from(crate::llm::LlmError::NotConfigured))?;
    let mut last = String::new();
    for attempt in 0..2 {
        let request = GenerateRequest {
            role: ModelRole::Strong,
            stage: step.to_owned(),
            messages: messages.clone(),
            temperature: 0.0,
            json: true,
        };
        let generated = llm.generate(request).await?;
        match parse_json(&generated.text) {
            Ok(parsed) => return Ok(parsed),
            Err(detail) => {
                last = detail;
                tracing::warn!(step, attempt, %last, "model returned unreadable JSON");
            }
        }
    }
    Err(AppError::Request {
        status: axum::http::StatusCode::BAD_GATEWAY,
        code: "model_bad_response",
        message: format!("the model did not return the expected JSON: {last}"),
    })
}

/// Parse JSON that may be wrapped in prose or a code fence.
fn parse_json<T: DeserializeOwned>(text: &str) -> std::result::Result<T, String> {
    let start = text.find('{').ok_or_else(|| "no JSON object".to_owned())?;
    let end = text
        .rfind('}')
        .ok_or_else(|| "unterminated JSON object".to_owned())?;
    if end < start {
        return Err("unterminated JSON object".to_owned());
    }
    serde_json::from_str(&text[start..=end]).map_err(|error| error.to_string())
}

fn claims_system_prompt() -> String {
    "You answer questions about one book using only the passages supplied.
Rules:
- Every claim must be supported by exactly one passage and its quote must be copied exactly from that passage, preserving punctuation.
- Never use outside knowledge. Never mention anything after the reader's current position.
- If the passages do not answer the question, refuse.
Reply with JSON only:
{\"refused\": false, \"reason\": null, \"claims\": [{\"passage_id\": \"...\", \"quote\": \"...\", \"claim\": \"...\"}]}
When refusing, set refused to true and reason to one of not_in_book, outside_position, unclear."
        .to_owned()
}

fn claims_user_prompt(question: &str, passages: &[Fused], selected: Option<&str>) -> String {
    let focus = selected.map_or_else(String::new, |id| {
        format!("The reader selected passage {id}; prefer it when it answers the question.\n")
    });
    let mut context = String::new();
    for hit in passages {
        let entry = format!("[{}] {}\n\n", hit.passage.id, hit.passage.text);
        if context.len() + entry.len() > CONTEXT_CHARS {
            break;
        }
        context.push_str(&entry);
    }
    format!("{focus}Question: {question}\n\nPassages:\n{context}")
}

fn verification_system_prompt() -> String {
    "You check whether a claim is supported by its quote and passage.
Judge only whether the quote and passage entail the claim as stated.
Reply with JSON only: {\"results\": [{\"index\": 0, \"supported\": true}]}
Include one result per claim."
        .to_owned()
}

fn verification_user_prompt(survivors: &[Survivor]) -> String {
    use std::fmt::Write as _;
    let mut out = String::new();
    for (index, survivor) in survivors.iter().enumerate() {
        let _ = writeln!(out, "{index}. claim: {}", survivor.claim);
        let _ = writeln!(out, "   quote: {}", survivor.citation.quote);
        let _ = writeln!(out, "   passage: {}", survivor.passage.text);
    }
    out
}

#[cfg(test)]
mod tests;
