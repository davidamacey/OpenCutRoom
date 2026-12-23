//! Sign-in and request admission.
//!
//! - Web build: one password (`CUTROOM_PASSWORD`). `POST /auth/login` compares SHA-256 digests in constant time, as the
//!   owner's web host does (`webhost/serve.mjs`), waits 1 s after a wrong password and lets one attempt run at a time.
//!   A right one creates a session: a random token in an `HttpOnly; SameSite=Strict` cookie, stored only as its hash
//!   in `sessions`, so sessions survive a restart and logout really ends one.
//! - Desktop build: `CUTROOM_ACCESS_TOKEN`. The first URL carries `?access=<token>`; that request gets a session cookie
//!   and a redirect to the same path without the token. There is no password.
//! - Web build behind a home gate (`CUTROOM_GATE_SECRET_FILE`): a request with the gate's secret in `X-Gate-Secret`
//!   and a `Remote-User` is signed in. No cookie is made: the gate adds both to every request, `WebSocket` upgrades too.
//! - `cutroom-mcp` calls `/api` with `Authorization: Bearer <api token>` (random per run).
//! - A request whose `Origin` is not this server's own address is refused (403): the engine trusts every request
//!   sent on from here, so a page elsewhere must not be able to make one (`webhost/nginx.conf`).

use std::collections::HashSet;
use std::net::{IpAddr, SocketAddr};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};
use std::time::Duration;

use axum::Json;
use axum::extract::{ConnectInfo, Request, State};
use axum::http::{Extensions, HeaderMap, HeaderName, HeaderValue, StatusCode, Uri, header};
use axum::middleware::Next;
use axum::response::{IntoResponse, Redirect, Response};
use cutroom_core::config::read_secret_file;
use cutroom_core::{Error, Secret, now_ms};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use subtle::ConstantTimeEq;

use crate::error::{ApiError, ApiResult, ErrorBody};
use crate::state::AppState;

/// The session cookie's name.
pub const SESSION_COOKIE: &str = "cutroom_session";
const SESSION_DAYS: i64 = 30;
const WRONG_PASSWORD_DELAY: Duration = Duration::from_secs(1);
const GATE_SECRET_HEADER: HeaderName = HeaderName::from_static("x-gate-secret");
const GATE_USER_HEADER: HeaderName = HeaderName::from_static("remote-user");
const MIN_GATE_SECRET: usize = 32;
/// Most peers remembered as already logged; past this, no more are.
const MAX_LOGGED_PEERS: usize = 256;

/// The variable naming the home gate's secret file. Only the web build's `cutroom serve` reads it.
pub const GATE_SECRET_FILE_VAR: &str = "CUTROOM_GATE_SECRET_FILE";

/// The home gate: a proxy that signed the person in and proves it is the gate with a shared secret.
pub struct Gate {
    secret: Secret,
    file: PathBuf,
    logged: Mutex<HashSet<Option<IpAddr>>>,
}

impl Gate {
    /// Reads the secret.
    ///
    /// # Errors
    /// [`Error::Config`] when the file cannot be read or holds fewer than 32 characters.
    pub fn from_file(file: PathBuf) -> cutroom_core::Result<Self> {
        let secret = read_secret_file(&file)
            .map_err(|e| Error::Config(format!("{GATE_SECRET_FILE_VAR} could not be read: {e}")))?;
        if secret.chars().count() < MIN_GATE_SECRET {
            return Err(Error::Config(format!(
                "{GATE_SECRET_FILE_VAR} must hold at least {MIN_GATE_SECRET} characters"
            )));
        }
        Ok(Self { secret: Secret::new(secret), file, logged: Mutex::default() })
    }

    /// The secret's file, which the assistant's tools must not read.
    #[must_use]
    pub fn file(&self) -> &Path {
        &self.file
    }

    /// Whether the gate vouches for this request. A user named without the secret is logged once per peer.
    fn admits(&self, headers: &HeaderMap, extensions: &Extensions) -> bool {
        if headers.get(GATE_USER_HEADER).is_none_or(HeaderValue::is_empty) {
            return false;
        }
        let given = headers.get(GATE_SECRET_HEADER).and_then(|v| v.to_str().ok());
        if given.is_some_and(|g| same_secret(g, self.secret.expose())) {
            return true;
        }
        let peer = extensions.get::<ConnectInfo<SocketAddr>>().map(|c| c.0.ip());
        let mut logged = self.logged.lock().unwrap_or_else(PoisonError::into_inner);
        if logged.len() < MAX_LOGGED_PEERS && logged.insert(peer) {
            tracing::warn!(?peer, "a request named a user without the gate's secret; the header is ignored");
        }
        false
    }
}

/// `POST /auth/login` body.
#[derive(Deserialize, utoipa::ToSchema)]
pub struct LoginRequest {
    /// The password.
    pub password: String,
}

/// How this server is signed in to.
#[derive(Serialize, utoipa::ToSchema)]
#[serde(rename_all = "lowercase")]
pub enum AuthMode {
    /// The web build's password.
    Password,
    /// The desktop build's one-time access token.
    Desktop,
}

/// `GET /auth/session` answer.
#[derive(Serialize, utoipa::ToSchema)]
pub struct SessionView {
    /// Whether this request carries a valid session.
    pub signed_in: bool,
    /// How to sign in.
    pub mode: AuthMode,
}

fn sha256(text: &str) -> Vec<u8> {
    Sha256::digest(text.as_bytes()).to_vec()
}

/// Constant-time comparison of two texts by their digests.
#[must_use]
pub fn same_secret(given: &str, expected: &str) -> bool {
    sha256(given).ct_eq(&sha256(expected)).into()
}

/// A new random token: 32 bytes as hex.
///
/// # Errors
/// When the operating system has no randomness to give.
pub fn new_token() -> Result<String, getrandom::Error> {
    let mut bytes = [0u8; 32];
    getrandom::fill(&mut bytes)?;
    Ok(bytes.iter().fold(String::with_capacity(64), |mut s, b| {
        use std::fmt::Write;
        let _ = write!(s, "{b:02x}");
        s
    }))
}

fn cookie_value<'a>(headers: &'a HeaderMap, name: &str) -> Option<&'a str> {
    headers
        .get_all(header::COOKIE)
        .iter()
        .filter_map(|v| v.to_str().ok())
        .flat_map(|v| v.split(';'))
        .find_map(|pair| pair.trim().strip_prefix(name).and_then(|rest| rest.strip_prefix('=')))
}

fn bearer(headers: &HeaderMap) -> Option<&str> {
    let value = headers.get(header::AUTHORIZATION)?.to_str().ok()?;
    let (scheme, token) = value.split_once(' ')?;
    scheme.eq_ignore_ascii_case("bearer").then(|| token.trim())
}

fn session_cookie(token: &str, max_age_secs: i64) -> Option<HeaderValue> {
    HeaderValue::from_str(&format!(
        "{SESSION_COOKIE}={token}; Path=/; HttpOnly; SameSite=Strict; Max-Age={max_age_secs}"
    ))
    .ok()
}

async fn start_session(state: &AppState) -> ApiResult<HeaderValue> {
    let token = new_token().map_err(|e| ApiError::internal(&e))?;
    let max_age = SESSION_DAYS * 24 * 3600;
    state.store.insert_session(sha256(&token), now_ms() + max_age * 1000).await?;
    session_cookie(&token, max_age).ok_or_else(|| ApiError::internal(&"bad cookie"))
}

async fn has_session(state: &AppState, headers: &HeaderMap) -> ApiResult<bool> {
    match cookie_value(headers, SESSION_COOKIE) {
        Some(token) if !token.is_empty() => Ok(state.store.session_valid(sha256(token)).await?),
        _ => Ok(false),
    }
}

/// Signed in by the gate, or with a session cookie.
async fn signed_in(state: &AppState, headers: &HeaderMap, extensions: &Extensions) -> ApiResult<bool> {
    if state.gate.as_ref().is_some_and(|gate| gate.admits(headers, extensions)) {
        return Ok(true);
    }
    has_session(state, headers).await
}

/// Signs in with the password.
#[utoipa::path(
    post, path = "/auth/login", tag = "auth", request_body = LoginRequest,
    responses(
        (status = 204, description = "Signed in; the session cookie is set"),
        (status = 401, description = "Wrong password", body = ErrorBody),
        (status = 404, description = "This build has no password (desktop)", body = ErrorBody),
    )
)]
pub(crate) async fn login(State(state): State<AppState>, Json(body): Json<LoginRequest>) -> ApiResult<Response> {
    let Some(password) = state.config.password.as_ref() else {
        return Err(ApiError::new(StatusCode::NOT_FOUND, "no_password", "This app is opened without a password."));
    };
    let _turn = state.login_gate.acquire().await.map_err(|e| ApiError::internal(&e))?;
    if !same_secret(&body.password, password.expose()) {
        tokio::time::sleep(WRONG_PASSWORD_DELAY).await;
        return Err(ApiError::new(StatusCode::UNAUTHORIZED, "wrong_password", "That password is not right."));
    }
    let cookie = start_session(&state).await?;
    Ok((StatusCode::NO_CONTENT, [(header::SET_COOKIE, cookie)]).into_response())
}

/// Signs out: ends this session.
#[utoipa::path(post, path = "/auth/logout", tag = "auth", responses((status = 204, description = "Signed out")))]
pub(crate) async fn logout(State(state): State<AppState>, headers: HeaderMap) -> ApiResult<Response> {
    if let Some(token) = cookie_value(&headers, SESSION_COOKIE) {
        state.store.delete_session(sha256(token)).await?;
    }
    let clear = session_cookie("", 0).ok_or_else(|| ApiError::internal(&"bad cookie"))?;
    Ok((StatusCode::NO_CONTENT, [(header::SET_COOKIE, clear)]).into_response())
}

/// Whether this browser is signed in, and how to sign in.
#[utoipa::path(get, path = "/auth/session", tag = "auth", responses((status = 200, body = SessionView)))]
pub(crate) async fn session(
    State(state): State<AppState>,
    headers: HeaderMap,
    extensions: Extensions,
) -> ApiResult<Json<SessionView>> {
    let mode = if state.config.password.is_some() { AuthMode::Password } else { AuthMode::Desktop };
    Ok(Json(SessionView { signed_in: signed_in(&state, &headers, &extensions).await?, mode }))
}

/// Admits `/api` and `/engine` requests with a session or from the gate, and `/api` requests with the internal API
/// token.
pub async fn require_session(State(state): State<AppState>, mut req: Request, next: Next) -> Response {
    let api_bearer = req.uri().path().starts_with("/api/")
        && bearer(req.headers()).is_some_and(|t| same_secret(t, state.api_token.expose()));
    let admitted = if api_bearer { Ok(true) } else { signed_in(&state, req.headers(), req.extensions()).await };
    // The gate's secret goes no further than this check: not to the engine, not to a handler.
    req.headers_mut().remove(GATE_SECRET_HEADER);
    match admitted {
        Ok(true) => next.run(req).await,
        Ok(false) => ApiError::unauthorized().into_response(),
        Err(e) => e.into_response(),
    }
}

/// Desktop build: turns `?access=<token>` into a session cookie and a redirect without the token.
pub async fn desktop_access(State(state): State<AppState>, req: Request, next: Next) -> Response {
    let Some(expected) = state.config.access_token.as_ref() else { return next.run(req).await };
    let Some((given, rest)) = split_access(req.uri()) else { return next.run(req).await };
    if !same_secret(&given, expected.expose()) {
        return ApiError::unauthorized().into_response();
    }
    match start_session(&state).await {
        Ok(cookie) => {
            let mut response = Redirect::to(&rest).into_response();
            response.headers_mut().insert(header::SET_COOKIE, cookie);
            response
        }
        Err(e) => e.into_response(),
    }
}

/// The `access` value and the path and query without it.
fn split_access(uri: &Uri) -> Option<(String, String)> {
    let query = uri.query()?;
    let mut token = None;
    let kept: Vec<&str> = query
        .split('&')
        .filter(|pair| match pair.strip_prefix("access=") {
            Some(value) => {
                token = Some(value.to_owned());
                false
            }
            None => !pair.is_empty(),
        })
        .collect();
    let token = token?;
    let path = uri.path();
    let rest = if kept.is_empty() { path.to_owned() } else { format!("{path}?{}", kept.join("&")) };
    Some((token, rest))
}

/// Refuses a request whose `Origin` is not this server's own address.
pub async fn refuse_foreign_origin(req: Request, next: Next) -> Response {
    if foreign_origin(req.headers()) {
        return ApiError::forbidden("Requests from another site are refused.").into_response();
    }
    next.run(req).await
}

/// Whether the request's `Origin` names another host than its `Host`.
#[must_use]
pub fn foreign_origin(headers: &HeaderMap) -> bool {
    let Some(origin) = headers.get(header::ORIGIN).and_then(|o| o.to_str().ok()) else { return false };
    let host = headers.get(header::HOST).and_then(|h| h.to_str().ok()).unwrap_or("");
    let from = origin.strip_prefix("http://").or_else(|| origin.strip_prefix("https://")).unwrap_or("");
    from.is_empty() || !from.eq_ignore_ascii_case(host)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn headers(pairs: &[(header::HeaderName, &str)]) -> HeaderMap {
        let mut h = HeaderMap::new();
        for (k, v) in pairs {
            h.append(k.clone(), HeaderValue::from_str(v).unwrap());
        }
        h
    }

    #[test]
    fn origin_must_match_host() {
        assert!(!foreign_origin(&headers(&[(header::HOST, "box:5673")])));
        assert!(!foreign_origin(&headers(&[(header::HOST, "box:5673"), (header::ORIGIN, "http://box:5673")])));
        assert!(foreign_origin(&headers(&[(header::HOST, "box:5673"), (header::ORIGIN, "http://evil.example")])));
        assert!(foreign_origin(&headers(&[(header::HOST, "box:5673"), (header::ORIGIN, "null")])));
    }

    #[test]
    fn reads_cookies_and_bearer() {
        let h = headers(&[(header::COOKIE, "a=1; cutroom_session=abc"), (header::AUTHORIZATION, "Bearer tok")]);
        assert_eq!(cookie_value(&h, SESSION_COOKIE), Some("abc"));
        assert_eq!(bearer(&h), Some("tok"));
        assert_eq!(cookie_value(&headers(&[(header::COOKIE, "cutroom_session_x=1")]), SESSION_COOKIE), None);
    }

    #[test]
    fn access_token_is_taken_out_of_the_url() {
        let uri: Uri = "/p/1?access=tok&x=2".parse().unwrap();
        assert_eq!(split_access(&uri), Some(("tok".into(), "/p/1?x=2".into())));
        let uri: Uri = "/?access=tok".parse().unwrap();
        assert_eq!(split_access(&uri), Some(("tok".into(), "/".into())));
        assert_eq!(split_access(&"/?x=1".parse().unwrap()), None);
    }

    #[test]
    fn tokens_are_random_hex() {
        let a = new_token().unwrap();
        assert_eq!(a.len(), 64);
        assert_ne!(a, new_token().unwrap());
        assert!(same_secret("x", "x"));
        assert!(!same_secret("x", "y"));
    }
}
