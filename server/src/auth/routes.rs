//! Authentication endpoints: setup, login, logout, password and tokens.

use axum::Json;
use axum::extract::{Extension, FromRequestParts, Path, State};
use axum::http::{HeaderMap, request::Parts};
use axum::routing::{get, post, put};
use axum::{Router, response::IntoResponse};
use axum_extra::extract::CookieJar;
use serde::{Deserialize, Serialize};

use super::session::{self, COOKIE_NAME};
use super::{Caller, SESSION_TTL_MS, Scope, password};
use crate::error::{AppError, Result};
use crate::state::{AppState, now_ms};

/// Public auth routes: reachable without credentials.
pub fn public_router() -> Router<AppState> {
    Router::new()
        .route("/status", get(status))
        .route("/setup", post(setup))
        .route("/login", post(login))
        .route("/logout", post(logout))
}

/// Auth routes that need a signed-in browser session.
pub fn protected_router() -> Router<AppState> {
    Router::new()
        .route("/password", put(change_password))
        .route("/tokens", get(list_tokens).post(create_token))
        .route("/tokens/{id}", axum::routing::delete(revoke_token))
}

/// What the client learns about authentication before showing a form.
#[derive(Debug, Serialize)]
pub struct AuthStatus {
    /// Whether a password has been set.
    pub initialized: bool,
    /// Whether this request carries a valid session.
    pub authenticated: bool,
}

#[derive(Debug, Deserialize)]
struct SetupRequest {
    code: String,
    password: String,
}

#[derive(Debug, Deserialize)]
struct LoginRequest {
    password: String,
}

#[derive(Debug, Deserialize)]
struct ChangePasswordRequest {
    current_password: String,
    new_password: String,
}

#[derive(Debug, Deserialize)]
struct CreateTokenRequest {
    name: String,
    scopes: Vec<String>,
}

async fn status(State(state): State<AppState>, jar: CookieJar) -> Result<Json<AuthStatus>> {
    let authenticated = match jar.get(COOKIE_NAME) {
        Some(cookie) => state.auth.session(cookie.value())?.is_some(),
        None => false,
    };
    Ok(Json(AuthStatus {
        initialized: state.auth.initialized()?,
        authenticated,
    }))
}

async fn setup(
    State(state): State<AppState>,
    headers: HeaderMap,
    jar: CookieJar,
    Json(body): Json<SetupRequest>,
) -> Result<(CookieJar, Json<AuthStatus>)> {
    if state.auth.initialized()? {
        return Err(AppError::conflict(
            "already_initialized",
            "a password is already set",
        ));
    }
    password::validate(&body.password)?;
    state.auth.take_setup_code(&body.code)?;
    state.auth.write_password(&body.password)?;
    let raw = state.auth.create_session(user_agent(&headers).as_deref())?;
    let jar = jar.add(session::cookie(
        &raw,
        secure(&state, &headers),
        SESSION_TTL_MS,
    ));
    Ok((
        jar,
        Json(AuthStatus {
            initialized: true,
            authenticated: true,
        }),
    ))
}

async fn login(
    State(state): State<AppState>,
    headers: HeaderMap,
    client: ClientKey,
    jar: CookieJar,
    Json(body): Json<LoginRequest>,
) -> Result<(CookieJar, Json<AuthStatus>)> {
    let some_hash = state.auth.stored_hash()?;
    let Some(stored) = some_hash else {
        return Err(AppError::conflict(
            "setup_required",
            "the server has no password yet",
        ));
    };
    let key = client.0;
    let now = now_ms();
    if let Some(seconds) = state
        .auth
        .limiter()
        .lock()
        .expect("limiter lock")
        .retry_after(&key, now)
    {
        return Err(AppError::Request {
            status: axum::http::StatusCode::TOO_MANY_REQUESTS,
            code: "too_many_attempts",
            message: format!("too many attempts; try again in {seconds} seconds"),
        });
    }

    let candidate = body.password;
    let ok = tokio::task::spawn_blocking(move || password::verify(&candidate, &stored))
        .await
        .map_err(|error| AppError::internal("password_verify", error.to_string()))??;
    if !ok {
        state
            .auth
            .limiter()
            .lock()
            .expect("limiter lock")
            .record_failure(&key, now);
        return Err(AppError::Request {
            status: axum::http::StatusCode::UNAUTHORIZED,
            code: "invalid_credentials",
            message: "the password is wrong".to_owned(),
        });
    }
    state
        .auth
        .limiter()
        .lock()
        .expect("limiter lock")
        .reset(&key);

    let raw = state.auth.create_session(user_agent(&headers).as_deref())?;
    let jar = jar.add(session::cookie(
        &raw,
        secure(&state, &headers),
        SESSION_TTL_MS,
    ));
    Ok((
        jar,
        Json(AuthStatus {
            initialized: true,
            authenticated: true,
        }),
    ))
}

async fn logout(
    State(state): State<AppState>,
    headers: HeaderMap,
    jar: CookieJar,
) -> Result<impl IntoResponse> {
    if let Some(cookie) = jar.get(COOKIE_NAME) {
        state.auth.revoke_session(cookie.value())?;
    }
    Ok(jar.add(session::clear_cookie(secure(&state, &headers))))
}

async fn change_password(
    State(state): State<AppState>,
    caller: Extension<Caller>,
    headers: HeaderMap,
    jar: CookieJar,
    Json(body): Json<ChangePasswordRequest>,
) -> Result<impl IntoResponse> {
    if !matches!(*caller, Caller::Session { .. }) {
        return Err(AppError::forbidden(
            "session_required",
            "changing the password needs a browser session",
        ));
    }
    let stored = state
        .auth
        .stored_hash()?
        .ok_or_else(|| AppError::conflict("setup_required", "the server has no password yet"))?;
    let current = body.current_password;
    let ok = tokio::task::spawn_blocking(move || password::verify(&current, &stored))
        .await
        .map_err(|error| AppError::internal("password_verify", error.to_string()))??;
    if !ok {
        return Err(AppError::Request {
            status: axum::http::StatusCode::UNAUTHORIZED,
            code: "invalid_credentials",
            message: "the current password is wrong".to_owned(),
        });
    }
    password::validate(&body.new_password)?;
    state.auth.write_password(&body.new_password)?;
    state.auth.revoke_sessions()?;
    let secure = secure(&state, &headers);
    Ok(jar.add(session::clear_cookie(secure)))
}

async fn list_tokens(
    State(state): State<AppState>,
    caller: Extension<Caller>,
) -> Result<Json<Vec<super::token::TokenSummary>>> {
    require_session(&caller)?;
    let conn = state.db.conn()?;
    Ok(Json(super::token::list(&conn)?))
}

async fn create_token(
    State(state): State<AppState>,
    caller: Extension<Caller>,
    Json(body): Json<CreateTokenRequest>,
) -> Result<Json<super::token::CreatedToken>> {
    require_session(&caller)?;
    let scopes = body
        .scopes
        .iter()
        .map(|name| {
            Scope::parse(name).ok_or_else(|| {
                AppError::bad_request("invalid_scopes", format!("unknown scope: {name}"))
            })
        })
        .collect::<Result<Vec<_>>>()?;
    let conn = state.db.conn()?;
    Ok(Json(super::token::create(
        &conn,
        &body.name,
        &scopes,
        now_ms(),
    )?))
}

async fn revoke_token(
    State(state): State<AppState>,
    caller: Extension<Caller>,
    Path(id): Path<String>,
) -> Result<impl IntoResponse> {
    require_session(&caller)?;
    let conn = state.db.conn()?;
    super::token::revoke(&conn, &id, now_ms())?;
    Ok(axum::http::StatusCode::NO_CONTENT)
}

fn require_session(caller: &Caller) -> Result<()> {
    if matches!(caller, Caller::Session { .. }) {
        Ok(())
    } else {
        Err(AppError::forbidden(
            "session_required",
            "managing tokens needs a browser session",
        ))
    }
}

fn user_agent(headers: &HeaderMap) -> Option<String> {
    headers
        .get(axum::http::header::USER_AGENT)
        .and_then(|value| value.to_str().ok())
        .map(ToOwned::to_owned)
}

/// Whether the session cookie should carry `Secure`.
fn secure(state: &AppState, headers: &HeaderMap) -> bool {
    let canonical_is_https = state
        .config
        .canonical_origin
        .as_deref()
        .is_some_and(|origin| origin.starts_with("https://"));
    let forwarded_https = headers
        .get("x-forwarded-proto")
        .and_then(|value| value.to_str().ok())
        .is_some_and(|value| value.eq_ignore_ascii_case("https"));
    canonical_is_https || forwarded_https
}

/// Address the request came from, used to key the login limiter. Requests
/// that did not travel through the TCP listener (tests, in-process calls) all
/// share the `local` bucket.
struct ClientKey(String);

impl<S: Send + Sync> FromRequestParts<S> for ClientKey {
    type Rejection = std::convert::Infallible;

    #[allow(clippy::unused_async_trait_impl)] // the trait requires an async signature
    async fn from_request_parts(
        parts: &mut Parts,
        _state: &S,
    ) -> std::result::Result<Self, Self::Rejection> {
        let key = parts
            .extensions
            .get::<axum::extract::ConnectInfo<std::net::SocketAddr>>()
            .map_or_else(|| "local".to_owned(), |info| info.0.ip().to_string());
        Ok(Self(key))
    }
}
