//! Scarlet and the engine are both stand-ins on loopback.

use std::sync::{Arc, Mutex};

use axum::extract::{Path as Segments, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::{get, put};
use axum::{Json, Router};
use cutroom_core::{Job, JobFilter, JobState, PageRequest, Secret, Settings};
use cutroom_engine::{EngineClient, EngineHandle, EngineReady, EngineStatus};
use cutroom_suite::audio::fixtures::{FakeEngine, Reply, turns};
use cutroom_suite::audio::proto::{AsrFamily, JobResult, job_event::Kind};
use cutroom_suite::audio::{Engine, Listening};
use tokio::sync::watch;

use super::*;
use crate::app_tests::{Harness, harness};
use crate::state::SettingsCache;

const BEFORE: &str = "2026-12-26T09:00:00.000Z";
const START: &str = "2026-12-26T10:00:00.000Z";
const DONE: &str = "2026-12-26T10:05:00.000Z";

/// What the stand-in for Scarlet says, and the speaker turns it was sent.
struct Scarlet {
    updated: String,
    activity: Value,
    media: Value,
    takes: StatusCode,
    given: Vec<Value>,
}

type Shared = Arc<Mutex<Scarlet>>;

async fn projects(State(scarlet): State<Shared>) -> Json<Value> {
    let scarlet = scarlet.lock().unwrap();
    Json(json!({ "projects": [{ "id": "p1", "updatedAt": scarlet.updated, "activity": scarlet.activity }] }))
}

async fn media(State(scarlet): State<Shared>) -> Json<Value> {
    Json(json!({ "media": [scarlet.lock().unwrap().media] }))
}

async fn take(
    State(scarlet): State<Shared>,
    Segments((project, media)): Segments<(String, String)>,
    Json(body): Json<Value>,
) -> Response {
    assert_eq!((project.as_str(), media.as_str()), ("p1", "m1"));
    let mut scarlet = scarlet.lock().unwrap();
    scarlet.given.push(body);
    let answer = json!({ "media": {}, "error": { "code": "media_changed", "message": "It changed." } });
    (scarlet.takes, Json(answer)).into_response()
}

struct Room {
    harness: Harness,
    scarlet: Shared,
    engine: FakeEngine,
    follower: Follower,
    _status: watch::Sender<EngineStatus>,
}

impl Room {
    /// One project with one recording in the library, whose transcript was complete before the start.
    async fn new() -> Self {
        let mut harness = harness(false).await;
        let engine = FakeEngine::start(&["jobs.asr", "jobs.diarize"]).unwrap();
        let mut config = (*harness.state.config).clone();
        config.ffmpeg = config.data_dir.join("ffmpeg");
        let folder = config.engine_data_dir().join("projects/p1/media");
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join("talk.mov"), "movie").unwrap();
        let script = "#!/bin/sh\nfor last; do :; done\nprintf 'whole file' > \"$last\"\n";
        cutroom_core::fixtures::write_program(&config.ffmpeg, script).unwrap();
        harness.state.config = Arc::new(config);

        let scarlet = Arc::new(Mutex::new(Scarlet {
            updated: BEFORE.into(),
            activity: json!([]),
            media: json!({ "id": "m1", "path": "talk.mov", "lastTranscription": { "completedAt": BEFORE } }),
            takes: StatusCode::OK,
            given: Vec::new(),
        }));
        let app = Router::new()
            .route("/api/projects", get(projects))
            .route("/api/projects/{project}/media", get(media))
            .route("/api/projects/{project}/media/{media}/speaker-turns", put(take))
            .with_state(Arc::clone(&scarlet));
        let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
        let port = listener.local_addr().unwrap().port();
        tokio::spawn(async move { axum::serve(listener, app).await });
        let ready = EngineReady { port, editor_token: Secret::new("editor"), version: None };
        let (status, rx) = watch::channel(EngineStatus::Ready(ready));
        let http = harness.state.http.direct().clone();
        harness.state.engine_client = EngineClient::new(EngineHandle::from_receiver(rx), http);
        let follower = Follower::new(START.parse().unwrap());
        let mut room = Self { harness, scarlet, engine, follower, _status: status };
        room.reach(true);
        room
    }

    /// Sets the engine up in the settings, or nothing.
    fn reach(&mut self, set_up: bool) {
        let to = self.engine.config();
        let share = to.share.unwrap();
        let settings = Settings {
            transcribe_url: Some(to.http_url),
            transcribe_key: to.key,
            audio_grpc_url: to.grpc_url,
            audio_share_dir: Some(share.local.display().to_string()),
            audio_engine_share_dir: Some(share.engine),
            ..Settings::default()
        };
        self.harness.state.settings = SettingsCache::new(if set_up { settings } else { Settings::default() });
    }

    fn transcribed(&self, at: &str) {
        let mut scarlet = self.scarlet.lock().unwrap();
        scarlet.media["lastTranscription"]["completedAt"] = at.into();
    }

    async fn look(&mut self) {
        self.follower.look(&self.harness.state).await.unwrap();
    }

    async fn jobs(&self) -> Vec<Job> {
        self.harness.state.jobs.list(JobFilter::default(), PageRequest::first()).await.unwrap().items
    }

    /// The one job, once it has ended.
    async fn ended(&self) -> Job {
        let ended = async {
            loop {
                let mut jobs = self.jobs().await;
                assert_eq!(jobs.len(), 1, "{jobs:?}");
                let job = jobs.remove(0);
                if !matches!(job.state, JobState::Queued | JobState::Running) {
                    return job;
                }
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        };
        tokio::time::timeout(Duration::from_secs(10), ended).await.expect("the job did not end")
    }

    fn given(&self) -> Vec<Value> {
        self.scarlet.lock().unwrap().given.clone()
    }

    /// A transcript that is complete after the start, seen by a look.
    async fn finish_a_transcript(&mut self) {
        self.scarlet.lock().unwrap().activity = json!([{ "kind": "transcribing", "count": 1 }]);
        self.look().await;
        self.scarlet.lock().unwrap().activity = json!([]);
        self.transcribed(DONE);
        self.look().await;
    }
}

#[tokio::test]
async fn a_file_transcribed_in_three_windows_gets_its_speakers_from_one_call() {
    let mut room = Room::new().await;
    room.engine.answer([Reply::Events(vec![Kind::Result(Box::default())])]);
    let config = room.engine.config();
    let window = room.harness.state.config.data_dir.join("window.wav");
    std::fs::write(&window, "a window").unwrap();
    for _ in 0..3 {
        let heard = Listening { wav: &window, language: None, prompt: None, model: None };
        let engine = Engine::connect(&config).await.unwrap();
        let words: JobResult = engine.words(heard, &|_, _| {}, &CancellationToken::new()).await.unwrap();
        assert_eq!(words.diarize_records.len(), 0);
    }
    room.engine.answer([Reply::Events(vec![turns(&[(0.0, 4.5, "SPEAKER_01"), (4.5, 9.0, "SPEAKER_00")])])]);
    room.finish_a_transcript().await;
    room.look().await;

    let job = room.ended().await;
    assert_eq!((job.state, job.result), (JobState::Succeeded, Some(json!({ "turns": 2 }))));
    let submits = room.engine.calls();
    let listening: Vec<_> = submits.iter().filter(|c| c.submit.as_ref().unwrap().diarization.is_some()).collect();
    assert_eq!((submits.len(), listening.len()), (4, 1));
    assert_eq!(listening[0].sound.as_deref(), Some(&b"whole file"[..]));
    let asr = listening[0].submit.clone().unwrap().asr.unwrap();
    assert_eq!(asr.family(), AsrFamily::External, "nothing is transcribed twice");

    let given = room.given();
    assert_eq!(given.len(), 1, "{given:?}");
    let expected = json!([{ "start": 0.0, "end": 4.5, "speaker": 1 }, { "start": 4.5, "end": 9.0, "speaker": 2 }]);
    assert_eq!(given[0]["turns"], expected);
    let file = room.harness.state.config.engine_data_dir().join("projects/p1/media/talk.mov");
    let modified = std::fs::metadata(file).unwrap().modified().unwrap().duration_since(UNIX_EPOCH).unwrap();
    assert_eq!(given[0]["heard"]["size"], 5);
    assert!((given[0]["heard"]["mtimeMs"].as_f64().unwrap() - modified.as_secs_f64() * 1000.0).abs() < 1.0);
    assert_eq!(room.engine.shared_files().unwrap(), 0);
}

#[tokio::test]
async fn only_a_new_transcript_starts_a_job() {
    let mut room = Room::new().await;
    // An edit makes the project worth a look, but its transcript is an old one.
    room.look().await;
    room.scarlet.lock().unwrap().updated = DONE.into();
    room.look().await;
    assert_eq!(room.jobs().await.len(), 0);
    // The same file, transcribed again within the time the project is watched.
    room.engine.answer([Reply::Events(vec![turns(&[])])]);
    room.transcribed(DONE);
    room.look().await;
    room.look().await;
    assert_eq!(room.ended().await.state, JobState::Succeeded);
}

#[tokio::test]
async fn without_an_engine_scarlet_is_told_to_find_the_speakers_itself() {
    let no_turns = [json!({ "turns": null })];
    let mut room = Room::new().await;
    room.reach(false);
    room.finish_a_transcript().await;
    let job = room.ended().await;
    assert_eq!(job.state, JobState::Succeeded, "{job:?}");
    assert!(job.result.unwrap()["reason"].as_str().unwrap().contains("not set up"));
    assert_eq!(room.given(), no_turns);

    // An engine without the feature is told apart in words, and is not asked.
    let mut room = Room::new().await;
    room.engine.script().features = vec!["jobs.asr".into()];
    room.finish_a_transcript().await;
    let job = room.ended().await;
    assert!(job.result.unwrap()["reason"].as_str().unwrap().contains("speaker recognition"));
    assert_eq!(room.given(), no_turns);
    assert!(room.engine.calls().is_empty());

    // A job that fails there fails here too, and Scarlet does not wait for it.
    let mut room = Room::new().await;
    room.engine.answer([Reply::Refused(tonic::Code::InvalidArgument, "undecodable".into())]);
    room.finish_a_transcript().await;
    let job = room.ended().await;
    assert_eq!(job.state, JobState::Failed);
    assert!(job.error.unwrap().contains("undecodable"));
    assert_eq!(room.given(), no_turns);
}

#[tokio::test]
async fn a_cancel_in_the_page_stops_the_job_in_the_engine() {
    let mut room = Room::new().await;
    room.engine.answer([Reply::Silence]);
    room.finish_a_transcript().await;
    for _ in 0..500 {
        if room.engine.methods() == ["Submit"] {
            break;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    let id = room.jobs().await[0].id;
    room.harness.state.jobs.cancel(id).await.unwrap();
    assert_eq!(room.ended().await.state, JobState::Cancelled);
    assert_eq!(room.engine.methods(), ["Submit", "Cancel"]);
    assert_eq!(room.engine.shared_files().unwrap(), 0);
    assert_eq!(room.given(), [json!({ "turns": null })]);
}

#[tokio::test]
async fn turns_of_a_file_that_has_changed_are_dropped() {
    let mut room = Room::new().await;
    room.scarlet.lock().unwrap().takes = StatusCode::CONFLICT;
    room.engine.answer([Reply::Events(vec![turns(&[(0.0, 1.0, "SPEAKER_00")])])]);
    room.finish_a_transcript().await;
    let job = room.ended().await;
    assert_eq!(job.result, Some(json!({ "turns": null, "reason": "It changed." })));
    assert_eq!(room.given().len(), 1);
}

#[tokio::test]
async fn a_file_outside_the_project_is_not_read_and_the_confirmed_mix_is_heard() {
    let dir = tempfile::tempdir().unwrap();
    let folder = dir.path().join("media");
    std::fs::create_dir(&folder).unwrap();
    std::fs::write(dir.path().join("private.mov"), "x").unwrap();
    let media = |value: Value| serde_json::from_value::<Media>(value).unwrap();
    let outside = media(json!({ "id": "m", "path": "../private.mov" }));
    assert!(outside.file(&folder).await.is_err());
    let linked = json!({ "id": "m", "storage": "linked", "path": dir.path().join("private.mov") });
    assert!(media(linked).file(&folder).await.is_ok());

    assert_eq!(outside.track(), None);
    let roles = json!({ "id": "m", "path": "a", "audioTrack": 1, "voiceRoles": { "me": 1, "other": 2 } });
    assert_eq!(media(roles).track(), Some(json!(2)));
}

#[test]
fn a_file_without_a_sound_track_has_no_sound_to_analyse() {
    let media = |fields: serde_json::Value| {
        let mut base = serde_json::json!({ "id": "m1", "path": "a.mov" });
        base.as_object_mut().unwrap().extend(fields.as_object().unwrap().clone());
        serde_json::from_value::<Media>(base).unwrap()
    };

    // The mask video the app makes is video with no sound track.
    assert!(!media(serde_json::json!({ "kind": "video", "hasAudio": false })).has_sound());
    assert!(media(serde_json::json!({ "kind": "video", "hasAudio": true })).has_sound());
    assert!(media(serde_json::json!({ "kind": "audio" })).has_sound());
    assert!(!media(serde_json::json!({ "kind": "image" })).has_sound());
}
