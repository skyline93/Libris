//! Single-user authentication: a password, browser sessions and bearer tokens.
//!
//! There is no user table and no registration. The server holds one password
//! hash, created either from `LIBRIS_PASSWORD` at first start or through the
//! one-time setup code printed to the log.

mod csrf;
mod limiter;
mod password;
mod routes;
mod secret;
mod session;
mod token;

use std::sync::{Arc, Mutex};

use axum::extract::Request;
use axum::http::Method;
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};

use crate::db::Db;
use crate::error::{AppError, Result};
use crate::state::{AppState, now_ms};

pub use csrf::guard as csrf_guard;
pub use routes::{protected_router, public_router};
pub use token::Scope;

use limiter::LoginLimiter;
use password::SetupCode;

/// How long a setup code stays valid after the server prints it.
const SETUP_CODE_TTL_MS: i64 = 15 * 60 * 1000;
/// Session lifetime: thirty days of inactivity is not tracked separately, the
/// session simply expires thirty days after login.
const SESSION_TTL_MS: i64 = 30 * 24 * 60 * 60 * 1000;

/// Who made the request, as established by [`require`].
#[derive(Debug, Clone)]
pub enum Caller {
    /// A browser holding a session cookie.
    Session {
        /// Session id, for logout.
        id: String,
    },
    /// A token from `Authorization: Bearer`, limited to its scopes.
    Token {
        /// Token id, for `last_used_at`.
        id: String,
        /// Scopes granted to the token.
        scopes: Vec<Scope>,
    },
}

impl Caller {
    /// Whether the caller may perform a request with this method.
    #[must_use]
    pub fn allows(&self, method: &Method, path: &str) -> bool {
        match self {
            Self::Session { .. } => true,
            Self::Token { scopes, .. } => {
                let needed = if path.starts_with("/api/ai/") {
                    Scope::Ai
                } else if matches!(*method, Method::GET | Method::HEAD | Method::OPTIONS) {
                    Scope::Read
                } else {
                    Scope::Write
                };
                scopes.contains(&needed)
            }
        }
    }
}

/// Authentication state shared by every request.
#[derive(Clone)]
pub struct Auth {
    db: Db,
    setup: Arc<Mutex<Option<SetupCode>>>,
    limiter: Arc<Mutex<LoginLimiter>>,
}

impl Auth {
    /// Build the auth state and finish first-run setup.
    ///
    /// When the database has no password yet, `LIBRIS_PASSWORD` is hashed and
    /// stored. Without it, a one-time setup code is generated and logged; the
    /// code is single-use and expires after [`SETUP_CODE_TTL_MS`].
    ///
    /// # Errors
    ///
    /// Returns an error when the database cannot be read or the environment
    /// password is unusable.
    pub fn new(db: Db) -> Result<Self> {
        let auth = Self {
            db,
            setup: Arc::new(Mutex::new(None)),
            limiter: Arc::new(Mutex::new(LoginLimiter::default())),
        };
        if !auth.initialized()? {
            auth.first_run()?;
        }
        Ok(auth)
    }

    /// Whether a password has been set.
    ///
    /// # Errors
    ///
    /// Returns an error when the database cannot be read.
    pub fn initialized(&self) -> Result<bool> {
        let conn = self.db.conn()?;
        let found: Option<i64> = conn
            .query_row("SELECT 1 FROM auth WHERE id = 1", [], |row| row.get(0))
            .ok();
        Ok(found.is_some())
    }

    fn first_run(&self) -> Result<()> {
        match std::env::var("LIBRIS_PASSWORD") {
            Ok(value) if !value.is_empty() => {
                password::validate(&value)?;
                self.write_password(&value)?;
                tracing::info!("password set from LIBRIS_PASSWORD");
            }
            _ => {
                let code = SetupCode::generate(now_ms(), SETUP_CODE_TTL_MS);
                tracing::warn!(
                    code = %code.code,
                    "first start: open the web client and enter this one-time setup code \
                     with a new password; it expires in 15 minutes"
                );
                *self.setup.lock().expect("setup lock") = Some(code);
            }
        }
        Ok(())
    }

    /// Store a new password, replacing any existing one.
    pub fn write_password(&self, plain: &str) -> Result<()> {
        let hash = password::hash(plain)?;
        let now = now_ms();
        let conn = self.db.conn()?;
        conn.execute(
            "INSERT INTO auth (id, pass_hash, created_at, updated_at) VALUES (1, ?1, ?2, ?2)
             ON CONFLICT(id) DO UPDATE SET pass_hash = excluded.pass_hash,
                                           updated_at = excluded.updated_at",
            rusqlite::params![hash, now],
        )?;
        Ok(())
    }

    /// The stored password hash, if a password has been set.
    ///
    /// # Errors
    ///
    /// Returns an error when the database cannot be read.
    pub fn stored_hash(&self) -> Result<Option<String>> {
        let conn = self.db.conn()?;
        Ok(conn
            .query_row("SELECT pass_hash FROM auth WHERE id = 1", [], |row| {
                row.get(0)
            })
            .ok())
    }

    /// Create a session and return the raw cookie value.
    ///
    /// # Errors
    ///
    /// Returns an error when the session cannot be stored.
    pub fn create_session(&self, user_agent: Option<&str>) -> Result<String> {
        let conn = self.db.conn()?;
        session::create(&conn, now_ms(), SESSION_TTL_MS, user_agent)
    }

    /// Resolve a session cookie value to a session id, touching `last_seen_at`.
    ///
    /// # Errors
    ///
    /// Returns an error when the session cannot be read.
    pub fn session(&self, raw: &str) -> Result<Option<String>> {
        let conn = self.db.conn()?;
        session::authenticate(&conn, raw, now_ms())
    }

    /// Revoke one session.
    pub fn revoke_session(&self, raw: &str) -> Result<()> {
        let conn = self.db.conn()?;
        session::revoke(&conn, raw)
    }

    /// Revoke every session, for example after a password change.
    pub fn revoke_sessions(&self) -> Result<()> {
        let conn = self.db.conn()?;
        session::revoke_all(&conn)
    }

    /// Resolve a bearer token to its id and scopes, touching `last_used_at`.
    ///
    /// # Errors
    ///
    /// Returns an error when the token cannot be read.
    pub fn token(&self, raw: &str) -> Result<Option<(String, Vec<Scope>)>> {
        let conn = self.db.conn()?;
        token::authenticate(&conn, raw, now_ms())
    }

    /// The shared login failure limiter.
    #[must_use]
    pub fn limiter(&self) -> &Mutex<LoginLimiter> {
        &self.limiter
    }

    /// Check and consume the one-time setup code.
    ///
    /// # Errors
    ///
    /// Returns `403` when no code is pending and `410` when it expired.
    pub fn take_setup_code(&self, submitted: &str) -> Result<()> {
        let mut guard = self.setup.lock().expect("setup lock");
        let Some(code) = guard.as_ref() else {
            return Err(AppError::forbidden(
                "setup_closed",
                "no setup code is pending",
            ));
        };
        if !code.is_valid_at(now_ms()) {
            *guard = None;
            return Err(AppError::Request {
                status: axum::http::StatusCode::GONE,
                code: "setup_expired",
                message: "the setup code expired; restart the server to get a new one".into(),
            });
        }
        if !code.matches(submitted) {
            return Err(AppError::forbidden(
                "setup_invalid",
                "the setup code is wrong",
            ));
        }
        *guard = None;
        Ok(())
    }
}

/// Middleware that rejects requests without valid credentials.
///
/// The caller is left in the request extensions for handlers that need it.
pub async fn require(
    axum::extract::State(state): axum::extract::State<AppState>,
    mut request: Request,
    next: Next,
) -> Response {
    let caller = match identify(&state, &request) {
        Ok(caller) => caller,
        Err(error) => return error.into_response(),
    };
    if !caller.allows(request.method(), request.uri().path()) {
        return AppError::forbidden("insufficient_scope", "no").into_response();
    }
    request.extensions_mut().insert(caller);
    next.run(request).await
}

fn identify(state: &AppState, request: &Request) -> Result<Caller> {
    if let Some(raw) = bearer(request) {
        return match state.auth.token(raw)? {
            Some((id, scopes)) => Ok(Caller::Token { id, scopes }),
            None => Err(AppError::unauthenticated()),
        };
    }
    if let Some(raw) = session_cookie(request) {
        return match state.auth.session(&raw)? {
            Some(id) => Ok(Caller::Session { id }),
            None => Err(AppError::unauthenticated()),
        };
    }
    Err(AppError::unauthenticated())
}

fn bearer(request: &Request) -> Option<&str> {
    let value = request
        .headers()
        .get(axum::http::header::AUTHORIZATION)?
        .to_str()
        .ok()?;
    let token = value
        .strip_prefix("Bearer ")
        .or_else(|| value.strip_prefix("bearer "))?;
    let token = token.trim();
    (!token.is_empty()).then_some(token)
}

fn session_cookie(request: &Request) -> Option<String> {
    let jar = axum_extra::extract::CookieJar::from_headers(request.headers());
    jar.get(session::COOKIE_NAME)
        .map(|cookie| cookie.value().to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tokens_need_the_scope_their_method_implies() {
        let read_only = Caller::Token {
            id: "t".into(),
            scopes: vec![Scope::Read],
        };
        assert!(read_only.allows(&Method::GET, "/api/books"));
        assert!(!read_only.allows(&Method::POST, "/api/books"));
        assert!(!read_only.allows(&Method::POST, "/api/ai/chat"));
        let writer = Caller::Token {
            id: "t".into(),
            scopes: vec![Scope::Read, Scope::Write],
        };
        assert!(writer.allows(&Method::DELETE, "/api/books"));
        assert!(!writer.allows(&Method::POST, "/api/ai/chat"));
        let ai = Caller::Token {
            id: "a".into(),
            scopes: vec![Scope::Ai],
        };
        assert!(ai.allows(&Method::POST, "/api/ai/chat"));
        let session = Caller::Session { id: "s".into() };
        assert!(session.allows(&Method::PATCH, "/api/books"));
    }
}
