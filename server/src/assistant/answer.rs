//! What a question and an answer look like on the wire.

use serde::{Deserialize, Serialize};

use crate::store::Scope;

/// A question about one book.
#[derive(Debug, Clone, Deserialize)]
pub struct AskRequest {
    /// Book to answer from.
    pub book_id: String,
    /// Reader's question.
    pub question: String,
    /// Text the reader had selected when asking, if any.
    #[serde(default)]
    pub selection: Option<Selection>,
}

/// A passage of the book the reader highlighted before asking.
#[derive(Debug, Clone, Deserialize)]
pub struct Selection {
    /// Section the selection was made in, when the reader knows it.
    #[serde(default)]
    pub section_href: Option<String>,
    /// The selected text.
    pub text: String,
    /// EPUB CFI of the selection, kept for anchoring a future jump.
    #[serde(default)]
    pub cfi: Option<String>,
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

    pub(super) fn from_model(value: &str) -> Self {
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
    pub(super) fn refused(request: &AskRequest, scope: &Scope, reason: RefusalReason) -> Self {
        Self {
            book_id: request.book_id.clone(),
            question: request.question.clone(),
            through_section: scope.cap(&request.book_id),
            claims: Vec::new(),
            refusal: Some(Refusal::new(reason)),
        }
    }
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
