//! Grounded answers: retrieve, propose claims, verify, refuse when unsure.
//!
//! The model never writes the final answer directly. It proposes claims, each
//! tied to a passage and a verbatim quote; [`claims`] validates the quote
//! against the stored text and enforces the reader's scope, then asks the model
//! once more whether each surviving claim is supported. Claims that fail any
//! step are dropped, and when nothing survives the request is refused rather
//! than answered from general knowledge.

use super::answer::{AnswerClaim, AskRequest, GroundedAnswer, RefusalReason};
use super::claims;
use super::fusion::{self, Fused};
use super::retrieval;
use super::selection::{pin, resolve_selection};
use super::vectors;
use crate::books::passages;
use crate::error::{AppError, Result};
use crate::state::AppState;
use crate::store::Scope;

const RETRIEVE_LIMIT: usize = 20;
pub(crate) const CONTEXT_LIMIT: usize = 8;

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
    let mut scope = Scope::for_reader(&conn, &request.book_id)?;
    let version = passages::text_version(&conn, &request.book_id)?.unwrap_or(0);
    let pinned = match &request.selection {
        Some(selection) => resolve_selection(&conn, &request.book_id, selection)?,
        None => None,
    };
    if let Some(passage) = &pinned
        && scope
            .cap(&request.book_id)
            .is_none_or(|cap| passage.section_index > cap)
    {
        // The reader is looking at this passage, so it is not a spoiler.
        scope = Scope::single(request.book_id.clone(), Some(passage.section_index));
    }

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
    let mut fused = fusion::fuse(&keyword, &vector, CONTEXT_LIMIT);
    fused = pin(fused, pinned.as_ref());
    knowledge_context(state, &request, &scope, &mut fused).await?;
    if fused.is_empty() {
        return Ok(GroundedAnswer::refused(
            &request,
            &scope,
            RefusalReason::NoEvidence,
        ));
    }

    let reply = claims::propose(
        state,
        &request.question,
        &fused,
        pinned.as_ref().map(|passage| passage.id.as_str()),
    )
    .await?;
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

/// Add passages from the knowledge layer to the context.
///
/// Two sources, both optional: the visible story map (beats from the last two
/// chapters and cards for entities the question names) and one graph query
/// chosen by the model from the templates. Neither is evidence; they add
/// passages, and a claim citing one is validated like any other.
async fn knowledge_context(
    state: &AppState,
    request: &AskRequest,
    scope: &Scope,
    fused: &mut Vec<Fused>,
) -> Result<()> {
    let store = crate::store::SnapshotStore::new(&state.config.data_dir, state.db.clone());
    let version = store.active(&request.book_id)?;
    if !version.exists() {
        return Ok(());
    }
    let graph = store.open_graph(&request.book_id, version)?;

    // Read the story map before the model call, so no connection is held
    // across an await.
    let (named, story_passages) = {
        let conn = state.db.conn()?;
        let named = super::story::named_entities(graph.as_ref(), &request.question, scope)?;
        let map = super::story::context(&conn, &request.book_id, version, scope, &named)?;
        (named, map.passages)
    };
    let mut ids = fused
        .iter()
        .map(|hit| hit.passage.id.clone())
        .collect::<std::collections::HashSet<_>>();
    for passage in &story_passages {
        if ids.insert(passage.id.clone()) {
            fused.push(Fused {
                passage: passage.clone(),
                score: 0.5,
                keyword_rank: None,
                vector_rank: None,
            });
        }
    }

    let query = super::graph::select(state, &request.question, &named, scope).await?;
    let Some(query) = query else {
        return Ok(());
    };
    let edges = graph.run(&query, scope)?;
    let passages = {
        let conn = state.db.conn()?;
        super::graph::evidence(&conn, &request.book_id, &edges)?
    };
    for passage in passages {
        if ids.insert(passage.id.clone()) {
            fused.push(Fused {
                passage,
                score: 0.5,
                keyword_rank: None,
                vector_rank: None,
            });
        }
    }
    Ok(())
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
    fn refusal_codes_are_stable() {
        assert_eq!(RefusalReason::NoEvidence.as_str(), "no_evidence");
        assert_eq!(
            RefusalReason::InsufficientEvidence.as_str(),
            "insufficient_evidence"
        );
    }
}
