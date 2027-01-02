//! Grounded answers: retrieve, propose claims, verify, refuse when unsure.
//!
//! The model never writes the final answer directly. It proposes claims, each
//! tied to a passage and a verbatim quote; [`claims`] validates the quote
//! against the stored text and enforces the reader's scope, then asks the model
//! once more whether each surviving claim is supported. Claims that fail any
//! step are dropped, and when nothing survives the request is refused rather
//! than answered from general knowledge.

use serde::{Deserialize, Serialize};

use super::claims;
use super::fusion;
use super::retrieval;
use super::scope::Scope;
use super::vectors;
use crate::books::passages;
use crate::error::{AppError, Result};
use crate::state::AppState;

const RETRIEVE_LIMIT: usize = 20;
const CONTEXT_LIMIT: usize = 8;

/// A question about one book.
#[derive(Debug, Clone, Deserialize)]
pub struct AskRequest {
    /// Book to answer from.
    pub book_id: String,
    /// Reader's question.
    pub question: String,
}

/// Why the server would not answer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum RefusalReason {
    /// Retrieval found nothing relevant.
    NoEvidence,
    /// Claims were found but none survived verification.
    InsufficientEvidence,
    /// The only evidence was beyond the reader's position.
    OutsideScope,
    /// The question was not understood.
    UnclearQuestion,
}

impl RefusalReason {
    /// Code exposed to clients.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::NoEvidence => "no_evidence",
            Self::InsufficientEvidence => "insufficient_evidence",
            Self::OutsideScope => "outside_scope",
            Self::UnclearQuestion => "unclear_question",
        }
    }

    fn from_model(value: &str) -> Self {
        match value.trim().to_ascii_lowercase().as_str() {
            "outside_position" | "outside_scope" => Self::OutsideScope,
            "unclear" | "unclear_question" => Self::UnclearQuestion,
            "not_in_book" | "no_evidence" => Self::NoEvidence,
            _ => Self::InsufficientEvidence,
        }
    }
}

/// A refused answer.
#[derive(Debug, Clone, Serialize)]
pub struct Refusal {
    /// Stable reason.
    pub reason: RefusalReason,
    /// User-facing sentence.
    pub message: String,
}

impl Refusal {
    fn new(reason: RefusalReason) -> Self {
        let message = match reason {
            RefusalReason::NoEvidence => {
                "The book does not contain evidence that answers this question."
            }
            RefusalReason::InsufficientEvidence => {
                "The evidence found is not enough to answer this question."
            }
            RefusalReason::OutsideScope => "The answer lies beyond your current reading position.",
            RefusalReason::UnclearQuestion => {
                "The question is not clear enough to answer from the book."
            }
        };
        Self {
            reason,
            message: message.to_owned(),
        }
    }
}

/// One verified sentence.
#[derive(Debug, Clone, Serialize)]
pub struct AnswerClaim {
    /// Sentence the reader sees.
    pub claim: String,
    /// Quote copied from the passage.
    pub quote: String,
    /// Passage the claim points at.
    pub passage_id: String,
    /// Spine position.
    pub section_index: i64,
    /// Section path, usable as a reader target.
    pub section_href: String,
    /// Canonical citation URI.
    pub uri: String,
    /// HTTPS citation, when a canonical origin is configured.
    pub https_uri: Option<String>,
}

/// The server's answer to one question.
#[derive(Debug, Clone, Serialize)]
pub struct GroundedAnswer {
    /// Book that was asked about.
    pub book_id: String,
    /// Question as sent.
    pub question: String,
    /// Deepest visible section.
    pub through_section: Option<i64>,
    /// Verified claims, in reading order.
    pub claims: Vec<AnswerClaim>,
    /// Set when the server refused.
    pub refusal: Option<Refusal>,
}

impl GroundedAnswer {
    fn refused(request: &AskRequest, scope: &Scope, reason: RefusalReason) -> Self {
        Self {
            book_id: request.book_id.clone(),
            question: request.question.clone(),
            through_section: scope.cap(&request.book_id),
            claims: Vec::new(),
            refusal: Some(Refusal::new(reason)),
        }
    }
}

/// Answer a question from one book, inside the reader's scope.
///
/// # Errors
///
/// Returns `404` for an unknown book, `503` when no model is configured, and
/// `502` when the endpoint fails or keeps returning unreadable JSON.
pub async fn answer(state: &AppState, request: AskRequest) -> Result<GroundedAnswer> {
    if request.question.trim().is_empty() {
        return Err(AppError::bad_request("empty_question", "ask a question"));
    }
    let llm = state
        .llm
        .as_ref()
        .ok_or_else(|| AppError::from(crate::llm::LlmError::NotConfigured))?;
    let conn = state.db.conn()?;
    if crate::books::repo::get(&conn, &request.book_id)?.is_none() {
        return Err(AppError::not_found("book not found"));
    }
    let scope = Scope::for_reader(&conn, &request.book_id)?;
    let version = passages::text_version(&conn, &request.book_id)?.unwrap_or(0);

    vectors::embed_missing(state, &request.book_id).await?;
    let query = llm
        .embed(std::slice::from_ref(&request.question))
        .await?
        .vectors
        .into_iter()
        .next()
        .unwrap_or_default();
    let keyword = retrieval::search_fts(&conn, &request.question, &scope, RETRIEVE_LIMIT)?;
    let vector = vectors::search(&conn, llm.embedding_model(), &query, &scope, RETRIEVE_LIMIT)?;
    let fused = fusion::fuse(&keyword, &vector, CONTEXT_LIMIT);
    if fused.is_empty() {
        return Ok(GroundedAnswer::refused(
            &request,
            &scope,
            RefusalReason::NoEvidence,
        ));
    }

    let reply = claims::propose(state, &request.question, &fused).await?;
    if reply.refused {
        let reason = reply
            .reason
            .as_deref()
            .map_or(RefusalReason::NoEvidence, RefusalReason::from_model);
        return Ok(GroundedAnswer::refused(&request, &scope, reason));
    }

    let survivors = claims::screen(reply, &fused, version, &scope);
    if survivors.is_empty() {
        return Ok(GroundedAnswer::refused(
            &request,
            &scope,
            RefusalReason::InsufficientEvidence,
        ));
    }

    let supported = claims::confirm(state, &survivors).await?;
    let mut claims = supported_claims(state, &survivors, &supported);
    claims.sort_by_key(|claim| claim.section_index);
    if claims.is_empty() {
        return Ok(GroundedAnswer::refused(
            &request,
            &scope,
            RefusalReason::InsufficientEvidence,
        ));
    }

    let through_section = scope.cap(&request.book_id);
    Ok(GroundedAnswer {
        book_id: request.book_id,
        question: request.question,
        through_section,
        claims,
        refusal: None,
    })
}

fn supported_claims(
    state: &AppState,
    survivors: &[claims::Survivor],
    supported: &std::collections::HashSet<usize>,
) -> Vec<AnswerClaim> {
    survivors
        .iter()
        .enumerate()
        .filter(|(index, _)| supported.contains(index))
        .map(|(_, survivor)| {
            let citation = &survivor.citation;
            AnswerClaim {
                claim: survivor.claim.clone(),
                quote: citation.quote.clone(),
                passage_id: citation.passage_id.clone(),
                section_index: citation.section_index,
                section_href: citation.section_href.clone(),
                uri: citation.uri(),
                https_uri: state
                    .config
                    .canonical_origin
                    .as_deref()
                    .map(|origin| citation.https_uri(origin)),
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn refusal_reasons_map_from_model_strings() {
        assert_eq!(
            RefusalReason::from_model("not_in_book"),
            RefusalReason::NoEvidence
        );
        assert_eq!(
            RefusalReason::from_model("outside_position"),
            RefusalReason::OutsideScope
        );
        assert_eq!(
            RefusalReason::from_model("something else"),
            RefusalReason::InsufficientEvidence
        );
    }

    #[test]
    fn refusal_codes_are_stable() {
        assert_eq!(RefusalReason::NoEvidence.as_str(), "no_evidence");
        assert_eq!(
            RefusalReason::InsufficientEvidence.as_str(),
            "insufficient_evidence"
        );
    }
}
