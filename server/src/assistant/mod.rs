//! The reading assistant: retrieval, citations and grounded answers.
//!
//! Stage 2 keeps the pieces deterministic where possible. Retrieval and quote
//! validation live here and are covered by tests; the model only ever sees
//! passages that passed the reader's [`Scope`](crate::store::Scope).

pub mod answer;
pub mod citation;
pub mod claims;
pub mod fusion;
pub mod graph;
pub mod grounded;
pub mod retrieval;
pub mod selection;
pub mod story;
pub mod vectors;

pub use answer::{AskRequest, GroundedAnswer, RefusalReason, Selection};
pub use citation::{Citation, CitationProblem};
