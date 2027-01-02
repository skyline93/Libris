//! Model providers: the only place that talks to an inference endpoint.
//!
//! A provider is an OpenAI-compatible chat and embedding client. The endpoint
//! is always configured by the user; there is no default host and no implicit
//! call. Answers are not trusted here: validation happens in `assistant/`.

mod config;
mod ledger;
mod openai;

use std::sync::Arc;

use futures_util::future::BoxFuture;
use serde::{Deserialize, Serialize};

use crate::db::Db;

pub use config::{LlmConfig, ModelRole};
pub use openai::OpenAiCompat;

/// One message in a chat request.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Message {
    /// `system`, `user` or `assistant`.
    pub role: String,
    /// Message body.
    pub content: String,
}

impl Message {
    /// A system instruction.
    #[must_use]
    pub fn system(content: impl Into<String>) -> Self {
        Self {
            role: "system".to_owned(),
            content: content.into(),
        }
    }

    /// A user turn.
    #[must_use]
    pub fn user(content: impl Into<String>) -> Self {
        Self {
            role: "user".to_owned(),
            content: content.into(),
        }
    }

    /// An assistant turn, for few-shot examples.
    #[must_use]
    pub fn assistant(content: impl Into<String>) -> Self {
        Self {
            role: "assistant".to_owned(),
            content: content.into(),
        }
    }
}

/// A request for one completion.
#[derive(Debug, Clone)]
pub struct GenerateRequest {
    /// Which configured model to use.
    pub role: ModelRole,
    /// Pipeline stage, recorded in the ledger.
    pub stage: String,
    /// Conversation so far.
    pub messages: Vec<Message>,
    /// Sampling temperature.
    pub temperature: f32,
    /// Ask the endpoint for a JSON object.
    pub json: bool,
}

impl GenerateRequest {
    /// A minimal request.
    #[must_use]
    pub fn new(role: ModelRole, stage: impl Into<String>, messages: Vec<Message>) -> Self {
        Self {
            role,
            stage: stage.into(),
            messages,
            temperature: 0.0,
            json: false,
        }
    }
}

/// Token counts reported by the endpoint.
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize)]
pub struct Usage {
    /// Input tokens.
    pub input_tokens: u64,
    /// Output tokens.
    pub output_tokens: u64,
}

/// A completion.
#[derive(Debug, Clone)]
pub struct Generated {
    /// Answer text.
    pub text: String,
    /// Model the endpoint says it used.
    pub model: String,
    /// Token counts, zero when the endpoint omits them.
    pub usage: Usage,
}

/// Embedding vectors, one per input text.
#[derive(Debug, Clone)]
pub struct Embedded {
    /// Vectors in input order.
    pub vectors: Vec<Vec<f32>>,
    /// Model the endpoint says it used.
    pub model: String,
    /// Token count, zero when the endpoint omits it.
    pub usage: Usage,
}

/// Failure of a model call.
#[derive(Debug, thiserror::Error)]
pub enum LlmError {
    /// No endpoint is configured.
    #[error("no model endpoint is configured")]
    NotConfigured,
    /// The endpoint could not be reached.
    #[error("the model endpoint is unreachable: {0}")]
    Unreachable(String),
    /// The endpoint answered with an error status.
    #[error("the model endpoint returned {status}: {message}")]
    Upstream {
        /// HTTP status.
        status: u16,
        /// Response body, truncated.
        message: String,
    },
    /// The endpoint answered with a body this server cannot read.
    #[error("the model endpoint returned an unreadable answer: {0}")]
    BadResponse(String),
    /// The endpoint kept rate limiting after every retry.
    #[error("the model endpoint is rate limited")]
    RateLimited,
}

impl From<LlmError> for crate::error::AppError {
    fn from(error: LlmError) -> Self {
        use axum::http::StatusCode;
        match error {
            LlmError::NotConfigured => crate::error::AppError::Request {
                status: StatusCode::SERVICE_UNAVAILABLE,
                code: "ai_not_configured",
                message: "configure an inference endpoint to use the assistant".to_owned(),
            },
            LlmError::BadResponse(detail) => crate::error::AppError::Request {
                status: StatusCode::BAD_GATEWAY,
                code: "model_bad_response",
                message: format!("the model endpoint returned an unreadable answer: {detail}"),
            },
            other => crate::error::AppError::Request {
                status: StatusCode::BAD_GATEWAY,
                code: "model_unavailable",
                message: other.to_string(),
            },
        }
    }
}

/// A chat and embedding endpoint.
pub trait Provider: Send + Sync {
    /// Generate a completion.
    fn generate<'a>(
        &'a self,
        request: &'a GenerateRequest,
    ) -> BoxFuture<'a, Result<Generated, LlmError>>;

    /// Embed a batch of texts.
    fn embed<'a>(&'a self, texts: &'a [String]) -> BoxFuture<'a, Result<Embedded, LlmError>>;

    /// Name of the embedding model, used as the vector-cache key.
    fn embedding_model(&self) -> &str;

    /// Name of the chat model used for a role.
    fn model_name(&self, role: ModelRole) -> &str;
}

/// A provider plus the budget ledger it reports to.
#[derive(Clone)]
pub struct Llm {
    provider: Arc<dyn Provider>,
    db: Db,
}

impl Llm {
    /// Build the OpenAI-compatible provider for a configuration.
    ///
    /// # Errors
    ///
    /// Returns an error when the HTTP client cannot be created.
    pub fn new(config: LlmConfig, db: Db) -> Result<Self, LlmError> {
        let provider = OpenAiCompat::new(config)?;
        Ok(Self::with_provider(Arc::new(provider), db))
    }

    /// Use an existing provider, for tests and future implementations.
    #[must_use]
    pub fn with_provider(provider: Arc<dyn Provider>, db: Db) -> Self {
        Self { provider, db }
    }

    /// Generate a completion and record its usage.
    ///
    /// # Errors
    ///
    /// Returns the provider's failure. A ledger write that fails is logged but
    /// does not discard an otherwise valid answer.
    pub async fn generate(&self, request: GenerateRequest) -> Result<Generated, LlmError> {
        let stage = request.stage.clone();
        let generated = self.provider.generate(&request).await?;
        self.record(&generated.model, &stage, &generated.usage);
        Ok(generated)
    }

    /// Name of the chat model configured for a role.
    #[must_use]
    pub fn model(&self, role: ModelRole) -> &str {
        self.provider.model_name(role)
    }

    /// Name of the embedding model in use.
    #[must_use]
    pub fn embedding_model(&self) -> &str {
        self.provider.embedding_model()
    }

    /// Embed texts and record their usage.
    ///
    /// # Errors
    ///
    /// Returns the provider's failure.
    pub async fn embed(&self, texts: &[String]) -> Result<Embedded, LlmError> {
        let embedded = self.provider.embed(texts).await?;
        self.record(&embedded.model, "embed", &embedded.usage);
        Ok(embedded)
    }

    fn record(&self, model: &str, stage: &str, usage: &Usage) {
        let recorded = self
            .db
            .conn()
            .and_then(|conn| ledger::record(&conn, model, stage, usage));
        if let Err(error) = recorded {
            tracing::warn!(%error, model, stage, "could not record model usage");
        }
    }
}

/// One model call as recorded for budgeting.
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn request_defaults_are_deterministic() {
        let request = GenerateRequest::new(ModelRole::Strong, "synthesize", Vec::new());
        assert_eq!(request.temperature, 0.0);
        assert!(!request.json);
        assert_eq!(request.stage, "synthesize");
    }
}
