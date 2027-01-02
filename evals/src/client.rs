//! HTTP access to a running server, through its public API only.

use serde::Deserialize;
use serde_json::json;

/// One passage as the API returns it.
#[derive(Debug, Clone, Deserialize)]
pub struct Passage {
    /// Passage id.
    pub id: String,
    /// Spine position.
    pub section_index: i64,
    /// Section path.
    pub section_href: String,
    /// Position inside the section.
    pub seq: i64,
    /// Passage text.
    pub text: String,
}

/// A client bound to one server.
pub struct Client {
    http: reqwest::Client,
    base: String,
    token: Option<String>,
}

impl Client {
    /// Build a client for a base URL such as `http://127.0.0.1:8080`.
    #[must_use]
    pub fn new(base: &str) -> Self {
        Self {
            http: reqwest::Client::new(),
            base: base.trim_end_matches('/').to_owned(),
            token: None,
        }
    }

    /// Attach a bearer token to every later request.
    #[must_use]
    pub fn with_token(mut self, token: &str) -> Self {
        self.token = Some(token.to_owned());
        self
    }

    fn request(&self, builder: reqwest::RequestBuilder) -> reqwest::RequestBuilder {
        let builder = builder.header("X-Libris-Api", "1");
        match &self.token {
            Some(token) => builder.bearer_auth(token),
            None => builder,
        }
    }

    /// Sign in and return the session cookie.
    ///
    /// # Errors
    ///
    /// Returns a message when the server refuses the credentials.
    pub async fn login(&self, secret: &str) -> Result<String, String> {
        let response = self
            .http
            .post(format!("{}/api/auth/login", self.base))
            .header("X-Libris-Request", "1")
            .json(&json!({ "password": secret }))
            .send()
            .await
            .map_err(|error| format!("login: {error}"))?;
        if !response.status().is_success() {
            return Err(format!("login: the server answered {}", response.status()));
        }
        response
            .headers()
            .get_all(reqwest::header::SET_COOKIE)
            .iter()
            .filter_map(|value| value.to_str().ok())
            .filter_map(|value| value.split(';').next())
            .find(|cookie| cookie.starts_with("libris_session="))
            .map(ToOwned::to_owned)
            .ok_or_else(|| "login: no session cookie".to_owned())
    }

    /// Create a token with read, write and ai scopes.
    ///
    /// # Errors
    ///
    /// Returns a message when the token cannot be created.
    pub async fn create_token(&self, cookie: &str) -> Result<String, String> {
        let response = self
            .http
            .post(format!("{}/api/auth/tokens", self.base))
            .header("X-Libris-Request", "1")
            .header(reqwest::header::COOKIE, cookie)
            .json(&json!({ "name": "libris-eval", "scopes": ["read", "write", "ai"] }))
            .send()
            .await
            .map_err(|error| format!("create token: {error}"))?;
        let body: serde_json::Value = response
            .json()
            .await
            .map_err(|error| format!("create token: {error}"))?;
        body["token"]
            .as_str()
            .map(ToOwned::to_owned)
            .ok_or_else(|| format!("create token: no token in {body}"))
    }

    /// Upload a book and return its id, whether or not it was already there.
    ///
    /// # Errors
    ///
    /// Returns a message when the upload fails.
    pub async fn ensure_book(&self, bytes: Vec<u8>) -> Result<String, String> {
        let response = self
            .request(
                self.http
                    .post(format!("{}/api/books?filename=eval.epub", self.base)),
            )
            .header("X-Libris-Request", "1")
            .header(reqwest::header::CONTENT_TYPE, "application/epub+zip")
            .body(bytes)
            .send()
            .await
            .map_err(|error| format!("import: {error}"))?;
        let body: serde_json::Value = response
            .json()
            .await
            .map_err(|error| format!("import: {error}"))?;
        body["id"]
            .as_str()
            .map(ToOwned::to_owned)
            .ok_or_else(|| format!("import: no id in {body}"))
    }

    /// Move the reader to a section.
    ///
    /// # Errors
    ///
    /// Returns a message when progress cannot be saved.
    pub async fn set_progress(
        &self,
        book: &str,
        section_href: &str,
        stamp: i64,
    ) -> Result<(), String> {
        let response = self
            .request(
                self.http
                    .put(format!("{}/api/books/{book}/progress", self.base)),
            )
            .header("X-Libris-Request", "1")
            .json(&json!({
                "cfi": "/6/4!/4",
                "section_href": section_href,
                "fraction": 0.1,
                "time_spent_sec": 0,
                "updated_at": stamp
            }))
            .send()
            .await
            .map_err(|error| format!("progress: {error}"))?;
        if response.status().is_success() {
            Ok(())
        } else {
            Err(format!(
                "progress: the server answered {}",
                response.status()
            ))
        }
    }

    /// Passages of one section.
    ///
    /// # Errors
    ///
    /// Returns a message when the section cannot be read.
    pub async fn passages(&self, book: &str, section: i64) -> Result<Vec<Passage>, String> {
        let response = self
            .request(self.http.get(format!(
                "{}/api/books/{book}/passages?section={section}",
                self.base
            )))
            .send()
            .await
            .map_err(|error| format!("passages: {error}"))?;
        let body: serde_json::Value = response
            .json()
            .await
            .map_err(|error| format!("passages: {error}"))?;
        serde_json::from_value(body["passages"].clone())
            .map_err(|error| format!("passages: {error}"))
    }
}
