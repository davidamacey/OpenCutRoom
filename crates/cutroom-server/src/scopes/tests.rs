//! The route against a stand-in engine that serves a known picture, read by the real `ffmpeg`.

use std::io::Write as _;
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::body::Body;
use axum::extract::{Path as Segments, RawQuery, State};
use axum::http::{HeaderMap, Request, StatusCode, header};
use axum::response::IntoResponse;
use axum::routing::get;
use axum::{Json, Router};
use cutroom_core::Secret;
use cutroom_engine::{EngineClient, EngineHandle, EngineReady, EngineStatus};
use serde_json::{Value, json};
use tokio::sync::{Semaphore, watch};
use tower::ServiceExt;

use super::{draw, turn};
use crate::app_tests::{Harness, harness};

/// A 256 by 64 picture whose brightness rises from 0 on the left to 255 on the right, in the channels `lit`.
fn ramp(lit: [bool; 3]) -> Vec<u8> {
    let mut picture = b"P6\n256 64\n255\n".to_vec();
    for _ in 0..64 {
        for x in 0..=255_u8 {
            picture.extend(lit.map(|on| if on { x } else { 0 }));
        }
    }
    picture
}

#[derive(Clone)]
struct Scarlet {
    picture: Arc<Vec<u8>>,
    asked: Arc<Mutex<Vec<String>>>,
}

async fn frame(
    State(scarlet): State<Scarlet>,
    Segments((project, version)): Segments<(String, String)>,
    RawQuery(query): RawQuery,
) -> axum::response::Response {
    let query = query.unwrap_or_default();
    scarlet.asked.lock().unwrap().push(format!("{project}/{version}?{query}"));
    if query.contains("frame=900&") {
        let refused =
            json!({ "error": { "code": "outside_timeline", "message": "Choose a frame within the timeline." } });
        return (StatusCode::BAD_REQUEST, Json(refused)).into_response();
    }
    scarlet.picture.as_ref().clone().into_response()
}

struct Room {
    harness: Harness,
    scarlet: Scarlet,
    _status: watch::Sender<EngineStatus>,
}

impl Room {
    async fn new(picture: Vec<u8>) -> Self {
        let mut harness = harness(false).await;
        let scarlet = Scarlet { picture: Arc::new(picture), asked: Arc::default() };
        let app = Router::new()
            .route(
                "/api/projects/{project}",
                get(|| async { Json(json!({ "project": { "settings": { "fps": 30 } } })) }),
            )
            .route("/api/projects/{project}/versions/{version}/frame", get(frame))
            .with_state(scarlet.clone());
        let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
        let port = listener.local_addr().unwrap().port();
        tokio::spawn(async move { axum::serve(listener, app).await });
        let ready = EngineReady { port, editor_token: Secret::new("editor"), version: None };
        let (status, rx) = watch::channel(EngineStatus::Ready(ready));
        let http = harness.state.http.direct().clone();
        harness.state.engine_client = EngineClient::new(EngineHandle::from_receiver(rx), http);
        Self { harness, scarlet, _status: status }
    }

    async fn get(&self, query: &str) -> (StatusCode, HeaderMap, Vec<u8>) {
        let request = Request::get(format!("/api/projects/p1/scopes?{query}"))
            .header(header::AUTHORIZATION, format!("Bearer {}", self.harness.state.api_token.expose()));
        let app = crate::app::build(self.harness.state.clone());
        let response = app.oneshot(request.body(Body::empty()).unwrap()).await.unwrap();
        let (status, headers) = (response.status(), response.headers().clone());
        let body = axum::body::to_bytes(response.into_body(), 8 << 20).await.unwrap();
        (status, headers, body.to_vec())
    }

    /// The scope `kind` at 2.5 s as grey pixels, with its width and height.
    async fn scope(&self, kind: &str) -> (Vec<u8>, usize, usize) {
        let (status, headers, body) = self.get(&format!("version=v7&t=2.5&kind={kind}")).await;
        assert_eq!(status, StatusCode::OK, "{}", String::from_utf8_lossy(&body));
        assert_eq!(headers[header::CONTENT_TYPE], "image/png");
        assert_eq!(headers[header::CACHE_CONTROL], "private, no-store");
        // A PNG's size is the two big-endian words of its first chunk.
        let word = |at: usize| u32::from_be_bytes(body[at..at + 4].try_into().unwrap()) as usize;
        let (width, height) = (word(16), word(20));
        (grey(&body), width, height)
    }
}

fn grey(png: &[u8]) -> Vec<u8> {
    let mut child = Command::new("ffmpeg")
        .args(["-v", "error", "-i", "pipe:0", "-f", "rawvideo", "-pix_fmt", "gray", "pipe:1"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .expect("these tests need ffmpeg on PATH");
    let mut stdin = child.stdin.take().unwrap();
    let png = png.to_vec();
    let writer = std::thread::spawn(move || stdin.write_all(&png));
    let out = child.wait_with_output().unwrap();
    writer.join().unwrap().unwrap();
    out.stdout
}

/// Rows of the graticule's lines, which cross every column.
fn graticule(row: usize) -> bool {
    [235_usize, 128, 16].iter().any(|level| row.abs_diff(255 - level) <= 8)
}

/// The panel of width 256 starting at `left` shows the ramp: lit on the diagonal from bottom left to top right, dark
/// away from it.
fn assert_diagonal(pixels: &[u8], width: usize, left: usize) {
    let at = |x: usize, row: usize| pixels[row * width + left + x];
    for x in (40..216).step_by(8) {
        let row = 255 - x;
        let lit = (row - 1..=row + 1).map(|r| at(x, r)).max().unwrap();
        assert!(lit > 40, "column {x}: nothing on the diagonal ({lit})");
        for away in [row - 30, row + 30] {
            if !graticule(away) {
                assert!(at(x, away) < 20, "column {x}: row {away} is lit");
            }
        }
    }
}

#[tokio::test]
async fn a_grey_ramp_gives_a_straight_diagonal_waveform() {
    let room = Room::new(ramp([true; 3])).await;
    let (pixels, width, height) = room.scope("waveform").await;
    assert_eq!((width, height), (256, 256));
    assert_diagonal(&pixels, width, 0);
    assert_eq!(*room.scarlet.asked.lock().unwrap(), ["p1/v7?frame=75&w=640"]);
}

#[tokio::test]
async fn the_parade_shows_red_first() {
    let room = Room::new(ramp([true, false, false])).await;
    let (pixels, width, height) = room.scope("parade").await;
    assert_eq!((width, height), (768, 256));
    assert_diagonal(&pixels, width, 0);
    // Green and blue are flat at nothing.
    // Columns clear of the graticule's labels.
    let dark = |left: usize| {
        (0..200).all(|row| graticule(row) || pixels[row * width + left + 60..][..190].iter().all(|p| *p < 20))
    };
    assert!(dark(256) && dark(512));
}

#[tokio::test]
async fn the_vectorscope_and_histogram_are_pictures() {
    let room = Room::new(ramp([true, false, false])).await;
    for kind in ["vectorscope", "histogram"] {
        let (pixels, width, height) = room.scope(kind).await;
        assert_eq!(pixels.len(), width * height, "{kind}");
        assert!(pixels.iter().any(|p| *p > 100), "{kind} is blank");
    }
}

#[tokio::test]
async fn draws_the_inside_of_a_compound_clip() {
    let room = Room::new(ramp([true; 3])).await;
    let (status, _, body) = room.get("version=v7~compound_a&t=2.5&kind=waveform").await;
    assert_eq!(status, StatusCode::OK, "{}", String::from_utf8_lossy(&body));
}

#[tokio::test]
async fn refuses_what_it_cannot_draw() {
    let room = Room::new(ramp([true; 3])).await;
    let code = |body: &[u8]| serde_json::from_slice::<Value>(body).unwrap()["error"]["code"].clone();
    for (query, status, expected) in [
        ("version=v7&t=1&kind=spectrum", StatusCode::UNPROCESSABLE_ENTITY, "unknown_kind"),
        ("version=v7&t=1", StatusCode::UNPROCESSABLE_ENTITY, "unknown_kind"),
        ("version=v7&kind=waveform", StatusCode::BAD_REQUEST, "invalid"),
        ("version=v7&t=-1&kind=waveform", StatusCode::BAD_REQUEST, "invalid"),
        ("version=v7&t=NaN&kind=waveform", StatusCode::BAD_REQUEST, "invalid"),
        ("version=a%2Fb&t=1&kind=waveform", StatusCode::BAD_REQUEST, "invalid"),
        ("version=v7~v8&t=1&kind=waveform", StatusCode::BAD_REQUEST, "invalid"),
        ("t=1&kind=waveform", StatusCode::BAD_REQUEST, "invalid"),
        ("version=v7&t=30&kind=waveform", StatusCode::BAD_REQUEST, "outside_timeline"),
    ] {
        let (got, _, body) = room.get(query).await;
        assert_eq!((got, code(&body)), (status, json!(expected)), "{query}");
    }
}

#[tokio::test]
async fn needs_a_session_and_a_running_engine() {
    let room = Room::new(ramp([true; 3])).await;
    let app = crate::app::build(room.harness.state.clone());
    let request = Request::get("/api/projects/p1/scopes?version=v7&t=1&kind=waveform").body(Body::empty()).unwrap();
    assert_eq!(app.oneshot(request).await.unwrap().status(), StatusCode::UNAUTHORIZED);

    let mut room = room;
    let (_status, starting) = watch::channel(EngineStatus::Starting);
    let http = room.harness.state.http.direct().clone();
    room.harness.state.engine_client = EngineClient::new(EngineHandle::from_receiver(starting), http);
    let (status, headers, _) = room.get("version=v7&t=1&kind=waveform").await;
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
    assert!(headers.contains_key(header::RETRY_AFTER));
}

#[tokio::test]
async fn two_are_drawn_at_once_and_the_third_waits() {
    let mut room = Room::new(ramp([true; 3])).await;
    let mut config = (*room.harness.state.config).clone();
    config.ffmpeg = config.data_dir.join("ffmpeg");
    let log = config.data_dir.join("log");
    let script = format!(
        "#!/bin/sh\ncat >/dev/null\necho start >> '{log}'\nsleep 0.4\necho end >> '{log}'\nprintf png\n",
        log = log.display()
    );
    std::fs::create_dir_all(&config.data_dir).unwrap();
    cutroom_core::fixtures::write_program(&config.ffmpeg, &script).unwrap();
    room.harness.state.config = Arc::new(config);

    let one = || room.get("version=v7&t=1&kind=waveform");
    let (a, b, c) = tokio::join!(one(), one(), one());
    assert_eq!([a.0, b.0, c.0], [StatusCode::OK; 3]);
    let mut running = 0;
    let mut most = 0;
    for line in std::fs::read_to_string(log).unwrap().lines() {
        running += if line == "start" { 1 } else { -1 };
        most = most.max(running);
    }
    assert_eq!(most, 2);
}

#[tokio::test(start_paused = true)]
async fn a_wait_for_a_turn_is_bounded() {
    let slots = Semaphore::new(2);
    let _first = turn(&slots).await.unwrap();
    let _second = turn(&slots).await.unwrap();
    let refused = turn(&slots).await.unwrap_err();
    assert_eq!(refused.status(), StatusCode::SERVICE_UNAVAILABLE);
}

#[tokio::test]
async fn a_slow_ffmpeg_is_stopped() {
    let dir = tempfile::tempdir().unwrap();
    let program = dir.path().join("ffmpeg");
    cutroom_core::fixtures::write_program(&program, "#!/bin/sh\nexec sleep 30\n").unwrap();
    let drawn = draw(&program, "null", vec![0; 1 << 20], Duration::from_millis(200));
    let refused = tokio::time::timeout(Duration::from_secs(10), drawn).await.expect("not stopped").unwrap_err();
    assert_eq!(refused.status(), StatusCode::GATEWAY_TIMEOUT);
}
