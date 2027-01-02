//! Model provider configuration, read from the environment.
//!
//! Every endpoint is chosen by the user; nothing here calls a service by
//! default. Without `LIBRIS_LLM_BASE_URL` the AI features stay off, and the
//! server never contacts a model.

use std::env;

use crate::error::{AppError, Result};

/// Which model a request should use.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModelRole {
    /// Rewriting, routing, choosing a template.
    Fast,
    /// Extraction and summaries.
    Mid,
    /// Synthesis, writing and verification.
    Strong,
}

impl ModelRole {
    /// Name used in logs and the ledger.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Fast => "fast",
            Self::Mid => "mid",
            Self::Strong => "strong",
        }
    }
}

/// Configuration of one OpenAI-compatible endpoint.
#[derive(Clone)]
pub struct LlmConfig {
    /// Base URL of the chat endpoint, without `/chat/completions`.
    pub chat_base_url: String,
    /// Bearer key for the chat endpoint, when it needs one.
    pub api_key: Option<String>,
    /// Model used when no role override is set.
    pub default_model: String,
    /// Model for [`ModelRole::Fast`].
    pub fast_model: String,
    /// Model for [`ModelRole::Mid`].
    pub mid_model: String,
    /// Model for [`ModelRole::Strong`].
    pub strong_model: String,
    /// Base URL of the embedding endpoint.
    pub embed_base_url: String,
    /// Bearer key for the embedding endpoint.
    pub embed_api_key: Option<String>,
    /// Embedding model name; `bge-m3` by default.
    pub embed_model: String,
}

impl std::fmt::Debug for LlmConfig {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("LlmConfig")
            .field("chat_base_url", &self.chat_base_url)
            .field("api_key", &self.api_key.as_ref().map(|_| "<set>"))
            .field("default_model", &self.default_model)
            .field("embed_base_url", &self.embed_base_url)
            .field("embed_model", &self.embed_model)
            .finish_non_exhaustive()
    }
}

impl LlmConfig {
    /// Read the configuration, returning `None` when no LLM endpoint is set.
    ///
    /// # Errors
    ///
    /// Returns a configuration error when a URL is malformed or the base URL is
    /// set without a model name.
    pub fn from_env() -> Result<Option<Self>> {
        Self::from_lookup(|name| env::var(name).ok())
    }

    /// Read the configuration through an arbitrary lookup, for tests.
    ///
    /// # Errors
    ///
    /// Returns a configuration error when a URL is malformed or the base URL is
    /// set without a model name.
    pub fn from_lookup(lookup: impl Fn(&str) -> Option<String>) -> Result<Option<Self>> {
        let Some(chat_base_url) = non_empty(lookup("LIBRIS_LLM_BASE_URL")) else {
            return Ok(None);
        };
        let chat_base_url = endpoint(&chat_base_url, "LIBRIS_LLM_BASE_URL")?;
        let Some(default_model) = non_empty(lookup("LIBRIS_LLM_MODEL")) else {
            return Err(AppError::Config(
                "LIBRIS_LLM_MODEL is required when LIBRIS_LLM_BASE_URL is set".to_owned(),
            ));
        };
        let fast_model = override_or(&lookup, "LIBRIS_LLM_MODEL_FAST", &default_model);
        let mid_model = override_or(&lookup, "LIBRIS_LLM_MODEL_MID", &default_model);
        let strong_model = override_or(&lookup, "LIBRIS_LLM_MODEL_STRONG", &default_model);

        let embed_base_url = match non_empty(lookup("LIBRIS_EMBED_BASE_URL")) {
            Some(url) => endpoint(&url, "LIBRIS_EMBED_BASE_URL")?,
            None => chat_base_url.clone(),
        };
        let embed_model =
            non_empty(lookup("LIBRIS_EMBED_MODEL")).unwrap_or_else(|| "bge-m3".to_owned());

        Ok(Some(Self {
            chat_base_url,
            api_key: non_empty(lookup("LIBRIS_LLM_API_KEY")),
            default_model,
            fast_model,
            mid_model,
            strong_model,
            embed_base_url,
            embed_api_key: non_empty(lookup("LIBRIS_EMBED_API_KEY")),
            embed_model,
        }))
    }

    /// Model configured for a role.
    #[must_use]
    pub fn model(&self, role: ModelRole) -> &str {
        match role {
            ModelRole::Fast => &self.fast_model,
            ModelRole::Mid => &self.mid_model,
            ModelRole::Strong => &self.strong_model,
        }
    }
}

fn non_empty(value: Option<String>) -> Option<String> {
    value
        .map(|value| value.trim().to_owned())
        .filter(|value| !value.is_empty())
}

fn override_or(lookup: &impl Fn(&str) -> Option<String>, name: &str, fallback: &str) -> String {
    non_empty(lookup(name)).unwrap_or_else(|| fallback.to_owned())
}

/// Validate a base URL and drop a trailing slash.
fn endpoint(raw: &str, name: &str) -> Result<String> {
    let url = raw.trim().trim_end_matches('/');
    if !(url.starts_with("http://") || url.starts_with("https://")) {
        return Err(AppError::Config(format!(
            "{name} must start with http:// or https://: {raw}"
        )));
    }
    if url.len() <= "https://".len() {
        return Err(AppError::Config(format!("{name} is not a URL: {raw}")));
    }
    Ok(url.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    fn lookup(pairs: &[(&str, &str)]) -> impl Fn(&str) -> Option<String> {
        let map = pairs
            .iter()
            .map(|(key, value)| ((*key).to_owned(), (*value).to_owned()))
            .collect::<HashMap<_, _>>();
        move |name| map.get(name).cloned()
    }

    #[test]
    fn stays_off_without_a_base_url() {
        assert!(
            LlmConfig::from_lookup(lookup(&[]))
                .expect("config")
                .is_none()
        );
    }

    #[test]
    fn requires_a_model_when_configured() {
        let error = LlmConfig::from_lookup(lookup(&[(
            "LIBRIS_LLM_BASE_URL",
            "http://127.0.0.1:8080/v1",
        )]));
        assert!(error.is_err());
    }

    #[test]
    fn reads_roles_embeddings_and_keys() {
        let config = LlmConfig::from_lookup(lookup(&[
            ("LIBRIS_LLM_BASE_URL", "http://127.0.0.1:8080/v1/"),
            ("LIBRIS_LLM_MODEL", "qwen"),
            ("LIBRIS_LLM_MODEL_FAST", "qwen-small"),
            ("LIBRIS_LLM_API_KEY", " key "),
            ("LIBRIS_EMBED_BASE_URL", "http://127.0.0.1:9000/v1"),
            ("LIBRIS_EMBED_MODEL", "bge-m3"),
        ]))
        .expect("config")
        .expect("configured");
        assert_eq!(config.chat_base_url, "http://127.0.0.1:8080/v1");
        assert_eq!(config.model(ModelRole::Fast), "qwen-small");
        assert_eq!(config.model(ModelRole::Strong), "qwen");
        assert_eq!(config.api_key.as_deref(), Some("key"));
        assert_eq!(config.embed_base_url, "http://127.0.0.1:9000/v1");
        assert_eq!(config.embed_model, "bge-m3");
        assert_eq!(config.embed_api_key, None);
    }

    #[test]
    fn rejects_a_non_http_endpoint() {
        assert!(
            LlmConfig::from_lookup(lookup(&[
                ("LIBRIS_LLM_BASE_URL", "127.0.0.1:8080"),
                ("LIBRIS_LLM_MODEL", "qwen"),
            ]))
            .is_err()
        );
    }
}
