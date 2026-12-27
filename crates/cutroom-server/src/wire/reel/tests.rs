//! The route against a stand-in for Scarlet, with the facts kept in our store.

use std::sync::{Arc, Mutex};

use axum::body::Body;
use axum::extract::{Path, Query, State};
use axum::http::{Request, StatusCode, header};
use axum::routing::get;
use axum::{Json, Router};
use cutroom_core::store::sound_facts::{SoundAnalysis, SoundMoment};
use cutroom_core::store::suite_links::{LibraryFacts, SuiteLink};
use cutroom_core::{Secret, now_ms};
use cutroom_engine::{EngineClient, EngineHandle, EngineReady, EngineStatus};
use cutroom_suite::facts::LIBRARY_SERVICE;
use serde_json::{Value, json};
use tokio::sync::watch;
use tower::ServiceExt;

use crate::app_tests::{Harness, harness};

/// The versions of the timeline asked for.
type Asked = Arc<Mutex<Vec<String>>>;

async fn media() -> Json<Value> {
    Json(json!({ "media": [
        { "id": "m1", "kind": "video" }, { "id": "m2", "kind": "video" }, { "id": "mu", "kind": "audio" },
    ] }))
}

fn clip(id: &str, media: &str, at: f64, from: f64, to: f64) -> Value {
    json!({ "id": id, "kind": "media", "mediaId": media, "timelineIn": at, "sourceIn": from, "sourceOut": to })
}

async fn timeline(State(asked): State<Asked>, Query(query): Query<Vec<(String, String)>>) -> Json<Value> {
    let version = query.into_iter().find(|(key, _)| key == "version").map(|(_, v)| v).unwrap_or_default();
    asked.lock().unwrap().push(version.clone());
    // The mix is one shot shorter than what is open.
    let mut video = vec![clip("c1", "m1", 0.0, 1.0, 3.0)];
    if version == "head" {
        video.push(clip("c2", "m2", 2.0, 1.0, 3.0));
    }
    Json(json!({ "timeline": { "tracks": [
        { "kind": "video", "clips": video },
        { "kind": "audio", "clips": [clip("cm", "mu", 0.0, 0.0, 4.0)] },
    ] } }))
}

async fn transcript(Path((_, media)): Path<(String, String)>) -> Result<Json<Value>, StatusCode> {
    if media != "m1" {
        return Err(StatusCode::NOT_FOUND);
    }
    let word = json!({ "text": "Margaret", "start": 2.5, "end": 3.5 });
    Ok(Json(json!({ "segments": [{ "start": 2.5, "end": 3.5, "text": "Margaret", "words": [word] }] })))
}

async fn beats() -> Json<Value> {
    Json(json!({ "tempo": { "bpm": 120 }, "beats": [0.0, 0.5, 1.0, 1.5, 2.0, 2.5, 3.0, 3.5, 4.0] }))
}

struct Room {
    harness: Harness,
    asked: Asked,
    _status: watch::Sender<EngineStatus>,
}

impl Room {
    async fn new() -> Self {
        let mut harness = harness(false).await;
        let asked = Asked::default();
        let app = Router::new()
            .route("/api/projects/{project}/media", get(media))
            .route("/api/projects/{project}/timeline", get(timeline))
            .route(
                "/api/projects/{project}/branches",
                get(|| async { Json(json!({ "branches": [{ "name": "Teaser", "head": "v7" }] })) }),
            )
            .route("/api/projects/{project}/media/{media}/transcript", get(transcript))
            .route("/api/projects/{project}/media/{media}/music-beats", get(beats))
            .with_state(Arc::clone(&asked));
        let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
        let port = listener.local_addr().unwrap().port();
        tokio::spawn(async move { axum::serve(listener, app).await });
        let ready = EngineReady { port, editor_token: Secret::new("editor"), version: None };
        let (status, rx) = watch::channel(EngineStatus::Ready(ready));
        let http = harness.state.http.direct().clone();
        harness.state.engine = EngineHandle::from_receiver(rx);
        harness.state.engine_client = EngineClient::new(harness.state.engine.clone(), http);
        Self { harness, asked, _status: status }
    }

    /// `m1` and `m2` are one stack of near copies; both were heard, with a laugh in `m2`.
    async fn keep_facts(&self) {
        let store = &self.harness.state.store;
        for media in ["m1", "m2"] {
            let remote = format!("r-{media}");
            let link = SuiteLink {
                project: "p".into(),
                media_id: media.into(),
                service: LIBRARY_SERVICE.into(),
                remote_id: remote.clone(),
                op_project: None,
                created_at: 0,
            };
            store.upsert_suite_links(vec![link]).await.unwrap();
            let facts =
                LibraryFacts { stack_id: Some("stack".into()), read_at: Some(now_ms()), ..LibraryFacts::default() };
            store.set_library_facts("p".into(), LIBRARY_SERVICE.into(), remote, facts).await.unwrap();
            let analysis = SoundAnalysis {
                project: "p".into(),
                media_id: media.into(),
                file_key: media.into(),
                engine_key: "e".into(),
                facts: json!({ "loudness_lufs": -20.0, "background_db": -50.0 }),
            };
            let laugh =
                SoundMoment { kind: "laughter".into(), label: "laughter".into(), start_s: 0.5, end_s: 1.5, score: 0.9 };
            let moments = if media == "m2" { vec![laugh] } else { Vec::new() };
            store.save_sound(analysis, moments).await.unwrap();
        }
    }

    async fn get(&self, path: &str) -> (StatusCode, Value) {
        let token = self.harness.state.api_token.expose();
        let request = Request::get(path).header(header::AUTHORIZATION, format!("Bearer {token}"));
        let app = crate::app::build(self.harness.state.clone());
        let response = app.oneshot(request.body(Body::empty()).unwrap()).await.unwrap();
        let status = response.status();
        let body = axum::body::to_bytes(response.into_body(), 1 << 20).await.unwrap();
        (status, serde_json::from_slice(&body).unwrap_or_default())
    }
}

fn check<'a>(body: &'a Value, name: &str) -> &'a Value {
    body["checks"].as_array().and_then(|all| all.iter().find(|c| c["name"] == name)).unwrap_or(&Value::Null)
}

#[tokio::test]
async fn the_kept_facts_the_transcripts_and_the_beats_reach_the_checks() {
    let room = Room::new().await;
    room.keep_facts().await;
    let (status, body) = room.get("/api/projects/p/reel-check?target_s=4").await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(check(&body, "beats")["status"], "passed", "{body}");
    assert_eq!(body["beat_offsets"], json!([{ "at_s": 2.0, "off_s": 0.0 }]));
    assert_eq!(check(&body, "near_copies")["findings"][0]["media"], json!(["m1", "m2"]), "{body}");
    // m1's word runs over its cut at 3.0; m2 has no transcript, so the check is never "passed".
    assert_eq!(check(&body, "words")["findings"][0]["edge"], "end", "{body}");
    assert!(check(&body, "words")["reason"].as_str().is_some_and(|r| r.contains("m2")), "{body}");
    assert_eq!(check(&body, "laughs")["findings"][0]["edge"], "start", "{body}");
    assert_eq!(check(&body, "loud")["status"], "passed", "{body}");
    assert!(!body.to_string().contains("Margaret"), "no word of the footage is in a report: {body}");
}

#[tokio::test]
async fn without_facts_the_checks_that_need_them_are_not_done() {
    let room = Room::new().await;
    let (status, body) = room.get("/api/projects/p/reel-check").await;
    assert_eq!(status, StatusCode::OK, "{body}");
    for name in ["near_copies", "laughs", "loud", "noisy", "length"] {
        assert_eq!(check(&body, name)["status"], "not_done", "{name}: {body}");
    }
    assert_eq!(check(&body, "gaps")["status"], "passed", "{body}");
}

#[tokio::test]
async fn a_mix_is_read_by_its_newest_version_and_an_unknown_one_is_a_404() {
    let room = Room::new().await;
    let (status, body) = room.get("/api/projects/p/reel-check?mix=Teaser").await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(*room.asked.lock().unwrap(), ["v7"]);
    let (status, body) = room.get("/api/projects/p/reel-check?mix=Gone").await;
    assert_eq!(status, StatusCode::NOT_FOUND, "{body}");
}

#[tokio::test]
async fn a_request_that_cannot_be_used_is_refused() {
    let room = Room::new().await;
    for query in ["?target_s=0", "?target_s=nan", "?music=a%2Fb", "?target_s=abc"] {
        let (status, body) = room.get(&format!("/api/projects/p/reel-check{query}")).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{query}: {body}");
    }
}
