//! The backend client against a fake `OpenTranscribe` (wiremock), and the routes with a fake server state.

use std::collections::HashMap;
use std::future::{Future, ready};
use std::sync::{Arc, Mutex};

use serde_json::{Value, json};
use uuid::Uuid;
use wiremock::matchers::{header, method, path, query_param, query_param_is_missing};
use wiremock::{Mock, MockServer, ResponseTemplate};

use cutroom_core::store::sound_facts::{SoundAnalysis, SoundMoment};

use super::client::MAX_EVENT_PAGES;
use super::{CueError, CueSettings, CuesState, TranscribeBackend, router};

const TOKEN: &str = "otst_test_token";
const FILE: &str = "9a1b2c3d-0000-4000-8000-0000000000ff";

fn fixture(name: &str) -> Value {
    let text = match name {
        "events" => include_str!("fixtures/voice_events.json"),
        _ => include_str!("fixtures/segments.json"),
    };
    serde_json::from_str(text).unwrap()
}

async fn answer(server: &MockServer, at: &str, body: Value) {
    Mock::given(method("GET"))
        .and(path(at))
        .and(header("authorization", format!("Bearer {TOKEN}").as_str()))
        .respond_with(ResponseTemplate::new(200).set_body_json(body))
        .mount(server)
        .await;
}

async fn backend() -> MockServer {
    let server = MockServer::start().await;
    answer(&server, &format!("/api/files/{FILE}/voice-events"), fixture("events")).await;
    answer(&server, &format!("/api/files/{FILE}/segments"), fixture("segments")).await;
    server
}

fn file() -> Uuid {
    Uuid::parse_str(FILE).unwrap()
}

#[tokio::test]
async fn the_client_reads_events_then_segments_with_the_token() {
    let server = backend().await;
    let read = TranscribeBackend::new(&server.uri(), TOKEN).unwrap().read(file()).await.unwrap();
    assert_eq!((read.events.len(), read.segments.len(), read.truncated), (1, 1, false));
    let asked = server.received_requests().await.unwrap();
    assert_eq!(asked[0].url.query(), Some("limit=500"));
    assert_eq!(asked[1].url.query(), Some("segment_limit=2000&include=voice"));
}

#[tokio::test]
async fn the_client_follows_cursors_and_stops_at_its_bound() {
    let server = MockServer::start().await;
    let at = format!("/api/files/{FILE}/voice-events");
    let page = json!({"items": [], "next_cursor": "more", "slots": []});
    Mock::given(method("GET"))
        .and(path(&at))
        .respond_with(ResponseTemplate::new(200).set_body_json(page))
        .mount(&server)
        .await;
    answer(&server, &format!("/api/files/{FILE}/segments"), json!({"transcript_segments": []})).await;
    let read = TranscribeBackend::new(&server.uri(), TOKEN).unwrap().read(file()).await.unwrap();
    assert!(read.truncated);
    assert_eq!(read.events.len(), MAX_EVENT_PAGES);
    let asked = server.received_requests().await.unwrap();
    assert_eq!(asked[1].url.query(), Some("limit=500&cursor=more"));
    // The event cursor is never sent as the segment cursor.
    assert!(asked.last().unwrap().url.query().is_some_and(|q| !q.contains("cursor")), "{:?}", asked.last());
}

#[tokio::test]
async fn redaction_pending_stops_the_read() {
    let server = MockServer::start().await;
    let pending = json!({"items": [], "slots": [], "redaction_pending": true, "redaction_status": "scanning"});
    answer(&server, &format!("/api/files/{FILE}/voice-events"), pending).await;
    let read = TranscribeBackend::new(&server.uri(), TOKEN).unwrap().read(file()).await.unwrap();
    assert!(read.events[0].redaction_pending && read.segments.is_empty());
    assert_eq!(server.received_requests().await.unwrap().len(), 1);
}

#[tokio::test]
async fn refusals_and_missing_files_are_told_apart() {
    let server = MockServer::start().await;
    let at = format!("/api/files/{FILE}/voice-events");
    Mock::given(method("GET"))
        .and(path(&at))
        .and(query_param_is_missing("cursor"))
        .respond_with(
            ResponseTemplate::new(403).set_body_json(json!({"detail": {"code": "service_token_scope_required"}})),
        )
        .mount(&server)
        .await;
    let client = TranscribeBackend::new(&server.uri(), TOKEN).unwrap();
    assert!(matches!(client.read(file()).await, Err(CueError::Refused)));
    let other = Uuid::new_v4();
    assert!(matches!(client.read(other).await, Err(CueError::NoFile)));
    assert!(matches!(TranscribeBackend::new("ftp://x", TOKEN), Err(CueError::BadBaseUrl)));
    let bad = MockServer::start().await;
    Mock::given(method("GET"))
        .and(query_param("limit", "500"))
        .respond_with(ResponseTemplate::new(200).set_body_string("not json"))
        .mount(&bad)
        .await;
    assert!(matches!(TranscribeBackend::new(&bad.uri(), TOKEN).unwrap().read(file()).await, Err(CueError::BadAnswer)));
}

#[derive(Clone, Default)]
struct State {
    settings: CueSettings,
    links: Arc<Mutex<HashMap<(String, String), String>>>,
    heard: Option<(SoundAnalysis, Vec<SoundMoment>)>,
}

impl CuesState for State {
    fn heard(
        &self,
        _: String,
        _: String,
    ) -> impl Future<Output = Result<Option<(SoundAnalysis, Vec<SoundMoment>)>, CueError>> + Send {
        ready(Ok(self.heard.clone()))
    }

    fn cue_settings(&self) -> impl Future<Output = CueSettings> + Send {
        ready(self.settings.clone())
    }

    fn transcribe_link(
        &self,
        project: String,
        media: String,
    ) -> impl Future<Output = Result<Option<String>, CueError>> + Send {
        ready(Ok(self.links.lock().unwrap().get(&(project, media)).cloned()))
    }

    fn set_transcribe_link(
        &self,
        project: String,
        media: String,
        file: String,
    ) -> impl Future<Output = Result<(), CueError>> + Send {
        self.links.lock().unwrap().insert((project, media), file);
        ready(Ok(()))
    }

    fn remove_transcribe_link(
        &self,
        project: String,
        media: String,
    ) -> impl Future<Output = Result<bool, CueError>> + Send {
        ready(Ok(self.links.lock().unwrap().remove(&(project, media)).is_some()))
    }
}

async fn serve(state: State) -> String {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let app = router::<State>().split_for_parts().0.with_state(state);
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    base
}

async fn call(request: reqwest::RequestBuilder) -> (u16, Value) {
    let response = request.send().await.unwrap();
    let status = response.status().as_u16();
    (status, response.json().await.unwrap_or(Value::Null))
}

#[tokio::test]
async fn cues_are_off_by_default_and_ask_nothing() {
    let base = serve(State::default()).await;
    let (status, body) = call(reqwest::Client::new().get(format!("{base}/api/projects/p1/media/m1/cues"))).await;
    assert_eq!((status, &body["state"], &body["emotion"]), (200, &json!("off"), &json!("off")));
    let unset = State { settings: CueSettings { enabled: true, ..CueSettings::default() }, ..State::default() };
    let base = serve(unset).await;
    let (_, body) = call(reqwest::Client::new().get(format!("{base}/api/projects/p1/media/m1/cues"))).await;
    assert_eq!(body["state"], "not_set_up");
}

#[tokio::test]
async fn a_linked_media_gets_its_cues_in_range() {
    let server = backend().await;
    let settings = CueSettings {
        enabled: true,
        emotion: false,
        backend_url: Some(server.uri()),
        backend_token: Some(TOKEN.into()),
    };
    let base = serve(State { settings, ..State::default() }).await;
    let http = reqwest::Client::new();
    let cues = format!("{base}/api/projects/p1/media/m1/cues");
    assert_eq!(call(http.get(&cues)).await.1["state"], "unlinked");
    let (status, body) = call(http.put(format!("{cues}/link")).json(&json!({"file_uuid": FILE}))).await;
    assert_eq!((status, &body["file_uuid"]), (200, &json!(FILE)));
    let (status, body) = call(http.get(format!("{cues}?from=0&to=20"))).await;
    assert_eq!((status, &body["state"], &body["file_uuid"]), (200, &json!("ready"), &json!(FILE)));
    let kinds: Vec<_> = body["items"].as_array().unwrap().iter().map(|c| c["kind"].as_str().unwrap()).collect();
    assert_eq!(kinds, ["delivery", "delivery", "event", "delivery", "delivery"]);
    assert_eq!(call(http.delete(format!("{cues}/link"))).await.0, 204);
    assert_eq!(call(http.delete(format!("{cues}/link"))).await.0, 404);
}

#[tokio::test]
async fn bad_requests_are_refused_before_any_call() {
    let base = serve(State::default()).await;
    let http = reqwest::Client::new();
    for url in [
        "/api/projects/p1/media/m1/cues?from=5&to=1",
        "/api/projects/p1/media/m1/cues?from=-1",
        "/api/projects/p.1/media/m1/cues",
    ] {
        assert_eq!(call(http.get(format!("{base}{url}"))).await.0, 400, "{url}");
    }
    let (status, _) =
        call(http.put(format!("{base}/api/projects/p1/media/m1/cues/link")).json(&json!({"file_uuid": "x"}))).await;
    assert_eq!(status, 400);
}

/// What the engine heard: a laugh the library also has, a long pause, and a guess at an emotion.
fn heard() -> (SoundAnalysis, Vec<SoundMoment>) {
    let moment = |kind: &str, label: &str, start_s: f64, end_s: f64| SoundMoment {
        kind: kind.into(),
        label: label.into(),
        start_s,
        end_s,
        score: 0.8,
    };
    let analysis = SoundAnalysis {
        project: "p1".into(),
        media_id: "m1".into(),
        file_key: "f".into(),
        engine_key: "e".into(),
        facts: json!({ "skipped": [{ "part": "noise", "reason": "no room" }] }),
    };
    let moments = vec![
        moment("pause", "long pause", 50.0, 54.0),
        moment("laughter", "laughter", 12.5, 14.0),
        moment("emotion", "happy", 1.0, 2.0),
    ];
    (analysis, moments)
}

fn named(body: &Value) -> Vec<(&str, f64)> {
    let items = body["items"].as_array().unwrap().iter();
    items.map(|c| (c["code"].as_str().unwrap(), c["start"].as_f64().unwrap())).collect()
}

#[tokio::test]
async fn cues_appear_without_a_backend_token() {
    let settings = CueSettings { enabled: true, ..CueSettings::default() };
    let base = serve(State { settings, heard: Some(heard()), ..State::default() }).await;
    let url = format!("{base}/api/projects/p1/media/m1/cues");
    let (status, body) = call(reqwest::Client::new().get(&url)).await;
    assert_eq!((status, &body["state"], &body["file_uuid"]), (200, &json!("ready"), &Value::Null), "{body}");
    assert_eq!(named(&body), [("laughter", 12.5), ("long_pause", 50.0)], "emotion is off by default");
    assert_eq!(body["slots"], json!([{ "slot": "noise", "state": "skipped", "reason": "no room" }]));
    let (_, body) = call(reqwest::Client::new().get(format!("{url}?from=40"))).await;
    assert_eq!(named(&body), [("long_pause", 50.0)]);
}

#[tokio::test]
async fn a_linked_file_adds_what_the_engine_did_not_hear() {
    let server = backend().await;
    let settings = CueSettings {
        enabled: true,
        emotion: true,
        backend_url: Some(server.uri()),
        backend_token: Some(TOKEN.into()),
    };
    let state = State { settings: settings.clone(), heard: Some(heard()), ..State::default() };
    state.links.lock().unwrap().insert(("p1".into(), "m1".into()), FILE.into());
    let base = serve(state.clone()).await;
    let url = format!("{base}/api/projects/p1/media/m1/cues");
    let (_, body) = call(reqwest::Client::new().get(&url)).await;
    let laughs: Vec<_> = named(&body).into_iter().filter(|(code, _)| *code == "laughter").collect();
    assert_eq!(laughs, [("laughter", 12.5)], "the library's laugh at the same moment is left out: {body}");
    assert!(named(&body).iter().any(|(code, _)| *code == "applause"), "{body}");
    assert_eq!(body["file_uuid"], FILE);

    // A library that does not answer does not hide what the engine heard.
    let gone = CueSettings { backend_url: Some("http://127.0.0.1:1".into()), ..settings };
    let base = serve(State { settings: gone, ..state }).await;
    let (status, body) = call(reqwest::Client::new().get(format!("{base}/api/projects/p1/media/m1/cues"))).await;
    assert_eq!((status, &body["state"]), (200, &json!("ready")), "{body}");
    let library = body["slots"].as_array().unwrap().iter().find(|s| s["slot"] == "library").unwrap();
    assert_eq!(library["state"], "failed");
}
