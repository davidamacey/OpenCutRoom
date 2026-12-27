//! `/engine/*` → the engine on loopback, with the editor token added here so the browser never holds it
//! (contracts: Scarlet `apps/server/src/auth.ts`; the owner's `webhost/nginx.conf` did the same).
//!
//! - HTTP: streamed both ways (uploads of media and long render waits), `Authorization: Bearer <editorToken>` set,
//!   the browser's `Cookie`, `Origin` and `Authorization` dropped. A write's body passes `import_guard` first, which
//!   holds JSON to 2 MiB, or to 32 MiB on the two routes that carry a whole timeline. The routes for linked computers
//!   (`/api/devices`) are refused.
//! - WebSocket (`/engine/ws`, `/engine/ws/...`): the upgrade is accepted only after the engine accepted ours; the token
//!   goes as `?token=` (the engine's `/ws` reads it there first, `apps/server/src/ws.ts:51`); frames are pumped both
//!   ways until either side closes. At most [`WS_MAX`] at once.

use std::path::PathBuf;
use std::time::Duration;

use axum::body::{Body, Bytes};
use axum::extract::ws::{self, WebSocket, WebSocketUpgrade};
use axum::extract::{Request, State};
use axum::http::{HeaderValue, Method, StatusCode, Uri, header};
use axum::response::{IntoResponse, Response};
use cutroom_engine::{EngineReady, forward};
use futures_util::{SinkExt, StreamExt};
use tokio::net::TcpStream;
use tokio_tungstenite::tungstenite::{self, protocol::CloseFrame};
use tokio_tungstenite::{MaybeTlsStream, WebSocketStream};

use crate::auth::GATE_HEADERS;
use crate::error::ApiError;
use crate::import_guard::{self, Refused};
use crate::state::AppState;

/// Most WebSocket connections proxied at once.
pub const WS_MAX: usize = 64;
const WS_CONNECT_TIMEOUT: Duration = Duration::from_secs(10);

type Upstream = WebSocketStream<MaybeTlsStream<TcpStream>>;

/// The engine URL for a request to `/engine<rest>`.
fn engine_target(ready: &EngineReady, uri: &Uri) -> String {
    let path_and_query = uri.path_and_query().map_or("/", |p| p.as_str());
    let rest = path_and_query.strip_prefix("/engine").unwrap_or(path_and_query);
    let rest = if rest.starts_with('/') { rest.to_owned() } else { format!("/{rest}") };
    format!("{}{rest}", ready.base_url())
}

/// The parts of the path of `url`, parsed as it will be sent, in any spelling the engine's router takes for them: it
/// decodes percent-escapes first (Hono `getPath`). Taking more spellings for a route than it does only refuses more.
fn route(url: &reqwest::Url) -> Vec<String> {
    // The query-pair reader is the `url` crate's percent decoder within reach of this crate.
    let mut probe = url.clone();
    probe.set_query(Some(url.path()));
    let path = probe.query_pairs().next().map(|(path, _)| path.to_ascii_lowercase()).unwrap_or_default();
    path.split('/').filter(|segment| !segment.is_empty()).map(str::to_owned).collect()
}

/// Whether this is the engine's settings route.
fn is_settings(route: &[String]) -> bool {
    route == ["api", "settings"]
}

/// Whether this is one of the engine's routes for linked computers, which send files to and install programs on other
/// machines (Scarlet `apps/server/src/routes/devices.ts`). The page has no use for them.
fn is_devices(route: &[String]) -> bool {
    route.starts_with(&["api".to_owned(), "devices".to_owned()])
}

/// The largest JSON body the engine takes for this request: more for the two that carry a whole timeline (Scarlet
/// `apps/server/src/routes/changes.ts` and `timeline.ts`). Any other spelling of those routes keeps the smaller limit.
fn body_limit(method: &Method, url: &reqwest::Url) -> usize {
    let segments: Vec<&str> = url.path_segments().map(Iterator::collect).unwrap_or_default();
    let timeline =
        matches!(segments.as_slice(), ["api", "projects", _, "changes"] | ["api", "projects", _, "import", "otio"]);
    if *method == Method::POST && timeline { import_guard::TIMELINE_BODY_MAX } else { import_guard::BODY_MAX }
}

/// Builds the headers sent to the engine: the browser's, minus credentials, `Origin` and the gate's, plus the editor
/// token.
fn engine_headers(ready: &EngineReady, from: &axum::http::HeaderMap) -> Option<axum::http::HeaderMap> {
    let mut drop = vec![header::COOKIE, header::ORIGIN, header::AUTHORIZATION];
    drop.extend(GATE_HEADERS);
    let mut headers = forward::request_headers(from, &drop);
    let bearer = HeaderValue::from_str(&format!("Bearer {}", ready.editor_token.expose())).ok()?;
    headers.insert(header::AUTHORIZATION, bearer);
    Some(headers)
}

fn too_large() -> Response {
    ApiError::new(StatusCode::PAYLOAD_TOO_LARGE, "too_large", "That request is too large.").into_response()
}

/// Reads a write's body far enough to see whether it is JSON (the engine parses JSON whatever the content type says,
/// `apps/server/src/routes/util.ts` `jsonBody`). A JSON body is read whole and refused when the guard cannot read it
/// or it names a file outside the import folders (review D2); anything else (a multipart upload) streams on untouched.
/// A write to the settings is always read whole and held to the settings the page may write.
async fn checked_body(roots: &[PathBuf], settings: bool, max: usize, body: Body) -> Result<Body, Response> {
    let mut stream = body.into_data_stream();
    let mut head: Vec<Bytes> = Vec::new();
    let mut seen = 0_usize;
    let json = settings
        || loop {
            let Some(chunk) = stream.next().await else {
                break import_guard::starts_json(&head.concat()).unwrap_or(false);
            };
            let chunk = chunk.map_err(|_| ApiError::invalid("The request body broke off.").into_response())?;
            seen += chunk.len();
            head.push(chunk);
            if let Some(json) = import_guard::starts_json(&head.concat()) {
                break json;
            }
            // More white space than any JSON body may hold, and still no telling what follows it.
            if seen > max {
                return Err(too_large());
            }
        };
    if !json {
        let rest = futures_util::stream::iter(head.into_iter().map(Ok::<_, axum::Error>)).chain(stream);
        return Ok(Body::from_stream(rest));
    }
    // Checked before the next read too: the chunks read above may already be past the limit.
    let mut bytes = head.concat();
    loop {
        if bytes.len() > max {
            return Err(too_large());
        }
        let Some(chunk) = stream.next().await else { break };
        bytes.extend_from_slice(&chunk.map_err(|_| ApiError::invalid("The request body broke off.").into_response())?);
    }
    let refused =
        if settings { import_guard::refused_setting(&bytes) } else { import_guard::refused_path(&bytes, roots).await };
    match refused {
        Some(refused) => Err(refusal(&refused)),
        None => Ok(Body::from(bytes)),
    }
}

/// The answer to a body the guard refused.
fn refusal(refused: &Refused) -> Response {
    match refused {
        Refused::Unreadable => {
            tracing::warn!("refused an engine request whose JSON could not be read");
            ApiError::invalid("The request body is not valid JSON.").into_response()
        }
        Refused::Path(path) => {
            tracing::warn!(path = %path, "refused an engine request naming a file outside the media folders");
            ApiError::forbidden("Only files in the media folders can be imported.").into_response()
        }
        Refused::Setting(key) => {
            tracing::warn!(key = %key, "refused an engine setting the page does not write");
            ApiError::forbidden("That engine setting cannot be changed from the page.").into_response()
        }
    }
}

/// Forwards an HTTP request to the engine.
pub async fn engine_http(State(state): State<AppState>, req: Request) -> Response {
    let Some(ready) = state.engine.ready() else { return ApiError::engine_starting().into_response() };
    let roots = import_guard::import_roots(&state.config.media_roots, &state.config.data_dir);
    proxy_to(&ready, &state.engine_http, &roots, req).await
}

/// Sends one request to the engine, checking a write's body on the way.
async fn proxy_to(ready: &EngineReady, client: &reqwest::Client, roots: &[PathBuf], req: Request) -> Response {
    let Ok(url) = reqwest::Url::parse(&engine_target(ready, req.uri())) else {
        return ApiError::invalid("That is not an engine address.").into_response();
    };
    let route = route(&url);
    if is_devices(&route) {
        tracing::warn!("refused an engine request for linked computers");
        return ApiError::forbidden("Linked computers cannot be used from the page.").into_response();
    }
    let (parts, body) = req.into_parts();
    let body = if matches!(parts.method, Method::POST | Method::PUT | Method::PATCH | Method::DELETE) {
        let max = body_limit(&parts.method, &url);
        match checked_body(roots, is_settings(&route), max, body).await {
            Ok(body) => body,
            Err(refused) => return refused,
        }
    } else {
        body
    };
    let Some(headers) = engine_headers(ready, &parts.headers) else {
        return ApiError::internal(&"engine token is not a header value").into_response();
    };
    match forward::send(client, parts.method, url.as_str(), headers, body).await {
        Ok(reply) => forward::response(reply),
        Err(e) => {
            tracing::warn!(error = %e, "engine request failed");
            ApiError::new(StatusCode::BAD_GATEWAY, "engine_unreachable", "The engine did not answer.").into_response()
        }
    }
}

/// The engine's WebSocket URL for `/engine/ws...`: the client's query without any `token`, then ours.
fn ws_target(ready: &EngineReady, uri: &Uri) -> String {
    let path = uri.path().strip_prefix("/engine").unwrap_or("/ws");
    let mut query: Vec<String> = uri
        .query()
        .unwrap_or("")
        .split('&')
        .filter(|p| !p.is_empty() && !p.starts_with("token="))
        .map(str::to_owned)
        .collect();
    query.push(format!("token={}", ready.editor_token.expose()));
    format!("ws://127.0.0.1:{}{path}?{}", ready.port, query.join("&"))
}

/// Proxies a WebSocket to the engine.
pub async fn engine_ws(State(state): State<AppState>, uri: Uri, upgrade: WebSocketUpgrade) -> Response {
    let Some(ready) = state.engine.ready() else { return ApiError::engine_starting().into_response() };
    let Ok(slot) = std::sync::Arc::clone(&state.ws_slots).try_acquire_owned() else {
        return ApiError::new(StatusCode::SERVICE_UNAVAILABLE, "busy", "Too many open connections.").into_response();
    };
    let url = ws_target(&ready, &uri);
    let upstream = match tokio::time::timeout(WS_CONNECT_TIMEOUT, tokio_tungstenite::connect_async(url)).await {
        Ok(Ok((stream, _))) => stream,
        Ok(Err(e)) => {
            tracing::warn!(error = %e, "engine refused the WebSocket");
            return ApiError::new(StatusCode::BAD_GATEWAY, "engine_unreachable", "The engine did not answer.")
                .into_response();
        }
        Err(_) => {
            return ApiError::new(StatusCode::GATEWAY_TIMEOUT, "engine_timeout", "The engine did not answer.")
                .into_response();
        }
    };
    upgrade.on_upgrade(move |socket| async move {
        pump(socket, upstream).await;
        drop(slot);
    })
}

async fn pump(client: WebSocket, upstream: Upstream) {
    let (mut client_tx, mut client_rx) = client.split();
    let (mut up_tx, mut up_rx) = upstream.split();
    let to_engine = async {
        while let Some(Ok(message)) = client_rx.next().await {
            let close = matches!(message, ws::Message::Close(_));
            if up_tx.send(to_tungstenite(message)).await.is_err() || close {
                break;
            }
        }
        let _ = up_tx.close().await;
    };
    let to_browser = async {
        while let Some(Ok(message)) = up_rx.next().await {
            let Some(message) = from_tungstenite(message) else { continue };
            let close = matches!(message, ws::Message::Close(_));
            if client_tx.send(message).await.is_err() || close {
                break;
            }
        }
        let _ = client_tx.close().await;
    };
    tokio::select! {
        () = to_engine => {}
        () = to_browser => {}
    }
}

fn to_tungstenite(message: ws::Message) -> tungstenite::Message {
    match message {
        ws::Message::Text(text) => tungstenite::Message::Text(text.as_str().into()),
        ws::Message::Binary(bytes) => tungstenite::Message::Binary(bytes),
        ws::Message::Ping(bytes) => tungstenite::Message::Ping(bytes),
        ws::Message::Pong(bytes) => tungstenite::Message::Pong(bytes),
        ws::Message::Close(frame) => tungstenite::Message::Close(
            frame.map(|f| CloseFrame { code: f.code.into(), reason: f.reason.as_str().into() }),
        ),
    }
}

fn from_tungstenite(message: tungstenite::Message) -> Option<ws::Message> {
    Some(match message {
        tungstenite::Message::Text(text) => ws::Message::Text(text.as_str().into()),
        tungstenite::Message::Binary(bytes) => ws::Message::Binary(bytes),
        tungstenite::Message::Ping(bytes) => ws::Message::Ping(bytes),
        tungstenite::Message::Pong(bytes) => ws::Message::Pong(bytes),
        tungstenite::Message::Close(frame) => {
            ws::Message::Close(frame.map(|f| ws::CloseFrame { code: f.code.into(), reason: f.reason.as_str().into() }))
        }
        tungstenite::Message::Frame(_) => return None,
    })
}

#[cfg(test)]
mod tests {
    use axum::http::HeaderMap;
    use cutroom_core::Secret;

    use super::*;

    fn ready() -> EngineReady {
        EngineReady { port: 4000, editor_token: Secret::new("editor-tok"), version: None }
    }

    #[test]
    fn adds_the_token_and_strips_browser_credentials() {
        let mut from = HeaderMap::new();
        from.insert(header::COOKIE, HeaderValue::from_static("cutroom_session=abc"));
        from.insert(header::ORIGIN, HeaderValue::from_static("http://box:5673"));
        from.insert(header::AUTHORIZATION, HeaderValue::from_static("Bearer forged"));
        from.insert(header::RANGE, HeaderValue::from_static("bytes=0-99"));
        from.insert(header::HOST, HeaderValue::from_static("box:5673"));
        let identity = ["x-gate-secret", "remote-user", "remote-email", "remote-name", "remote-groups"];
        for name in identity {
            from.insert(name, HeaderValue::from_static("forged"));
        }
        let headers = engine_headers(&ready(), &from).unwrap();
        for name in identity {
            assert!(headers.get(name).is_none(), "{name}");
        }
        assert_eq!(headers.get(header::AUTHORIZATION).unwrap(), "Bearer editor-tok");
        assert!(headers.get(header::COOKIE).is_none());
        assert!(headers.get(header::ORIGIN).is_none());
        assert!(headers.get(header::HOST).is_none());
        assert_eq!(headers.get(header::RANGE).unwrap(), "bytes=0-99");
    }

    /// A stand-in engine that takes any request: a 200 means the proxy forwarded it.
    async fn engine() -> EngineReady {
        let app = axum::Router::new().fallback(|body: Body| async {
            let _ = axum::body::to_bytes(body, usize::MAX).await;
        });
        let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
        let port = listener.local_addr().unwrap().port();
        tokio::spawn(async move { axum::serve(listener, app).await });
        EngineReady { port, ..ready() }
    }

    async fn through_the_proxy(method: Method, path: &str, body: Body) -> StatusCode {
        let dir = tempfile::tempdir().unwrap();
        let roots = [dir.path().to_path_buf()];
        let client = reqwest::Client::builder().no_proxy().build().unwrap();
        let request = Request::builder().method(method).uri(path).body(body).unwrap();
        proxy_to(&engine().await, &client, &roots, request).await.status()
    }

    fn chunked(chunks: [Vec<u8>; 2]) -> Body {
        Body::from_stream(futures_util::stream::iter(chunks.map(Ok::<_, std::io::Error>)))
    }

    const IMPORT: &str = "/engine/api/projects/p/media/import";

    #[tokio::test]
    async fn a_body_the_guard_cannot_read_is_a_bad_request() {
        let body = Body::from(r#"{"path":"/etc/passwd","x":"\ud800"}"#);
        assert_eq!(through_the_proxy(Method::POST, IMPORT, body).await, StatusCode::BAD_REQUEST);
    }

    #[tokio::test]
    async fn white_space_past_the_limit_does_not_hide_the_json_behind_it() {
        let body = chunked([vec![b' '; import_guard::BODY_MAX + 1], br#"{"path":"/etc/passwd"}"#.to_vec()]);
        assert_eq!(through_the_proxy(Method::POST, IMPORT, body).await, StatusCode::PAYLOAD_TOO_LARGE);
    }

    #[tokio::test]
    async fn a_split_byte_order_mark_does_not_hide_the_json_behind_it() {
        let body = chunked([b"\xEF".to_vec(), b"\xBB\xBF{\"path\":\"/etc/passwd\"}".to_vec()]);
        assert_eq!(through_the_proxy(Method::POST, IMPORT, body).await, StatusCode::FORBIDDEN);
    }

    #[tokio::test]
    async fn an_upload_that_is_not_json_still_goes_through() {
        let body = Body::from("--x\r\ncontent\r\n--x--");
        assert_eq!(through_the_proxy(Method::POST, IMPORT, body).await, StatusCode::OK);
    }

    const SETTINGS: &str = "/engine/api/settings";
    const PROGRAM: &str = r#"{"transcription":{"localModel":"custom","whisperCppPath":"/bin/sh"}}"#;

    async fn patch(path: &str, body: &str) -> StatusCode {
        through_the_proxy(Method::PATCH, path, Body::from(body.to_owned())).await
    }

    #[tokio::test]
    async fn the_page_cannot_name_a_program_for_the_engine_to_run() {
        assert_eq!(patch(SETTINGS, PROGRAM).await, StatusCode::FORBIDDEN);
    }

    #[tokio::test]
    async fn another_spelling_of_the_settings_route_is_held_to_the_same_rule() {
        for path in [
            "/engine/api/%73ettings",
            "/engine/api/x/../settings",
            "/engine/api/x/%2E%2e/settings",
            "/engine/%61pi/settings?x=1",
        ] {
            assert_eq!(patch(path, PROGRAM).await, StatusCode::FORBIDDEN, "{path}");
        }
    }

    #[tokio::test]
    async fn the_page_writes_only_the_settings_it_has_a_control_for() {
        for body in [
            r#"{"transcription":{"whisperModelPath":"models/x.bin"}}"#,
            r#"{"remoteVideoFolders":["data"]}"#,
            r#"{"defaultAgent":"codex","videoBrowsing":"computer"}"#,
        ] {
            assert_eq!(patch(SETTINGS, body).await, StatusCode::FORBIDDEN, "{body}");
        }
        assert_eq!(patch(SETTINGS, r#"{"defaultAgent":"codex"}"#).await, StatusCode::OK);
        // The rule is for the settings route only.
        assert_eq!(patch("/engine/api/projects/p", r#"{"name":"Trip"}"#).await, StatusCode::OK);
    }

    #[tokio::test]
    async fn a_settings_body_that_is_not_a_json_object_is_a_bad_request() {
        for body in [r#""transcription""#, "[1]", "--x--", r#"{"defaultAgent":"\ud800"}"#] {
            assert_eq!(patch(SETTINGS, body).await, StatusCode::BAD_REQUEST, "{body}");
        }
    }

    #[tokio::test]
    async fn the_routes_for_linked_computers_are_not_for_the_page() {
        for (method, path) in [
            (Method::GET, "/engine/api/devices"),
            (Method::POST, "/engine/api/devices/sends"),
            (Method::PUT, "/engine/api/%64evices/tailnet-peers"),
            (Method::DELETE, "/engine/api/x/../devices/handoffs/1"),
        ] {
            let status = through_the_proxy(method.clone(), path, Body::empty()).await;
            assert_eq!(status, StatusCode::FORBIDDEN, "{method} {path}");
        }
        assert_eq!(patch("/engine/api/projects/devices", "{}").await, StatusCode::OK);
    }

    const OTIO: &str = "/engine/api/projects/p/import/otio";
    const CHANGES: &str = "/engine/api/projects/p/changes";
    const MIB: usize = 1024 * 1024;

    /// A JSON body a little over `size` bytes that also says `extra`.
    fn large(size: usize, extra: &str) -> Body {
        Body::from(format!(r#"{{{extra}"otio":"{}"}}"#, "a".repeat(size)))
    }

    #[tokio::test]
    async fn a_whole_timeline_may_be_as_large_as_the_engine_takes() {
        for path in [OTIO, CHANGES] {
            assert_eq!(through_the_proxy(Method::POST, path, large(3 * MIB, "")).await, StatusCode::OK, "{path}");
            let status = through_the_proxy(Method::POST, path, large(32 * MIB, "")).await;
            assert_eq!(status, StatusCode::PAYLOAD_TOO_LARGE, "{path}");
        }
    }

    #[tokio::test]
    async fn every_other_write_is_held_to_two_mebibytes() {
        for (method, path) in [
            (Method::POST, IMPORT),
            (Method::PATCH, SETTINGS),
            (Method::PUT, OTIO),
            (Method::POST, "/engine/api/projects/p/changes/x"),
            (Method::POST, "/engine/api/projects/p/x/import/otio"),
        ] {
            let status = through_the_proxy(method.clone(), path, large(3 * MIB, "")).await;
            assert_eq!(status, StatusCode::PAYLOAD_TOO_LARGE, "{method} {path}");
        }
    }

    #[tokio::test]
    async fn a_large_timeline_is_still_checked_whole() {
        let outside = large(3 * MIB, r#""path":"/etc/passwd","#);
        assert_eq!(through_the_proxy(Method::POST, OTIO, outside).await, StatusCode::FORBIDDEN);
        let unreadable = large(3 * MIB, r#""x":"\ud800","#);
        assert_eq!(through_the_proxy(Method::POST, CHANGES, unreadable).await, StatusCode::BAD_REQUEST);
    }

    #[test]
    fn maps_paths_to_the_engine() {
        let uri: Uri = "/engine/api/projects?x=1".parse().unwrap();
        assert_eq!(engine_target(&ready(), &uri), "http://127.0.0.1:4000/api/projects?x=1");
        let ws: Uri = "/engine/ws?token=forged&a=b".parse().unwrap();
        assert_eq!(ws_target(&ready(), &ws), "ws://127.0.0.1:4000/ws?a=b&token=editor-tok");
        let dictation: Uri = "/engine/ws/dictation".parse().unwrap();
        assert_eq!(ws_target(&ready(), &dictation), "ws://127.0.0.1:4000/ws/dictation?token=editor-tok");
    }
}
