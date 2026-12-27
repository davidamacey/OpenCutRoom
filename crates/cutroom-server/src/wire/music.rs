//! The library's music (`cutroom_suite::music`): the list, and the job that copies one track into a project.

use std::time::Duration;

use axum::Json;
use axum::extract::rejection::{JsonRejection, PathRejection, QueryRejection};
use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::response::IntoResponse;
use axum::routing::{get, post};
use cutroom_core::id::safe_segment;
use cutroom_core::{JobContext, JobFailure, JobKind, Jobs, PageRequest};
use cutroom_suite::music::{AddRequest, MusicContext, MusicList, add_track, list_tracks};
use cutroom_suite::{SuiteError, SuiteState};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use utoipa::{OpenApi, ToSchema};
use utoipa_axum::router::OpenApiRouter;

use crate::state::AppState;
use crate::wire::suite::{PullClient, op_client, queued};

/// The job kind that copies a track.
const MUSIC_KIND: &str = "op_music";

/// One track at a time, at most ten minutes for its 64 MiB.
pub fn register(jobs: &Jobs) {
    jobs.register(JobKind { name: MUSIC_KIND, concurrency: 1, timeout: Duration::from_secs(10 * 60) });
}

#[derive(OpenApi)]
#[openapi(paths(list, add))]
struct MusicApi;

/// The music routes, with their full `/api` paths.
pub fn router() -> OpenApiRouter<AppState> {
    OpenApiRouter::with_openapi(MusicApi::openapi())
        .route("/api/op/music", get(list))
        .route("/api/projects/{pid}/music", post(add))
}

#[derive(Debug, Deserialize)]
struct ListQuery {
    op_project: Option<String>,
    memory_id: Option<String>,
    cursor: Option<String>,
    limit: Option<u32>,
}

/// The library's music; with `memory_id`, the track the library suggests for that memory comes first.
#[utoipa::path(get, path = "/api/op/music", tag = "suite",
    params(("op_project" = Option<String>, Query), ("memory_id" = Option<String>, Query),
        ("cursor" = Option<String>, Query), ("limit" = Option<u32>, Query)),
    responses((status = 200, body = MusicList), (status = 400), (status = 409), (status = 502)))]
async fn list(
    State(state): State<AppState>,
    query: Result<Query<ListQuery>, QueryRejection>,
) -> Result<Json<MusicList>, SuiteError> {
    let Query(query) = query.map_err(|e| SuiteError::BadRequest(e.body_text()))?;
    let page = PageRequest::new(query.cursor, query.limit).map_err(|e| SuiteError::BadRequest(e.to_string()))?;
    let client = state.op_client().await?;
    let library = match query.op_project {
        Some(slug) => slug,
        None => client.default_library().await?,
    };
    Ok(Json(list_tracks(&client, &library, query.memory_id.as_deref(), &page).await?))
}

/// The answer to adding a track.
#[derive(Debug, Serialize, ToSchema)]
pub struct MusicAccepted {
    /// The queued job, as `GET /api/jobs/{id}` shows it.
    pub job: Value,
}

/// Copies one track of the library into the project, with its licence; starts a job.
#[utoipa::path(post, path = "/api/projects/{pid}/music", tag = "suite",
    params(("pid" = String, Path)),
    request_body = AddRequest,
    responses((status = 202, body = MusicAccepted), (status = 400), (status = 409),
        (status = 429, description = "The job queue is full; see Retry-After")))]
async fn add(
    State(state): State<AppState>,
    project: Result<Path<String>, PathRejection>,
    body: Result<Json<AddRequest>, JsonRejection>,
) -> Result<impl IntoResponse, SuiteError> {
    let Path(project) = project.map_err(|e| SuiteError::BadRequest(e.body_text()))?;
    if !safe_segment(&project) {
        return Err(SuiteError::BadRequest("That is not a project id.".into()));
    }
    let Json(request) = body.map_err(|e| SuiteError::BadRequest(e.body_text()))?;
    request.validate()?;
    // Fail now, not in the job, when OpenProcessor is not set up.
    state.op_client().await?;
    let input = serde_json::to_value(&request).map_err(|e| SuiteError::Internal(e.to_string()))?;
    let (worker, of) = (state.clone(), Some(project.clone()));
    let job = state.jobs.submit(MUSIC_KIND, of, input, move |ctx| copy(worker, project, request, ctx)).await;
    Ok((StatusCode::ACCEPTED, Json(MusicAccepted { job: queued(job)? })))
}

async fn copy(state: AppState, project: String, request: AddRequest, ctx: JobContext) -> Result<Value, JobFailure> {
    let client = op_client(&state.settings.get()).map_err(JobFailure::from)?;
    let imports = state.config.data_dir.join("imports");
    let engine = PullClient { engine: &state.engine_client, store: &state.store, partial: &ctx.partial };
    let music = MusicContext { client: &client, engine: &engine, imports: &imports, project: &project };
    let added = tokio::select! {
        () = ctx.cancel.cancelled() => Err(SuiteError::Cancelled),
        added = add_track(music, &request) => added,
    };
    serde_json::to_value(added.map_err(JobFailure::from)?).map_err(JobFailure::from)
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};
    use std::time::Duration;

    use axum::body::Body;
    use axum::http::{Request, StatusCode, header};
    use axum::routing::{get, post, put};
    use axum::{Json, Router};
    use cutroom_core::{JobState, Secret};
    use cutroom_engine::{EngineClient, EngineHandle, EngineReady, EngineStatus};
    use serde_json::{Value, json};
    use tokio::sync::watch;
    use tower::ServiceExt;

    use crate::app_tests::{Harness, harness};
    use crate::state::{AppState, SettingsCache};

    async fn serve(app: Router) -> u16 {
        let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
        let port = listener.local_addr().unwrap().port();
        tokio::spawn(async move { axum::serve(listener, app).await });
        port
    }

    async fn library_url() -> String {
        let track = json!({"track_id": "t1", "title": "Dawn", "artist": "A", "licence": "cc0", "duration_s": 9.0});
        let tracks = json!({ "tracks": [track] });
        let library = "/curation/projects/family/library";
        let app = Router::new().route(&format!("{library}/music"), get(move || async move { Json(tracks) })).route(
            &format!("{library}/music/t1/audio"),
            get(|| async { ([(header::CONTENT_TYPE, "audio/mpeg")], "sound") }),
        );
        format!("http://127.0.0.1:{}", serve(app).await)
    }

    /// An engine that imports anything as `med_1` and records the lines kept with media.
    async fn engine(lines: Arc<Mutex<Vec<Value>>>) -> (EngineClient, watch::Sender<EngineStatus>) {
        let app = Router::new()
            .route("/api/projects/p1/media/import", post(|| async { Json(json!({ "media": { "id": "med_1" } })) }))
            .route(
                "/api/projects/p1/media/med_1/facts",
                put(move |Json(body): Json<Value>| {
                    lines.lock().unwrap().push(body);
                    async { Json(json!({})) }
                }),
            );
        let port = serve(app).await;
        let ready = EngineReady { port, editor_token: Secret::new("editor"), version: None };
        let (status, handle) = watch::channel(EngineStatus::Ready(ready));
        (EngineClient::new(EngineHandle::from_receiver(handle), reqwest::Client::new()), status)
    }

    async fn call(state: &AppState, method: &str, path: &str, body: Option<Value>) -> (StatusCode, Value) {
        let request = Request::builder()
            .method(method)
            .uri(path)
            .header(header::AUTHORIZATION, format!("Bearer {}", state.api_token.expose()))
            .header(header::CONTENT_TYPE, "application/json")
            .body(body.map_or_else(Body::empty, |body| Body::from(body.to_string())))
            .unwrap();
        let response = crate::app::build(state.clone()).oneshot(request).await.unwrap();
        let status = response.status();
        let bytes = axum::body::to_bytes(response.into_body(), 1 << 20).await.unwrap();
        (status, serde_json::from_slice(&bytes).unwrap_or(Value::Null))
    }

    async fn with_library(harness: &mut Harness) {
        let openprocessor_url = Some(library_url().await);
        let settings = cutroom_core::Settings { openprocessor_url, ..cutroom_core::Settings::default() };
        harness.state.settings = SettingsCache::new(settings);
    }

    #[tokio::test]
    async fn music_is_off_without_a_library_and_refuses_ids_that_are_none() {
        let mut harness = harness(false).await;
        let (status, body) = call(&harness.state, "GET", "/api/op/music?op_project=family", None).await;
        assert_eq!((status, &body["error"]["code"]), (StatusCode::CONFLICT, &json!("op_not_configured")));
        let add = |track: &str| Some(json!({ "track_id": track, "op_project": "family" }));
        let (status, _) = call(&harness.state, "POST", "/api/projects/p1/music", add("t1")).await;
        assert_eq!(status, StatusCode::CONFLICT);

        with_library(&mut harness).await;
        let (status, _) = call(&harness.state, "POST", "/api/projects/p1/music", add("../x")).await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        let (status, _) = call(&harness.state, "GET", "/api/op/music?op_project=family&limit=0", None).await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
    }

    #[tokio::test]
    async fn a_listed_track_is_copied_by_a_job() {
        let mut harness = harness(false).await;
        with_library(&mut harness).await;
        let lines = Arc::new(Mutex::new(Vec::new()));
        let (client, _status) = engine(Arc::clone(&lines)).await;
        harness.state.engine_client = client;

        let (status, list) = call(&harness.state, "GET", "/api/op/music?op_project=family", None).await;
        assert_eq!((status, &list["items"][0]["track_id"]), (StatusCode::OK, &json!("t1")));

        let body = Some(json!({ "track_id": "t1", "op_project": "family" }));
        let (status, accepted) = call(&harness.state, "POST", "/api/projects/p1/music", body).await;
        assert_eq!(status, StatusCode::ACCEPTED, "{accepted}");
        let id = accepted["job"]["id"].as_str().unwrap().parse().unwrap();
        let ended = async {
            loop {
                let job = harness.state.jobs.get(id).await.unwrap();
                if job.state.is_finished() {
                    return job;
                }
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
        };
        let job = tokio::time::timeout(Duration::from_secs(10), ended).await.expect("the job did not end");
        assert_eq!(job.state, JobState::Succeeded, "{:?}", job.error);
        assert_eq!(job.result.unwrap()["media_id"], "med_1");
        assert!(lines.lock().unwrap()[0]["facts"].as_str().unwrap().contains("cc0"));
    }
}
