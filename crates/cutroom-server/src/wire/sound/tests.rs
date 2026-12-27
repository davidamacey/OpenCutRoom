//! The route, the job and the speakers job against stand-ins for Scarlet and the engine.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::body::Body;
use axum::extract::{Path as Segments, State};
use axum::http::{Request, StatusCode, header};
use axum::routing::{get, put};
use axum::{Json, Router};
use cutroom_core::{Job, JobFilter, JobState, PageRequest, Secret, Settings};
use cutroom_engine::{EngineClient, EngineHandle, EngineReady, EngineStatus};
use cutroom_suite::audio::fixtures::{FakeEngine, Reply};
use cutroom_suite::audio::proto::{Analysis, DiarizeRecord, JobResult, SoundEvent, job_event::Kind};
use cutroom_suite::cues::{CueState, Range, cues_for};
use serde_json::{Value, json};
use tokio::sync::watch;
use tower::ServiceExt;

use crate::app_tests::{Harness, harness};
use crate::state::SettingsCache;

/// Two projects with the same linked recording, a photo, and a transcript with a long pause.
#[derive(Clone)]
struct Scarlet {
    file: Arc<Mutex<String>>,
}

async fn media(State(scarlet): State<Scarlet>) -> Json<Value> {
    let path = scarlet.file.lock().unwrap().clone();
    Json(json!({ "media": [
        { "id": "m1", "kind": "video", "storage": "linked", "path": path },
        { "id": "p1", "kind": "image", "storage": "linked", "path": path },
    ] }))
}

async fn transcript() -> Json<Value> {
    let word = |start: f64, end: f64| json!({ "text": "hello", "start": start, "end": end });
    let words = [word(0.0, 1.0), word(6.0, 7.0)];
    Json(json!({ "segments": [{ "id": "s", "start": 0.0, "end": 7.0, "text": "hello", "words": words }] }))
}

struct Room {
    harness: Harness,
    engine: FakeEngine,
    _status: watch::Sender<EngineStatus>,
}

impl Room {
    async fn new() -> Self {
        let mut harness = harness(false).await;
        let engine = FakeEngine::start(&["jobs.diarize", "jobs.analysis.events", "media.loudness"]).unwrap();
        let mut config = (*harness.state.config).clone();
        config.ffmpeg = config.data_dir.join("ffmpeg");
        let script = "#!/bin/sh\nfor last; do :; done\nprintf sound > \"$last\"\n";
        cutroom_core::fixtures::write_program(&config.ffmpeg, script).unwrap();
        let file = config.data_dir.join("talk.mov");
        std::fs::write(&file, "movie").unwrap();
        harness.state.config = Arc::new(config);

        let scarlet = Scarlet { file: Arc::new(Mutex::new(file.display().to_string())) };
        let app = Router::new()
            .route("/api/projects/{project}/media", get(media))
            .route("/api/projects/{project}/media/{media}/transcript", get(transcript))
            .route(
                "/api/projects/{project}/media/{media}/speaker-turns",
                put(|Segments(_): Segments<(String, String)>| async { Json(json!({})) }),
            )
            .with_state(scarlet);
        let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
        let port = listener.local_addr().unwrap().port();
        tokio::spawn(async move { axum::serve(listener, app).await });
        let ready = EngineReady { port, editor_token: Secret::new("editor"), version: None };
        let (status, rx) = watch::channel(EngineStatus::Ready(ready));
        let http = harness.state.http.direct().clone();
        harness.state.engine_client = EngineClient::new(EngineHandle::from_receiver(rx), http);

        let to = engine.config();
        let share = to.share.unwrap();
        harness.state.settings = SettingsCache::new(Settings {
            transcribe_url: Some(to.http_url),
            transcribe_key: to.key,
            audio_grpc_url: to.grpc_url,
            audio_share_dir: Some(share.local.display().to_string()),
            audio_engine_share_dir: Some(share.engine),
            cues_enabled: true,
            ..Settings::default()
        });
        let laugh =
            SoundEvent { label: "laughter".into(), start_s: 2.0, end_s: 3.0, score: 0.8, ..SoundEvent::default() };
        let result = JobResult {
            diarize_records: vec![DiarizeRecord { start_s: 0.0, end_s: 7.0, speaker: "SPEAKER_00".into() }],
            analysis: Some(Analysis { events: vec![laugh], ..Analysis::default() }),
            ..JobResult::default()
        };
        engine.answer([Reply::Events(vec![Kind::Result(Box::new(result))])]);
        Self { harness, engine, _status: status }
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

    /// The page of `project` once no job is left to run.
    async fn settled(&self, project: &str, query: &str) -> Value {
        let settled = async {
            loop {
                let (status, body) = self.get(&format!("/api/projects/{project}/sound-facts{query}")).await;
                assert_eq!(status, StatusCode::OK, "{body}");
                if body["job"].is_null() {
                    return body;
                }
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
        };
        tokio::time::timeout(Duration::from_secs(10), settled).await.expect("still listening")
    }

    async fn jobs(&self) -> Vec<Job> {
        self.harness.state.jobs.list(JobFilter::default(), PageRequest::first()).await.unwrap().items
    }

    fn submits(&self) -> usize {
        self.engine.methods().iter().filter(|m| **m == "Submit").count()
    }
}

#[tokio::test]
async fn a_recording_is_heard_once_and_a_second_request_sends_no_job() {
    let room = Room::new().await;
    let (status, first) = room.get("/api/projects/a/sound-facts").await;
    assert_eq!(status, StatusCode::OK, "{first}");
    assert!(!first["job"].is_null(), "the photo aside, one recording is unheard: {first}");

    let heard = room.settled("a", "").await;
    assert_eq!(room.jobs().await.len(), 1);
    assert_eq!(room.jobs().await[0].state, JobState::Succeeded, "{:?}", room.jobs().await);
    assert_eq!(heard["files"], json!(["m1: -23 LUFS, S1 0:07"]), "{heard}");
    let kinds: Vec<&str> = heard["items"].as_array().unwrap().iter().map(|i| i["kind"].as_str().unwrap()).collect();
    assert_eq!(kinds, ["laughter", "pause"], "{heard}");

    room.settled("a", "").await;
    assert_eq!((room.submits(), room.jobs().await.len()), (1, 1));
    // The same file in another project is copied, not heard again.
    let copied = room.settled("b", "").await;
    assert_eq!((copied["items"].as_array().unwrap().len(), room.submits()), (2, 1), "{copied}");
}

#[tokio::test]
async fn the_speakers_job_leaves_the_facts_and_the_cues_show_them_without_a_backend() {
    let room = Room::new().await;
    let state = &room.harness.state;
    let scarlet = state.clone();
    let media = crate::speakers::media_list(&scarlet, "a").await.unwrap();
    let opened = crate::speakers::open(state, "a", &media[0]).await.unwrap();
    let hearing = super::Hearing::connect(state).await.unwrap();
    let spoken = super::words(state, "a", "m1").await.unwrap();
    let never = tokio_util::sync::CancellationToken::new();
    let wanted = super::Wanted { words: &spoken, speakers: true };
    let turns = hearing.keep(state, "a", &opened, wanted, &|_, _| {}, &never).await.unwrap();
    assert_eq!((turns.unwrap().len(), room.submits()), (1, 1));

    let body = room.settled("a", "").await;
    assert_eq!((body["items"].as_array().unwrap().len(), room.jobs().await.len()), (2, 0), "{body}");
    let cues = cues_for(state, "a", "m1", Range::default()).await.unwrap();
    assert_eq!((cues.state, cues.items.len()), (CueState::Ready, 2), "{cues:?}");

    // New speakers are wanted again, the sound facts are kept.
    let turns = hearing.keep(state, "a", &opened, wanted, &|_, _| {}, &never).await.unwrap();
    assert_eq!((turns.unwrap().len(), room.submits()), (1, 2));
    let last = room.engine.calls().pop().unwrap();
    assert!(last.submit.is_none_or(|s| s.analysis.is_none()), "analysed once");
}

#[tokio::test]
async fn a_failed_run_says_why_and_is_not_started_again_at_once() {
    let room = Room::new().await;
    room.engine.answer([Reply::Refused(tonic::Code::FailedPrecondition, "no such thing".into())]);
    room.settled("a", "").await;
    let body = room.settled("a", "").await;
    assert_eq!((room.jobs().await.len(), room.jobs().await[0].state), (1, JobState::Failed), "{body}");
    let note = body["note"].as_str().unwrap_or_default();
    assert!(note.contains("no such thing"), "{body}");
}

#[tokio::test]
async fn a_file_that_cannot_be_read_is_noted_and_not_tried_again() {
    let room = Room::new().await;
    cutroom_core::fixtures::write_program(&room.harness.state.config.ffmpeg, "#!/bin/sh\necho broken >&2\nexit 1\n")
        .unwrap();
    room.settled("a", "").await;
    let body = room.settled("a", "").await;
    assert_eq!((room.jobs().await.len(), room.submits()), (1, 0), "{body}");
    assert!(body["skipped"][0].as_str().unwrap().starts_with("all: The sound could not be read"), "{body}");
}
