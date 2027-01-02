//! An OpenAI-compatible chat and embedding client.
//!
//! Covers `OpenAI`, `DeepSeek`, `Ollama`, `vLLM`, `LM Studio` and anything else that
//! speaks the same wire format. Only this file knows the HTTP shape.

use std::time::Duration;

use futures_util::future::BoxFuture;
use serde::Deserialize;
use serde_json::{Value, json};

use super::{Embedded, GenerateRequest, Generated, LlmConfig, LlmError, Provider, Usage};

/// How often and how long to retry a transient failure.
#[derive(Debug, Clone, Copy)]
pub struct RetryPolicy {
    /// Total attempts, including the first one.
    pub attempts: u32,
    /// Delay before the second attempt; doubles for each further attempt.
    pub base_delay: Duration,
}

impl Default for RetryPolicy {
    fn default() -> Self {
        Self {
            attempts: 3,
            base_delay: Duration::from_millis(250),
        }
    }
}

/// A client for one OpenAI-compatible endpoint.
pub struct OpenAiCompat {
    client: reqwest::Client,
    chat_url: String,
    embed_url: String,
    chat_key: Option<String>,
    embed_key: Option<String>,
    config: LlmConfig,
    retry: RetryPolicy,
}

impl OpenAiCompat {
    /// Build a client from configuration.
    ///
    /// # Errors
    ///
    /// Returns an error when the HTTP client cannot be created.
    pub fn new(config: LlmConfig) -> Result<Self, LlmError> {
        let client = reqwest::Client::builder()
            .timeout(Duration::from_secs(120))
            .build()
            .map_err(|error| LlmError::Unreachable(error.to_string()))?;
        Ok(Self::with_retry(config, client, RetryPolicy::default()))
    }

    /// Build a client with an explicit retry policy, for tests.
    #[must_use]
    pub fn with_retry(config: LlmConfig, client: reqwest::Client, retry: RetryPolicy) -> Self {
        let chat_url = format!("{}/chat/completions", config.chat_base_url);
        let embed_url = format!("{}/embeddings", config.embed_base_url);
        Self {
            client,
            chat_url,
            embed_url,
            chat_key: config.api_key.clone(),
            embed_key: config.embed_api_key.clone(),
            config,
            retry,
        }
    }

    async fn post<R: for<'de> Deserialize<'de>>(
        &self,
        url: &str,
        key: Option<&str>,
        body: &Value,
        timeout: Duration,
    ) -> Result<R, LlmError> {
        let mut last_error = None;
        for attempt in 0..self.retry.attempts.max(1) {
            if attempt > 0 {
                tokio::time::sleep(self.delay(attempt)).await;
            }
            let mut request = self.client.post(url).timeout(timeout).json(body);
            if let Some(key) = key {
                request = request.bearer_auth(key);
            }
            let response = match request.send().await {
                Ok(response) => response,
                Err(error) => {
                    last_error = Some(LlmError::Unreachable(error.to_string()));
                    continue;
                }
            };
            let status = response.status();
            if status.is_success() {
                return response
                    .json::<R>()
                    .await
                    .map_err(|error| LlmError::BadResponse(error.to_string()));
            }
            let message = response
                .text()
                .await
                .unwrap_or_default()
                .chars()
                .take(300)
                .collect::<String>();
            let retryable = status.as_u16() == 429 || status.is_server_error();
            last_error = Some(if status.as_u16() == 429 {
                LlmError::RateLimited
            } else {
                LlmError::Upstream {
                    status: status.as_u16(),
                    message,
                }
            });
            if !retryable {
                break;
            }
        }
        Err(last_error.unwrap_or(LlmError::RateLimited))
    }

    fn delay(&self, attempt: u32) -> Duration {
        let factor = 1_u32 << attempt.min(4);
        self.retry.base_delay.saturating_mul(factor)
    }
}

impl Provider for OpenAiCompat {
    fn generate<'a>(
        &'a self,
        request: &'a GenerateRequest,
    ) -> BoxFuture<'a, Result<Generated, LlmError>> {
        Box::pin(async move {
            let model = self.config.model(request.role);
            let messages = request
                .messages
                .iter()
                .map(|message| json!({ "role": message.role, "content": message.content }))
                .collect::<Vec<_>>();
            let mut body = json!({
                "model": model,
                "messages": messages,
                "temperature": request.temperature,
            });
            if request.json {
                body["response_format"] = json!({ "type": "json_object" });
            }
            let response: ChatResponse = self
                .post(
                    &self.chat_url,
                    self.chat_key.as_deref(),
                    &body,
                    Duration::from_secs(120),
                )
                .await?;
            let content = response
                .choices
                .first()
                .and_then(|choice| choice.message.content.clone())
                .filter(|content| !content.trim().is_empty())
                .ok_or_else(|| LlmError::BadResponse("no message content".to_owned()))?;
            Ok(Generated {
                text: content,
                model: response.model.unwrap_or_else(|| model.to_owned()),
                usage: response.usage.map_or_else(Usage::default, |usage| Usage {
                    input_tokens: usage.prompt_tokens.unwrap_or(0),
                    output_tokens: usage.completion_tokens.unwrap_or(0),
                }),
            })
        })
    }

    fn embed<'a>(&'a self, texts: &'a [String]) -> BoxFuture<'a, Result<Embedded, LlmError>> {
        Box::pin(async move {
            if texts.is_empty() {
                return Ok(Embedded {
                    vectors: Vec::new(),
                    model: self.config.embed_model.clone(),
                    usage: Usage::default(),
                });
            }
            let body = json!({ "model": self.config.embed_model, "input": texts });
            let response: EmbeddingResponse = self
                .post(
                    &self.embed_url,
                    self.embed_key.as_deref(),
                    &body,
                    Duration::from_secs(60),
                )
                .await?;
            let mut data = response.data;
            data.sort_by_key(|row| row.index);
            let vectors = data
                .into_iter()
                .map(|row| row.embedding)
                .collect::<Vec<_>>();
            if vectors.len() != texts.len() {
                return Err(LlmError::BadResponse(format!(
                    "expected {} vectors, got {}",
                    texts.len(),
                    vectors.len()
                )));
            }
            Ok(Embedded {
                vectors,
                model: response
                    .model
                    .unwrap_or_else(|| self.config.embed_model.clone()),
                usage: response.usage.map_or_else(Usage::default, |usage| Usage {
                    input_tokens: usage.prompt_tokens.unwrap_or(0),
                    output_tokens: 0,
                }),
            })
        })
    }

    fn embedding_model(&self) -> &str {
        &self.config.embed_model
    }

    fn model_name(&self, role: super::ModelRole) -> &str {
        self.config.model(role)
    }
}

#[derive(Debug, Deserialize)]
struct ChatResponse {
    model: Option<String>,
    #[serde(default)]
    choices: Vec<Choice>,
    usage: Option<ChatUsage>,
}

#[derive(Debug, Deserialize)]
struct Choice {
    message: ChatMessage,
}

#[derive(Debug, Deserialize)]
struct ChatMessage {
    content: Option<String>,
}

#[derive(Debug, Deserialize)]
struct ChatUsage {
    prompt_tokens: Option<u64>,
    completion_tokens: Option<u64>,
}

#[derive(Debug, Deserialize)]
struct EmbeddingResponse {
    model: Option<String>,
    #[serde(default)]
    data: Vec<EmbeddingRow>,
    usage: Option<EmbedUsage>,
}

#[derive(Debug, Deserialize)]
struct EmbeddingRow {
    embedding: Vec<f32>,
    #[serde(default)]
    index: usize,
}

#[derive(Debug, Deserialize)]
struct EmbedUsage {
    prompt_tokens: Option<u64>,
}

/// Message helper for tests.
#[cfg(test)]
#[must_use]
pub fn messages(system: &str, user: &str) -> Vec<super::Message> {
    vec![super::Message::system(system), super::Message::user(user)]
}

#[cfg(test)]
mod tests;
