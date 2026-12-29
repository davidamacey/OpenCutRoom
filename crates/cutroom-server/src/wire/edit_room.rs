//! A stand-in for Scarlet with one timeline, for the tests of jobs that end in a proposed change.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::body::Body;
use axum::extract::Path;
use axum::http::{Request, StatusCode, header};
use axum::routing::{get, post};
use axum::{Json, Router};
use cutroom_core::{Job, Secret};
use cutroom_engine::{EngineClient, EngineHandle, EngineReady, EngineStatus};
use serde_json::{Value, json};
use tokio::sync::watch;
use tower::ServiceExt;

use crate::app_tests::{Harness, harness};

/// What Scarlet answers, and what it was given.
#[derive(Default)]
pub(crate) struct Scarlet {
    pub(crate) tracks: Value,
    pub(crate) media: Vec<Value>,
    pub(crate) beats: Value,
    pub(crate) changes: Vec<Value>,
    pub(crate) uploads: Vec<String>,
    /// The files moved in the media bin: which, and what was asked.
    pub(crate) organized: Vec<(String, Value)>,
}

type Shared = Arc<Mutex<Scarlet>>;

pub(crate) struct EditRoom {
    pub(crate) harness: Harness,
    pub(crate) scarlet: Shared,
    _status: watch::Sender<EngineStatus>,
}

/// Every file answers for any id asked: the test has one source. An upload is ready at once, as `new`.
fn app(scarlet: &Shared) -> Router {
    let reads = |pick: fn(&Scarlet) -> Value| {
        let scarlet = Arc::clone(scarlet);
        get(move || {
            let answer = pick(&scarlet.lock().unwrap());
            async { Json(answer) }
        })
    };
    let (uploads, changes, moves) = (Arc::clone(scarlet), Arc::clone(scarlet), Arc::clone(scarlet));
    let organize = post(move |Path(id): Path<String>, Json(body): Json<Value>| {
        moves.lock().unwrap().organized.push((id, body));
        async { Json(json!({})) }
    });
    let upload = post(move |body: axum::body::Bytes| {
        uploads.lock().unwrap().uploads.push(String::from_utf8_lossy(&body).into_owned());
        async { (StatusCode::CREATED, Json(json!({ "media": { "id": "new" } }))) }
    });
    let change = post(move |Json(body): Json<Value>| {
        changes.lock().unwrap().changes.push(body);
        async { (StatusCode::CREATED, Json(json!({ "change": { "id": "ch1" } }))) }
    });
    let header = |_: &Scarlet| json!({ "project": { "id": "p1", "settings": { "fps": 30 } } });
    Router::new()
        .route("/api/projects/p1", reads(header))
        .route("/api/projects/p1/timeline", reads(|s| json!({ "timeline": { "tracks": s.tracks } })))
        .route("/api/projects/p1/media", reads(|s| json!({ "media": s.media })).merge(upload))
        .route("/api/projects/p1/media/{id}/music-beats", reads(|s| s.beats.clone()))
        .route("/api/projects/p1/media/{id}/organize", organize)
        .route("/api/projects/p1/changes", change)
}

impl EditRoom {
    pub(crate) async fn new(scarlet: Scarlet) -> Self {
        let mut harness = harness(false).await;
        let scarlet = Arc::new(Mutex::new(scarlet));
        let app = app(&scarlet);
        let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
        let port = listener.local_addr().unwrap().port();
        tokio::spawn(async move { axum::serve(listener, app).await });
        let ready = EngineReady { port, editor_token: Secret::new("editor"), version: None };
        let (status, rx) = watch::channel(EngineStatus::Ready(ready));
        let http = harness.state.http.direct().clone();
        harness.state.engine = EngineHandle::from_receiver(rx);
        harness.state.engine_client = EngineClient::new(harness.state.engine.clone(), http);
        Self { harness, scarlet, _status: status }
    }

    pub(crate) async fn post(&self, path: &str, body: Value) -> (StatusCode, Value) {
        let token = self.harness.state.api_token.expose();
        let request = Request::post(path)
            .header(header::AUTHORIZATION, format!("Bearer {token}"))
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(body.to_string()))
            .unwrap();
        let response = crate::app::build(self.harness.state.clone()).oneshot(request).await.unwrap();
        let status = response.status();
        let body = axum::body::to_bytes(response.into_body(), 1 << 20).await.unwrap();
        (status, serde_json::from_slice(&body).unwrap_or_default())
    }

    /// Starts a job at `path`.
    pub(crate) async fn start(&self, path: &str, body: Value) -> Job {
        let (status, accepted) = self.post(path, body).await;
        assert_eq!(status, StatusCode::ACCEPTED, "{accepted}");
        self.harness.state.jobs.get(accepted["job"]["id"].as_str().unwrap().parse().unwrap()).await.unwrap()
    }

    /// The job once `ready` holds for it.
    pub(crate) async fn until(&self, job: &Job, ready: impl Fn(&Job) -> bool) -> Job {
        let wait = async {
            loop {
                let now = self.harness.state.jobs.get(job.id).await.unwrap();
                if ready(&now) {
                    return now;
                }
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
        };
        tokio::time::timeout(Duration::from_secs(20), wait).await.expect("the job did not get there")
    }

    /// Runs the job at `path` to its end.
    pub(crate) async fn run(&self, path: &str, body: Value) -> Job {
        let job = self.start(path, body).await;
        self.until(&job, |job| job.state.is_finished()).await
    }
}
