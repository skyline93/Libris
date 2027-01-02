//! The model endpoint an end-to-end run talks to.

use super::cassette::{self, Cassette, Mode, Shared};
use super::run::Source;
use super::server;

/// The model names the deterministic stand-in answers under.
const CASSETTE_CHAT_MODEL: &str = "cassette-chat";
const CASSETTE_EMBED_MODEL: &str = "cassette-embed";

/// The model endpoint a run talks to.
pub struct Endpoint {
    pub llm_base: String,
    pub label: String,
    pub shared: Option<std::sync::Arc<Shared>>,
    pub cassette: Option<String>,
    chat_model: String,
    embed_model: String,
}

impl Endpoint {
    /// Start the endpoint a run talks to.
    ///
    /// A live or recorded run asks the upstream for the models the caller
    /// names; a replay answers with the names the cassette recorded.
    pub async fn start(
        source: &Source,
        chat_model: Option<String>,
        embed_model: Option<String>,
    ) -> Result<Self, String> {
        let named_chat = || {
            chat_model
                .clone()
                .unwrap_or_else(|| CASSETTE_CHAT_MODEL.to_owned())
        };
        let named_embed = || {
            embed_model
                .clone()
                .unwrap_or_else(|| CASSETTE_EMBED_MODEL.to_owned())
        };
        let (recorded, mode, label, cassette, chat_model, embed_model) = match source {
            Source::Live(upstream) => {
                return Ok(Self {
                    llm_base: upstream.clone(),
                    label: format!("live {upstream}"),
                    shared: None,
                    cassette: None,
                    chat_model: named_chat(),
                    embed_model: named_embed(),
                });
            }
            Source::Replay(path) => {
                let cassette = Cassette::load(path)?;
                let chat = if cassette.chat_model.is_empty() {
                    named_chat()
                } else {
                    cassette.chat_model.clone()
                };
                let embed = if cassette.embed_model.is_empty() {
                    named_embed()
                } else {
                    cassette.embed_model.clone()
                };
                (
                    cassette,
                    Mode::Replay,
                    format!("cassette replay {}", path.display()),
                    Some(path.display().to_string()),
                    chat,
                    embed,
                )
            }
            Source::Record { upstream, path } => {
                let cassette = if path.is_file() {
                    Cassette::load(path)?
                } else {
                    Cassette {
                        note: format!("recorded from {upstream}"),
                        ..Cassette::default()
                    }
                };
                (
                    cassette,
                    Mode::Record {
                        upstream: upstream.clone(),
                        path: path.clone(),
                    },
                    format!("recorded from {upstream}"),
                    Some(path.display().to_string()),
                    named_chat(),
                    named_embed(),
                )
            }
        };
        let shared = Shared::new(recorded, mode);
        let port = server::free_port();
        let listener = tokio::net::TcpListener::bind(("127.0.0.1", port))
            .await
            .map_err(|error| format!("could not bind the cassette endpoint: {error}"))?;
        let router = cassette::router(shared.clone());
        tokio::spawn(async move {
            let _ = axum::serve(listener, router).await;
        });
        Ok(Self {
            llm_base: format!("http://127.0.0.1:{port}/v1"),
            label,
            shared: Some(shared),
            cassette,
            chat_model,
            embed_model,
        })
    }

    /// The chat and embedding model names a run asks for.
    #[must_use]
    pub fn models(&self) -> (Option<String>, Option<String>) {
        (
            Some(self.chat_model.clone()),
            Some(self.embed_model.clone()),
        )
    }

    /// The model names the server is started with.
    #[must_use]
    pub fn server_models(&self) -> (&str, &str) {
        (&self.chat_model, &self.embed_model)
    }

    #[must_use]
    pub fn prompt_hash(&self) -> Option<String> {
        self.shared
            .as_ref()
            .map(|shared| shared.cassette.lock().expect("cassette lock").prompt_hash())
    }
}
