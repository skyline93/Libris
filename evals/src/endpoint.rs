//! The model endpoint an end-to-end run talks to.

use super::cassette::{self, Cassette, Mode, Shared};
use super::run::Source;
use super::server;

/// The model endpoint a run talks to.
pub struct Endpoint {
    pub llm_base: String,
    pub label: String,
    pub shared: Option<std::sync::Arc<Shared>>,
    pub cassette: Option<String>,
}

impl Endpoint {
    pub async fn start(source: &Source) -> Result<Self, String> {
        let (recorded, mode, label, cassette) = match source {
            Source::Live(upstream) => {
                return Ok(Self {
                    llm_base: upstream.clone(),
                    label: format!("live {upstream}"),
                    shared: None,
                    cassette: None,
                });
            }
            Source::Replay(path) => {
                let cassette = Cassette::load(path)?;
                (
                    cassette,
                    Mode::Replay,
                    format!("cassette replay {}", path.display()),
                    Some(path.display().to_string()),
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
        })
    }

    #[must_use]
    pub fn models(&self) -> (Option<String>, Option<String>) {
        self.shared.as_ref().map_or((None, None), |shared| {
            let cassette = shared.cassette.lock().expect("cassette lock");
            (
                Some(cassette.chat_model.clone()),
                Some(cassette.embed_model.clone()),
            )
        })
    }

    #[must_use]
    pub fn prompt_hash(&self) -> Option<String> {
        self.shared
            .as_ref()
            .map(|shared| shared.cassette.lock().expect("cassette lock").prompt_hash())
    }
}
