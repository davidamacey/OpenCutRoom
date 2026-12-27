//! What the editor's buttons send to the library (`cutroom_suite::memory_job`, `cutroom_suite::op::write`): the routes
//! and their jobs. Both need the write key and the editor's own session: the assistant's token is refused, and neither
//! the assistant nor Open `WebUI` has a tool for them.

use std::time::Duration;

use axum::Json;
use axum::extract::rejection::{JsonRejection, PathRejection};
use axum::extract::{Path, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::IntoResponse;
use axum::routing::post;
use cutroom_core::id::safe_segment;
use cutroom_core::{Job, JobContext, JobFailure, JobKind, JobState, Jobs, Settings};
use cutroom_engine::exports::check_films_dir;
use cutroom_suite::memory_job::{MemoryContext, MemoryDraft, MemoryRequest, draft_memory};
use cutroom_suite::op::write::WriteClient;
use cutroom_suite::op::write::send::{Folders, SendContext, SendReport, SendRequest, Waits, send_footage};
use cutroom_suite::{OpClient, SuiteError, SuiteState};
use serde::Serialize;
use serde_json::{Value, json};
use tokio::sync::Mutex;
use utoipa::{OpenApi, ToSchema};
use utoipa_axum::router::OpenApiRouter;

use crate::auth::is_internal_caller;
use crate::import_guard::import_roots;
use crate::state::AppState;
use crate::wire::suite::{op_client, queued};

/// The job kind of a memory from a sentence.
const MEMORY_KIND: &str = "op_memory";
/// The job kind that sends footage.
const SEND_KIND: &str = "op_send";
/// How often the library's memory job is looked at.
const MEMORY_POLL: Duration = Duration::from_secs(2);
/// How many earlier jobs of a kind are searched for the same press.
const EARLIER: u32 = 50;
/// Held from looking for the same press to queueing it, so that two requests at once make one job.
static SUBMIT: Mutex<()> = Mutex::const_new(());

/// One of each at a time: a library takes one ingest run, and a memory is quick to make.
pub fn register(jobs: &Jobs) {
    jobs.register(JobKind { name: MEMORY_KIND, concurrency: 1, timeout: Duration::from_secs(15 * 60) });
    jobs.register(JobKind { name: SEND_KIND, concurrency: 1, timeout: Duration::from_secs(4 * 60 * 60) });
}

#[derive(OpenApi)]
#[openapi(paths(draft, send))]
struct WriteApi;

/// The write routes, with their full `/api` paths.
pub fn router() -> OpenApiRouter<AppState> {
    OpenApiRouter::with_openapi(WriteApi::openapi())
        .route("/api/op/memories/from_prompt", post(draft))
        .route("/api/projects/{pid}/library/send", post(send))
}

/// The answer to a press.
#[derive(Debug, Serialize, ToSchema)]
pub struct WriteAccepted {
    /// The job, as `GET /api/jobs/{id}` shows it.
    pub job: Value,
}

fn accepted(job: cutroom_core::Result<Job>) -> Result<(StatusCode, Json<WriteAccepted>), SuiteError> {
    Ok((StatusCode::ACCEPTED, Json(WriteAccepted { job: queued(job)? })))
}

fn editor_only(state: &AppState, headers: &HeaderMap) -> Result<(), SuiteError> {
    if is_internal_caller(state, headers) { Err(SuiteError::EditorOnly) } else { Ok(()) }
}

/// The library for one write: read with the read key, written with the write key.
fn clients(settings: &Settings) -> Result<(OpClient, WriteClient), SuiteError> {
    let writer = WriteClient::new(settings.openprocessor_url.as_deref(), settings.openprocessor_write_key.as_ref())?;
    Ok((op_client(settings)?, writer))
}

async fn earlier(state: &AppState, kind: &'static str) -> Result<Vec<(Job, Value)>, SuiteError> {
    state.store.recent_jobs_with_input(kind, EARLIER).await.map_err(|e| SuiteError::Internal(e.to_string()))
}

/// Asks the library for a memory of the editor's sentence; starts a job that answers with the memory's id.
#[utoipa::path(post, path = "/api/op/memories/from_prompt", tag = "suite",
    request_body = MemoryRequest,
    responses((status = 202, body = WriteAccepted), (status = 400), (status = 403), (status = 409),
        (status = 429, description = "The job queue is full; see Retry-After")))]
async fn draft(
    State(state): State<AppState>,
    headers: HeaderMap,
    body: Result<Json<MemoryRequest>, JsonRejection>,
) -> Result<impl IntoResponse, SuiteError> {
    editor_only(&state, &headers)?;
    let Json(request) = body.map_err(|e| SuiteError::BadRequest(e.body_text()))?;
    let request = request.checked()?;
    // Fail now, not in the job, when writing is not set up.
    clients(&state.settings.get())?;
    let input = serde_json::to_value(&request).map_err(|e| SuiteError::Internal(e.to_string()))?;
    let _one = SUBMIT.lock().await;
    let mut same = earlier(&state, MEMORY_KIND).await?;
    same.retain(|(_, asked)| *asked == input);
    let standing = |job: &Job| !job.state.is_finished() || job.state == JobState::Succeeded;
    if let Some((job, _)) = same.iter().find(|(job, _)| standing(job)) {
        return accepted(Ok(job.clone()));
    }
    // A press whose job did not end may have reached the library already: that job is followed.
    let following = same.iter().find_map(|(job, _)| job.result.as_ref()?["op_job_id"].as_str().map(str::to_owned));
    let worker = state.clone();
    let body = move |ctx| make(worker, request, following, ctx);
    accepted(state.jobs.submit(MEMORY_KIND, None, input, body).await)
}

async fn make(
    state: AppState,
    request: MemoryRequest,
    following: Option<String>,
    ctx: JobContext,
) -> Result<Value, JobFailure> {
    let (reader, writer) = clients(&state.settings.get()).map_err(JobFailure::from)?;
    let report = |draft: &MemoryDraft| {
        keep(&ctx, draft);
        ctx.progress.set(0.5, "The library is making the memory".to_owned());
    };
    let memory =
        MemoryContext { reader: &reader, writer: &writer, poll: MEMORY_POLL, cancel: &ctx.cancel, report: &report };
    let draft = draft_memory(memory, &request, following.as_deref()).await.map_err(JobFailure::from)?;
    serde_json::to_value(draft).map_err(JobFailure::from)
}

/// Makes `report` what the job answers if it is stopped now.
fn keep<T: Serialize>(ctx: &JobContext, report: &T) {
    match serde_json::to_value(report) {
        Ok(value) => ctx.partial.set(value),
        Err(error) => tracing::warn!(%error, "could not keep what has been sent"),
    }
}

/// The folders a send of `project` works in.
async fn folders(state: &AppState, settings: &Settings) -> Result<Folders, SuiteError> {
    let films_in_library = settings.op_films_dir.clone().ok_or_else(|| {
        SuiteError::NoSharedFolder("Set the films folder as OpenProcessor sees it, so files can be handed over.".into())
    })?;
    let config = &state.config;
    let films = settings.films_dir(config);
    check_films_dir(&films, &config.media_roots, Some(&config.films_dir))
        .await
        .map_err(|e| SuiteError::NoSharedFolder(e.to_string()))?;
    let readable = import_roots(&config.media_roots, &config.data_dir);
    Ok(Folders { films, films_in_library, readable, engine_data: config.engine_data_dir() })
}

/// Sends footage of a project to the library; starts a job that says what is analysed and what is waiting.
#[utoipa::path(post, path = "/api/projects/{pid}/library/send", tag = "suite",
    params(("pid" = String, Path)),
    request_body = SendRequest,
    responses((status = 202, body = WriteAccepted), (status = 400), (status = 403), (status = 409),
        (status = 429, description = "The job queue is full; see Retry-After")))]
async fn send(
    State(state): State<AppState>,
    headers: HeaderMap,
    project: Result<Path<String>, PathRejection>,
    body: Result<Json<SendRequest>, JsonRejection>,
) -> Result<impl IntoResponse, SuiteError> {
    editor_only(&state, &headers)?;
    let Path(project) = project.map_err(|e| SuiteError::BadRequest(e.body_text()))?;
    if !safe_segment(&project) {
        return Err(SuiteError::BadRequest("That is not a project id.".into()));
    }
    let Json(request) = body.map_err(|e| SuiteError::BadRequest(e.body_text()))?;
    let request = request.checked()?;
    let settings = state.settings.get();
    clients(&settings)?;
    folders(&state, &settings).await?;
    let input = json!({ "project": project, "request": request });
    let _one = SUBMIT.lock().await;
    let going = earlier(&state, SEND_KIND).await?;
    if let Some((job, _)) = going.iter().find(|(job, asked)| !job.state.is_finished() && *asked == input) {
        return accepted(Ok(job.clone()));
    }
    let (worker, of) = (state.clone(), Some(project.clone()));
    let body = move |ctx| hand_over(worker, project, request, ctx);
    accepted(state.jobs.submit(SEND_KIND, of, input, body).await)
}

async fn hand_over(
    state: AppState,
    project: String,
    request: SendRequest,
    ctx: JobContext,
) -> Result<Value, JobFailure> {
    let settings = state.settings.get();
    let (reader, writer) = clients(&settings).map_err(JobFailure::from)?;
    let folders = folders(&state, &settings).await.map_err(JobFailure::from)?;
    let report = |fraction: f64, report: &SendReport| {
        keep(&ctx, report);
        ctx.progress.set(fraction, "Sending to the library".to_owned());
    };
    let job = ctx.id.to_string();
    let context = SendContext {
        reader: &reader,
        writer: &writer,
        engine: &state,
        store: &state.store,
        folders: &folders,
        project: &project,
        job: &job,
        waits: Waits::default(),
        cancel: &ctx.cancel,
        report: &report,
    };
    let sent = send_footage(context, &request).await;
    // What was linked has facts to read, however the send ended.
    if let Err(error) = state.start_facts(&project).await {
        tracing::warn!(%error, "could not start reading what the library knows of the sent files");
    }
    serde_json::to_value(sent.map_err(JobFailure::from)?).map_err(JobFailure::from)
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};
    use std::time::Duration;

    use axum::body::Body;
    use axum::http::{Request, StatusCode, header};
    use axum::routing::{get, post};
    use axum::{Json, Router};
    use cutroom_core::{Job, JobState, Secret, Settings};
    use cutroom_engine::{EngineClient, EngineHandle, EngineReady, EngineStatus};
    use serde_json::{Value, json};
    use tokio::sync::watch;
    use tower::ServiceExt;

    use crate::app_tests::{Harness, harness};
    use crate::state::{AppState, SettingsCache};

    const DRAFT: &str = "/api/op/memories/from_prompt";
    const SEND: &str = "/api/projects/p1/library/send";

    async fn serve(app: Router) -> u16 {
        let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
        let port = listener.local_addr().unwrap().port();
        tokio::spawn(async move { axum::serve(listener, app).await });
        port
    }

    /// Every request the library got: the method, the path and the key.
    type Seen = Arc<Mutex<Vec<String>>>;

    /// A library whose memory job answers `status`, and which knows every photo of a batch.
    async fn library(status: &'static str) -> (String, Seen) {
        let seen = Seen::default();
        let log = Arc::clone(&seen);
        let note = axum::middleware::from_fn(move |request: axum::extract::Request, next: axum::middleware::Next| {
            let key = request.headers().get(header::AUTHORIZATION).and_then(|v| v.to_str().ok()).unwrap_or_default();
            log.lock().unwrap().push(format!("{} {} {key}", request.method(), request.uri().path()));
            next.run(request)
        });
        let job =
            move || async move { Json(json!({ "status": status, "result": { "created": 1, "memory_id": "m7" } })) };
        let batch = |Json(body): Json<Value>| async move {
            let results: Vec<Value> = body["items"]
                .as_array()
                .unwrap()
                .iter()
                .map(|item| json!({ "status": "success", "image_path": item["path"], "image_id": "img-1" }))
                .collect();
            Json(json!({ "results": results }))
        };
        let project = "/curation/projects/family";
        let app = Router::new()
            .route(&format!("{project}/library/memories/from_prompt"), post(|| async { Json(json!({ "id": "j1" })) }))
            .route(&format!("{project}/jobs/j1"), get(job))
            .route(&format!("{project}/ingest/batch"), post(batch))
            .layer(note);
        (format!("http://127.0.0.1:{}", serve(app).await), seen)
    }

    /// The settings of a library reached with both keys, or with the read key only.
    fn connect(harness: &mut Harness, url: String, write_key: Option<&str>) {
        let settings = Settings {
            openprocessor_url: Some(url),
            openprocessor_key: Some(Secret::new("op_read")),
            openprocessor_write_key: write_key.map(Secret::new),
            ..Settings::default()
        };
        harness.state.settings = SettingsCache::new(settings);
    }

    async fn call(
        state: &AppState,
        path: &str,
        body: &Value,
        proof: (header::HeaderName, &str),
    ) -> (StatusCode, Value) {
        let request = Request::post(path)
            .header(proof.0, proof.1)
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(body.to_string()))
            .unwrap();
        let response = crate::app::build(state.clone()).oneshot(request).await.unwrap();
        let status = response.status();
        let bytes = axum::body::to_bytes(response.into_body(), 1 << 20).await.unwrap();
        (status, serde_json::from_slice(&bytes).unwrap_or(Value::Null))
    }

    async fn press(harness: &Harness, path: &str, body: &Value) -> (StatusCode, Value) {
        let cookie = harness.login().await;
        call(&harness.state, path, body, (header::COOKIE, &cookie)).await
    }

    fn words() -> Value {
        json!({ "op_project": "family", "prompt": "the beach", "length": "short", "request_id": "press-0001" })
    }

    async fn ended(state: &AppState, accepted: &Value) -> Job {
        let id = accepted["job"]["id"].as_str().unwrap().parse().unwrap();
        let poll = async {
            loop {
                let job = state.jobs.get(id).await.unwrap();
                if job.state.is_finished() {
                    return job;
                }
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
        };
        tokio::time::timeout(Duration::from_secs(30), poll).await.expect("the job did not end")
    }

    fn posts(seen: &Seen) -> usize {
        seen.lock().unwrap().iter().filter(|line| line.starts_with("POST")).count()
    }

    #[tokio::test]
    async fn without_the_write_key_nothing_is_sent_and_the_read_key_does_not_stand_in() {
        let mut harness = harness(false).await;
        let (url, seen) = library("completed").await;
        connect(&mut harness, url, None);
        for (path, body) in [(DRAFT, words()), (SEND, json!({ "op_project": "family", "media_ids": ["a"] }))] {
            let (status, answer) = press(&harness, path, &body).await;
            assert_eq!((status, &answer["error"]["code"]), (StatusCode::CONFLICT, &json!("op_write_not_configured")));
        }
        assert_eq!(seen.lock().unwrap().as_slice(), Vec::<String>::new());
    }

    #[tokio::test]
    async fn the_assistants_token_cannot_write() {
        let mut harness = harness(false).await;
        let (url, seen) = library("completed").await;
        connect(&mut harness, url, Some("op_write"));
        let bearer = format!("Bearer {}", harness.state.api_token.expose());
        for (path, body) in [(DRAFT, words()), (SEND, json!({ "op_project": "family", "media_ids": ["a"] }))] {
            let (status, answer) = call(&harness.state, path, &body, (header::AUTHORIZATION, &bearer)).await;
            assert_eq!((status, &answer["error"]["code"]), (StatusCode::FORBIDDEN, &json!("editor_only")));
        }
        assert_eq!(seen.lock().unwrap().as_slice(), Vec::<String>::new());
    }

    #[tokio::test]
    async fn one_press_makes_one_memory() {
        let mut harness = harness(false).await;
        let (url, seen) = library("completed").await;
        connect(&mut harness, url, Some("op_write"));
        assert_eq!(posts(&seen), 0, "nothing leaves before the press");
        let (status, first) = press(&harness, DRAFT, &words()).await;
        assert_eq!(status, StatusCode::ACCEPTED, "{first}");
        let (_, again) = press(&harness, DRAFT, &words()).await;
        assert_eq!(again["job"]["id"], first["job"]["id"]);

        let job = ended(&harness.state, &first).await;
        assert_eq!(job.state, JobState::Succeeded, "{:?}", job.error);
        assert_eq!(job.result.unwrap()["memory_id"], "m7");
        let (_, later) = press(&harness, DRAFT, &words()).await;
        assert_eq!(later["job"]["id"], first["job"]["id"]);
        assert_eq!(posts(&seen), 1);
        let lines = seen.lock().unwrap().clone();
        assert!(lines[0].ends_with("Bearer op_write"), "{lines:?}");
        assert!(lines[1..].iter().all(|line| line.ends_with("Bearer op_read")), "{lines:?}");
    }

    #[tokio::test]
    async fn a_retry_after_a_cancel_follows_the_memory_already_asked_for() {
        let mut harness = harness(false).await;
        let (url, seen) = library("running").await;
        connect(&mut harness, url, Some("op_write"));
        let (_, first) = press(&harness, DRAFT, &words()).await;
        let id = first["job"]["id"].as_str().unwrap().parse().unwrap();
        let waiting = async {
            while posts(&seen) == 0 {
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
        };
        tokio::time::timeout(Duration::from_secs(10), waiting).await.expect("nothing was sent");
        harness.state.jobs.cancel(id).await.unwrap();
        let job = ended(&harness.state, &first).await;
        assert_eq!(job.state, JobState::Cancelled);
        assert_eq!(job.result.unwrap()["op_job_id"], "j1", "says what was sent");

        let (_, again) = press(&harness, DRAFT, &words()).await;
        assert_ne!(again["job"]["id"], first["job"]["id"]);
        let looks = || seen.lock().unwrap().iter().filter(|line| line.contains("/jobs/j1")).count();
        let before = looks();
        let following = async {
            while looks() == before {
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
        };
        tokio::time::timeout(Duration::from_secs(10), following).await.expect("the job was not followed");
        assert_eq!(posts(&seen), 1);
    }

    /// An engine whose project `p1` holds `media`.
    async fn engine(media: Value) -> (EngineClient, watch::Sender<EngineStatus>) {
        let list = move || {
            let media = media.clone();
            async move { Json(json!({ "media": media })) }
        };
        let port = serve(Router::new().route("/api/projects/p1/media", get(list))).await;
        let ready = EngineReady { port, editor_token: Secret::new("editor"), version: None };
        let (status, handle) = watch::channel(EngineStatus::Ready(ready));
        (EngineClient::new(EngineHandle::from_receiver(handle), reqwest::Client::new()), status)
    }

    #[tokio::test]
    async fn footage_needs_the_shared_folder_and_is_then_sent_by_a_job() {
        let mut harness = harness(false).await;
        let (url, seen) = library("completed").await;
        connect(&mut harness, url.clone(), Some("op_write"));
        let body = json!({ "op_project": "family", "media_ids": ["a"] });
        let (status, answer) = press(&harness, SEND, &body).await;
        assert_eq!((status, &answer["error"]["code"]), (StatusCode::CONFLICT, &json!("op_films_not_shared")));

        let mut settings = harness.state.settings.get();
        settings.op_films_dir = Some("/library/films".into());
        // Films are never written among the originals.
        settings.films_dir = Some(harness.state.config.media_roots[0].join("films").display().to_string());
        harness.state.settings.set(settings.clone());
        let (status, answer) = press(&harness, SEND, &body).await;
        assert_eq!((status, &answer["error"]["code"]), (StatusCode::CONFLICT, &json!("op_films_not_shared")));
        assert_eq!(posts(&seen), 0);

        settings.films_dir = None;
        harness.state.settings.set(settings);
        let photo = harness.state.config.media_roots[0].join("a.jpg");
        std::fs::write(&photo, "picture").unwrap();
        let (client, _status) =
            engine(json!([{ "id": "a", "kind": "image", "path": photo, "storage": "linked" }])).await;
        harness.state.engine_client = client;

        let (status, accepted) = press(&harness, SEND, &body).await;
        assert_eq!(status, StatusCode::ACCEPTED, "{accepted}");
        let job = ended(&harness.state, &accepted).await;
        assert_eq!(job.state, JobState::Succeeded, "{:?}", job.error);
        assert_eq!(job.result.unwrap()["items"][0]["image_id"], "img-1");
        assert_eq!(job.project.as_deref(), Some("p1"));
        let links = harness.state.store.suite_links_of("openprocessor".into(), "img-1".into(), 5).await.unwrap();
        assert_eq!(links[0].media_id, "a");
        assert!(harness.state.config.films_dir.join("sent").is_dir());
        // The facts of what was sent are read from the library right after.
        let reading = harness.state.store.recent_jobs_of_kinds(&["media_facts"], Some("p1".into()), 1).await.unwrap();
        assert_eq!(reading.len(), 1);
    }
}
