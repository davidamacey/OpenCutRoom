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
//! - Under `/api` and `/engine`, a session or the gate counts only for requests this app's own page or the user made
//!   (`Sec-Fetch-Site`, when the browser sends it). The gate's own cookie goes along with requests other pages make.
//! - `cutroom-mcp` calls `/api` with `Authorization: Bearer <api token>` (random per run).
//! - A request whose `Origin` is not this server's own address is refused (403): the engine trusts every request
//!   sent on from here, so a page elsewhere must not be able to make one (`webhost/nginx.conf`).

use std::collections::HashMap;
use std::net::{IpAddr, SocketAddr};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

use axum::Json;
use axum::extract::{ConnectInfo, Request, State};
use axum::http::{Extensions, HeaderMap, HeaderName, HeaderValue, StatusCode, Uri, header};
use axum::middleware::Next;
use axum::response::{IntoResponse, Redirect, Response};
use cutroom_core::config::read_secret_file;
use cutroom_core::{Error, now_ms};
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
/// What the gate says about the person, and its proof. None of it goes on to the engine.
pub(crate) const GATE_HEADERS: [HeaderName; 5] = [
    GATE_SECRET_HEADER,
    GATE_USER_HEADER,
    HeaderName::from_static("remote-email"),
    HeaderName::from_static("remote-name"),
    HeaderName::from_static("remote-groups"),
];
const MIN_GATE_SECRET: usize = 32;
/// Most peers remembered as logged; past this, the one logged longest ago is forgotten.
const MAX_LOGGED_PEERS: usize = 256;
/// How long a peer is not logged again.
const LOG_PEER_AGAIN_AFTER: Duration = Duration::from_secs(3600);

/// When each peer was last logged, at most [`MAX_LOGGED_PEERS`] of them.
#[derive(Default)]
struct PeerLog(HashMap<Option<IpAddr>, Instant>);

impl PeerLog {
    /// Whether `peer` is due a log line at `now`, remembering that it gets one.
    fn due(&mut self, peer: Option<IpAddr>, now: Instant) -> bool {
        if self.0.get(&peer).is_some_and(|at| now.duration_since(*at) < LOG_PEER_AGAIN_AFTER) {
            return false;
        }
        if self.0.len() >= MAX_LOGGED_PEERS
            && !self.0.contains_key(&peer)
            && let Some(oldest) = self.0.iter().min_by_key(|(_, at)| **at).map(|(peer, _)| *peer)
        {
            self.0.remove(&oldest);
        }
        self.0.insert(peer, now);
        true
    }
}

/// The mark [`admit_gate`] leaves on a request the gate vouches for.
#[derive(Clone, Copy)]
struct ThroughGate;

/// Marks a request the gate vouches for and removes the gate's secret, on every route: it goes no further than this.
pub async fn admit_gate(State(state): State<AppState>, mut req: Request, next: Next) -> Response {
    if state.gate.as_ref().is_some_and(|gate| gate.admits(req.headers(), req.extensions())) {
        req.extensions_mut().insert(ThroughGate);
    }
    req.headers_mut().remove(GATE_SECRET_HEADER);
    next.run(req).await
}

/// The variable naming the home gate's secret file. Only the web build's `cutroom serve` reads it.
pub const GATE_SECRET_FILE_VAR: &str = "CUTROOM_GATE_SECRET_FILE";

/// The home gate: a proxy that signed the person in and proves it is the gate with a shared secret.
pub struct Gate {
    /// SHA-256 of the secret.
    digest: Vec<u8>,
    file: PathBuf,
    logged: Mutex<PeerLog>,
}

impl Gate {
    /// Reads the secret.
    ///
    /// # Errors
    /// [`Error::Config`] when the file cannot be read, or holds fewer than 32 characters or any that is not printable
    /// ASCII (a space is not). The error never holds the content.
    pub fn from_file(file: PathBuf) -> cutroom_core::Result<Self> {
        let secret = read_secret_file(&file)
            .map_err(|e| Error::Config(format!("{GATE_SECRET_FILE_VAR} could not be read: {e}")))?;
        // Anything else cannot arrive unchanged in an HTTP header.
        if !secret.bytes().all(|b| b.is_ascii_graphic()) {
            return Err(Error::Config(format!(
                "{GATE_SECRET_FILE_VAR} may hold only printable ASCII characters, without spaces"
            )));
        }
        if secret.len() < MIN_GATE_SECRET {
            return Err(Error::Config(format!(
                "{GATE_SECRET_FILE_VAR} must hold at least {MIN_GATE_SECRET} characters"
            )));
        }
        if open_to_others(&file) {
            tracing::warn!("other users can read the file named by {GATE_SECRET_FILE_VAR}; set its mode to 600");
        }
        Ok(Self { digest: sha256(&secret), file, logged: Mutex::default() })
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
        if given.is_some_and(|g| sha256(g).ct_eq(&self.digest).into()) {
            return true;
        }
        let peer = extensions.get::<ConnectInfo<SocketAddr>>().map(|c| c.0.ip());
        let mut logged = self.logged.lock().unwrap_or_else(PoisonError::into_inner);
        if logged.due(peer, Instant::now()) {
            tracing::warn!(?peer, "a request named a user without the gate's secret; the header is ignored");
        }
        false
    }
}

#[cfg(unix)]
fn open_to_others(file: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    std::fs::metadata(file).is_ok_and(|m| m.permissions().mode() & 0o077 != 0)
}

/// Windows has no such mode bits, and no web build.
#[cfg(not(unix))]
fn open_to_others(_file: &Path) -> bool {
    false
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
    Ok(extensions.get::<ThroughGate>().is_some() || has_session(state, headers).await?)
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
pub async fn require_session(State(state): State<AppState>, req: Request, next: Next) -> Response {
    let api_bearer = req.uri().path().starts_with("/api/")
        && bearer(req.headers()).is_some_and(|t| same_secret(t, state.api_token.expose()));
    if api_bearer {
        return next.run(req).await;
    }
    // A browser sends its cookie, and the gate then adds its headers, to requests other pages make as well.
    if made_by_another_page(req.headers()) {
        return ApiError::forbidden("Requests from another site are refused.").into_response();
    }
    match signed_in(&state, req.headers(), req.extensions()).await {
        Ok(true) => next.run(req).await,
        Ok(false) => ApiError::unauthorized().into_response(),
        Err(e) => e.into_response(),
    }
}

/// Whether the browser says another page made this request (`Sec-Fetch-Site`, Fetch Metadata): anything but
/// `same-origin` (this app's page) or `none` (the user). A client that sends no such header is not a browser's page.
fn made_by_another_page(headers: &HeaderMap) -> bool {
    headers.get_all("sec-fetch-site").iter().any(|site| *site != "same-origin" && *site != "none")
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

    fn gate_file(content: &[u8], mode: u32) -> (tempfile::TempDir, PathBuf) {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("gate_secret");
        std::fs::write(&file, content).unwrap();
        std::fs::set_permissions(&file, std::fs::Permissions::from_mode(mode)).unwrap();
        (dir, file)
    }

    #[test]
    fn a_gate_secret_is_printable_ascii_without_spaces() {
        for bad in [
            "0123456789abcdef 0123456789abcdef",
            "0123456789abcdef\n0123456789abcdef",
            "é123456789abcdef0123456789abcdef",
        ] {
            let (_dir, file) = gate_file(bad.as_bytes(), 0o600);
            let error = Gate::from_file(file).err().unwrap().to_string();
            assert!(error.contains("printable ASCII"), "{error}");
            assert!(!error.contains("123456789"), "{error}");
        }
    }

    #[test]
    fn a_gate_secret_open_to_others_is_warned_about() {
        for (mode, warnings) in [(0o600, 0), (0o400, 0), (0o640, 1), (0o604, 1)] {
            let (_dir, file) = gate_file(b"0123456789abcdef0123456789abcdef\n", mode);
            let captured = crate::trace::tests::Captured::default();
            let writer = captured.clone();
            let subscriber = tracing_subscriber::fmt().with_writer(move || writer.clone()).with_ansi(false).finish();
            tracing::subscriber::with_default(subscriber, || Gate::from_file(file).map(|_| ())).unwrap();
            assert_eq!(captured.text().matches("set its mode to 600").count(), warnings, "{mode:o}");
        }
    }

    #[test]
    fn a_peer_is_logged_again_after_an_hour_and_a_full_log_forgets_the_oldest() {
        let peer = |n: u32| Some(IpAddr::from(std::net::Ipv4Addr::from(n)));
        let start = Instant::now();
        let mut log = PeerLog::default();
        assert!(log.due(peer(0), start));
        assert!(!log.due(peer(0), start + Duration::from_secs(3599)));
        assert!(log.due(peer(0), start + Duration::from_secs(3600)));
        for n in 1..u32::try_from(MAX_LOGGED_PEERS).unwrap() {
            assert!(log.due(peer(n), start + Duration::from_secs(3600 + u64::from(n))));
        }
        let later = start + Duration::from_secs(4000);
        assert!(log.due(peer(1000), later), "a full log still takes a new peer");
        assert_eq!(log.0.len(), MAX_LOGGED_PEERS);
        assert!(!log.due(peer(2), later), "a newer peer is remembered");
        assert!(log.due(peer(0), later), "the oldest was forgotten");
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
