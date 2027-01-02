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
mod tests {
    use super::*;
    use axum::Router;
    use axum::extract::State;
    use axum::response::IntoResponse;
    use axum::routing::post;
    use serde_json::json;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};

    #[derive(Default)]
    struct Mock {
        chat_calls: AtomicUsize,
        embed_calls: AtomicUsize,
        fail_chat: AtomicUsize,
        last_chat: std::sync::Mutex<Option<Value>>,
    }

    async fn chat(State(mock): State<Arc<Mock>>, body: String) -> axum::response::Response {
        let calls = mock.chat_calls.fetch_add(1, Ordering::SeqCst) + 1;
        if calls <= mock.fail_chat.load(Ordering::SeqCst) {
            return axum::response::IntoResponse::into_response((
                axum::http::StatusCode::TOO_MANY_REQUESTS,
                "slow down",
            ));
        }
        *mock.last_chat.lock().expect("lock") = serde_json::from_str(&body).ok();
        axum::Json(json!({
            "model": "mock-model",
            "choices": [{ "message": { "role": "assistant", "content": "{\"answer\":\"ok\"}" } }],
            "usage": { "prompt_tokens": 7, "completion_tokens": 3 }
        }))
        .into_response()
    }

    async fn embed(State(mock): State<Arc<Mock>>) -> axum::Json<Value> {
        mock.embed_calls.fetch_add(1, Ordering::SeqCst);
        axum::Json(json!({
            "model": "mock-embed",
            "data": [
                { "index": 1, "embedding": [0.2, 0.2] },
                { "index": 0, "embedding": [0.1, 0.1] }
            ],
            "usage": { "prompt_tokens": 9 }
        }))
    }

    async fn server() -> (String, Arc<Mock>) {
        let mock = Arc::new(Mock::default());
        let router = Router::new()
            .route("/v1/chat/completions", post(chat))
            .route("/v1/embeddings", post(embed))
            .with_state(mock.clone());
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("bind");
        let address = listener.local_addr().expect("addr");
        tokio::spawn(async move {
            let _ = axum::serve(listener, router).await;
        });
        (format!("http://{address}/v1"), mock)
    }

    fn config(base: &str) -> LlmConfig {
        LlmConfig {
            chat_base_url: base.to_owned(),
            api_key: Some("key".to_owned()),
            default_model: "default-model".to_owned(),
            fast_model: "fast-model".to_owned(),
            mid_model: "mid-model".to_owned(),
            strong_model: "strong-model".to_owned(),
            embed_base_url: base.to_owned(),
            embed_api_key: None,
            embed_model: "bge-m3".to_owned(),
        }
    }

    fn fast() -> RetryPolicy {
        RetryPolicy {
            attempts: 3,
            base_delay: Duration::from_millis(1),
        }
    }

    #[tokio::test]
    async fn generate_and_embed_round_trip() {
        let (base, mock) = server().await;
        let client = OpenAiCompat::with_retry(config(&base), reqwest::Client::new(), fast());
        let request = GenerateRequest {
            role: super::super::ModelRole::Fast,
            stage: "test".to_owned(),
            messages: messages("system", "hello"),
            temperature: 0.2,
            json: true,
        };
        let generated = client.generate(&request).await.expect("generate");
        assert_eq!(generated.text, "{\"answer\":\"ok\"}");
        assert_eq!(generated.model, "mock-model");
        assert_eq!(generated.usage.input_tokens, 7);
        assert_eq!(generated.usage.output_tokens, 3);

        let body = mock.last_chat.lock().expect("lock").clone().expect("body");
        assert_eq!(body["model"], "fast-model");
        assert_eq!(body["response_format"]["type"], "json_object");

        let embedded = client
            .embed(&["a".to_owned(), "b".to_owned()])
            .await
            .expect("embed");
        assert_eq!(embedded.vectors, vec![vec![0.1, 0.1], vec![0.2, 0.2]]);
        assert_eq!(embedded.model, "mock-embed");
        assert_eq!(embedded.usage.input_tokens, 9);
        assert_eq!(mock.embed_calls.load(Ordering::SeqCst), 1);
    }

    #[tokio::test]
    async fn retries_a_rate_limited_call() {
        let (base, mock) = server().await;
        mock.fail_chat.store(1, Ordering::SeqCst);
        let client = OpenAiCompat::with_retry(config(&base), reqwest::Client::new(), fast());
        let request = GenerateRequest::new(super::super::ModelRole::Strong, "test", Vec::new());
        client.generate(&request).await.expect("generate");
        assert_eq!(mock.chat_calls.load(Ordering::SeqCst), 2);
    }

    #[tokio::test]
    async fn gives_up_after_the_retry_budget() {
        let (base, mock) = server().await;
        mock.fail_chat.store(99, Ordering::SeqCst);
        let client = OpenAiCompat::with_retry(config(&base), reqwest::Client::new(), fast());
        let request = GenerateRequest::new(super::super::ModelRole::Strong, "test", Vec::new());
        let error = client.generate(&request).await.expect_err("fails");
        assert!(matches!(error, LlmError::RateLimited));
        assert_eq!(mock.chat_calls.load(Ordering::SeqCst), 3);
    }

    #[tokio::test]
    async fn rejects_an_answer_without_content() {
        let mock = Arc::new(Mock::default());
        let router = Router::new()
            .route(
                "/v1/chat/completions",
                post(|| async { axum::Json(json!({ "choices": [] })) }),
            )
            .with_state(mock);
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("bind");
        let address = listener.local_addr().expect("addr");
        tokio::spawn(async move {
            let _ = axum::serve(listener, router).await;
        });
        let client = OpenAiCompat::with_retry(
            config(&format!("http://{address}/v1")),
            reqwest::Client::new(),
            fast(),
        );
        let request = GenerateRequest::new(super::super::ModelRole::Strong, "test", Vec::new());
        assert!(matches!(
            client.generate(&request).await,
            Err(LlmError::BadResponse(_))
        ));
    }
}
