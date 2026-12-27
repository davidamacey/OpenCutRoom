//! `POST /api/projects/{pid}/exports/film` and `.../handoff`: validate, queue, answer
//! `202 {"jobs": [...], "not_queued": [...]}` (a film per mix) or `202 {"job": ...}`. The server implements
//! [`ExportsState`] and merges [`router`].
//!
//! Each mix is a job of its own, queued here, rather than one call to the engine's `headless-export` route: that one
//! holds a single request open for all of them, where a job gives progress and its own cancel, and it is only there
//! on a headless engine.

use std::collections::HashSet;

use axum::Json;
use axum::extract::rejection::JsonRejection;
use axum::extract::{Path, State};
use axum::http::{HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::post;
use cutroom_core::id::safe_segment;
use serde::{Deserialize, Serialize};
use utoipa::{OpenApi, ToSchema};
use utoipa_axum::router::OpenApiRouter;

use super::{ExportError, Quality};

/// A validated export to queue.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ExportRequest {
    /// Run [`run_film`](super::run_film).
    Film {
        /// The engine project.
        project_id: String,
        /// The timeline version.
        version: String,
        /// The mix the version is of; without one the engine draws with the open mix's settings.
        mix: Option<String>,
        /// The MP4 level.
        quality: Quality,
        /// Send it to `OpenProcessor`.
        ingest: bool,
    },
    /// Run [`run_handoff`](super::run_handoff).
    Handoff {
        /// The engine project.
        project_id: String,
        /// The timeline version.
        version: String,
        /// The mix the timeline files are titled after.
        branch: Option<String>,
        /// Also write the processed audio stems.
        processed_audio: bool,
    },
}

/// What the export routes need of the server.
pub trait ExportsState: Clone + Send + Sync + 'static {
    /// The server's job as it goes on the wire.
    type Job: Serialize + Send;

    /// Reads the settings, queues the matching job and returns it.
    fn start_export(&self, request: ExportRequest) -> impl Future<Output = Result<Self::Job, ExportError>> + Send;
}

#[derive(OpenApi)]
#[openapi(paths(film, handoff))]
struct ExportsApi;

/// The export routes and their contract, to merge into the server's router.
pub fn router<S: ExportsState>() -> OpenApiRouter<S> {
    OpenApiRouter::with_openapi(ExportsApi::openapi())
        .route("/api/projects/{pid}/exports/film", post(film::<S>))
        .route("/api/projects/{pid}/exports/handoff", post(handoff::<S>))
}

/// Most films one request queues.
const MAX_FILMS: usize = 20;

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
struct FilmBody {
    quality: Quality,
    #[serde(default)]
    ingest: bool,
    /// The mixes to make a film of, each once.
    #[schema(min_items = 1, max_items = 20)]
    mixes: Vec<FilmMix>,
}

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
struct FilmMix {
    /// The mix's name, `main` for the project's first.
    #[schema(min_length = 1, max_length = 80)]
    mix: String,
    /// Its timeline version to export.
    version: String,
}

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
struct HandoffBody {
    version: String,
    /// The mix being exported. The timeline files are titled after it; without one they read "Main".
    #[serde(default)]
    #[schema(min_length = 1, max_length = 80)]
    branch: Option<String>,
    #[serde(default)]
    processed_audio: bool,
}

#[derive(Serialize)]
struct Accepted<J> {
    job: J,
}

#[derive(Serialize)]
struct AcceptedFilms<J> {
    jobs: Vec<J>,
    /// The mixes no job was queued for, because the queue filled up.
    not_queued: Vec<String>,
}

type Answer<J> = Result<(StatusCode, Json<Accepted<J>>), ApiError>;

/// An [`ExportError`] as `{"error":{"code","message"}}`.
struct ApiError(ExportError);

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let (status, code) = match self.0 {
            ExportError::Invalid(_) => (StatusCode::BAD_REQUEST, "invalid_export"),
            ExportError::NotConfigured(_) => (StatusCode::CONFLICT, "export_not_configured"),
            ExportError::Engine(_) => (StatusCode::BAD_GATEWAY, "engine_failed"),
            ExportError::Busy => (StatusCode::SERVICE_UNAVAILABLE, "busy"),
            ExportError::Render(_)
            | ExportError::Stalled(_)
            | ExportError::Timeout
            | ExportError::Cancelled
            | ExportError::Io { .. } => (StatusCode::INTERNAL_SERVER_ERROR, "export_failed"),
        };
        let body = serde_json::json!({"error": {"code": code, "message": self.0.to_string()}});
        let mut response = (status, Json(body)).into_response();
        if matches!(self.0, ExportError::Busy) {
            let seconds = HeaderValue::from_static("30");
            response.headers_mut().insert(header::RETRY_AFTER, seconds);
        }
        response
    }
}

/// Engine ids go into engine URLs, so only plain id characters are let through.
fn id(value: String, what: &str) -> Result<String, ApiError> {
    if !safe_segment(&value) || value.len() > 64 {
        return Err(ApiError(ExportError::Invalid(format!("{what} is not an id"))));
    }
    Ok(value)
}

/// Longest mix name the engine takes (its `POST /projects/:id/branches` caps it here).
const MAX_MIX_NAME: usize = 80;

/// A mix name goes into the engine's query, percent-encoded; whether the project has it is the engine's answer.
fn mix(name: Option<String>) -> Result<Option<String>, ApiError> {
    if let Some(name) = &name
        && (name.trim().is_empty() || name.chars().count() > MAX_MIX_NAME)
    {
        let why = format!("the mix name must have 1 to {MAX_MIX_NAME} characters");
        return Err(ApiError(ExportError::Invalid(why)));
    }
    Ok(name)
}

fn body<T>(body: Result<Json<T>, JsonRejection>) -> Result<T, ApiError> {
    body.map(|Json(body)| body).map_err(|e| ApiError(ExportError::Invalid(e.body_text())))
}

async fn start<S: ExportsState>(state: &S, request: ExportRequest) -> Answer<S::Job> {
    let job = state.start_export(request).await.map_err(ApiError)?;
    Ok((StatusCode::ACCEPTED, Json(Accepted { job })))
}

/// Every film of the request, or why the request is wrong: nothing is queued for a request with one bad mix.
fn films(project_id: String, request: FilmBody) -> Result<Vec<(String, ExportRequest)>, ApiError> {
    let invalid = |why: String| ApiError(ExportError::Invalid(why));
    if !(1..=MAX_FILMS).contains(&request.mixes.len()) {
        return Err(invalid(format!("name 1 to {MAX_FILMS} mixes")));
    }
    let project_id = id(project_id, "the project")?;
    let mut named = HashSet::new();
    request
        .mixes
        .into_iter()
        .map(|film| {
            let name = mix(Some(film.mix))?.unwrap_or_default();
            // The engine holds mix names unique whatever their case.
            if !named.insert(name.to_lowercase()) {
                return Err(invalid(format!("{name} is named twice")));
            }
            let export = ExportRequest::Film {
                project_id: project_id.clone(),
                version: id(film.version, "the version")?,
                mix: Some(name.clone()),
                quality: request.quality,
                ingest: request.ingest,
            };
            Ok((name, export))
        })
        .collect()
}

#[utoipa::path(
    post,
    path = "/api/projects/{pid}/exports/film",
    operation_id = "export_film",
    tag = "exports",
    params(("pid" = String, Path, description = "Engine project id")),
    request_body = FilmBody,
    responses(
        (status = 202, description = "One job a mix: {\"jobs\": [Job], \"not_queued\": [mix]}", body = Object),
        (status = 400, description = "The request is wrong"),
        (status = 409, description = "A setting the export needs is missing"),
        (status = 503, description = "The job queue is full; see Retry-After"),
    )
)]
async fn film<S: ExportsState>(
    State(state): State<S>,
    Path(project_id): Path<String>,
    request: Result<Json<FilmBody>, JsonRejection>,
) -> Result<(StatusCode, Json<AcceptedFilms<S::Job>>), ApiError> {
    let mut wanted = films(project_id, body(request)?)?.into_iter();
    let mut jobs = Vec::new();
    let mut not_queued = Vec::new();
    for (name, export) in wanted.by_ref() {
        match state.start_export(export).await {
            Ok(job) => jobs.push(job),
            // With jobs already queued, the answer names them: an error would hide them from the editor.
            Err(error) if jobs.is_empty() => return Err(ApiError(error)),
            Err(error) => {
                tracing::warn!(%error, "could not queue every film of a request");
                not_queued.push(name);
                break;
            }
        }
    }
    not_queued.extend(wanted.map(|(name, _)| name));
    Ok((StatusCode::ACCEPTED, Json(AcceptedFilms { jobs, not_queued })))
}

#[utoipa::path(
    post,
    path = "/api/projects/{pid}/exports/handoff",
    operation_id = "export_handoff",
    tag = "exports",
    params(("pid" = String, Path, description = "Engine project id")),
    request_body = HandoffBody,
    responses(
        (status = 202, description = "Queued: {\"job\": Job}", body = Object),
        (status = 400, description = "The request is wrong"),
        (status = 409, description = "A setting the export needs is missing"),
        (status = 503, description = "The job queue is full; see Retry-After"),
    )
)]
async fn handoff<S: ExportsState>(
    State(state): State<S>,
    Path(project_id): Path<String>,
    request: Result<Json<HandoffBody>, JsonRejection>,
) -> Answer<S::Job> {
    let request = body(request)?;
    let request = ExportRequest::Handoff {
        project_id: id(project_id, "the project")?,
        version: id(request.version, "the version")?,
        branch: mix(request.branch)?,
        processed_audio: request.processed_audio,
    };
    start(&state, request).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Clone)]
    struct Echo;

    #[expect(clippy::unused_async_trait_impl, reason = "a test double keeps the trait's async form")]
    impl ExportsState for Echo {
        type Job = String;

        async fn start_export(&self, request: ExportRequest) -> Result<String, ExportError> {
            Ok(format!("{request:?}"))
        }
    }

    fn json<T: for<'de> Deserialize<'de>>(text: &str) -> Json<T> {
        Json(serde_json::from_str(text).expect("body"))
    }

    async fn error_of(response: Response) -> (StatusCode, serde_json::Value) {
        let status = response.status();
        let bytes = axum::body::to_bytes(response.into_body(), 4096).await.expect("body");
        (status, serde_json::from_slice(&bytes).expect("json"))
    }

    fn expected(mix: &str, version: &str, ingest: bool) -> String {
        let film = ExportRequest::Film {
            project_id: "p1".into(),
            version: version.into(),
            mix: Some(mix.into()),
            quality: Quality::High,
            ingest,
        };
        format!("{film:?}")
    }

    fn body_of(mixes: &[(&str, &str)]) -> serde_json::Value {
        let mixes: Vec<_> =
            mixes.iter().map(|(mix, version)| serde_json::json!({"mix": mix, "version": version})).collect();
        serde_json::json!({"quality": "high", "ingest": true, "mixes": mixes})
    }

    async fn post<S: ExportsState<Job = String>>(state: S, body: &serde_json::Value) -> Response {
        match film(State(state), Path("p1".into()), Ok(json(&body.to_string()))).await {
            Ok(answer) => answer.into_response(),
            Err(error) => error.into_response(),
        }
    }

    #[tokio::test]
    async fn three_mixes_are_three_jobs() {
        let body = body_of(&[("main", "a1"), ("9:16", "b2"), ("Teaser", "c3")]);
        let (status, answer) = error_of(post(Echo, &body).await).await;
        assert_eq!(status, StatusCode::ACCEPTED);
        let jobs = [expected("main", "a1", true), expected("9:16", "b2", true), expected("Teaser", "c3", true)];
        assert_eq!(answer, serde_json::json!({"jobs": jobs, "not_queued": []}));
    }

    /// A queue with room for `room` jobs.
    #[derive(Clone)]
    struct Full(std::sync::Arc<std::sync::atomic::AtomicUsize>);

    fn room(room: usize) -> Full {
        Full(std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(room)))
    }

    #[expect(clippy::unused_async_trait_impl, reason = "a test double keeps the trait's async form")]
    impl ExportsState for Full {
        type Job = String;

        async fn start_export(&self, request: ExportRequest) -> Result<String, ExportError> {
            use std::sync::atomic::Ordering::SeqCst;
            match self.0.try_update(SeqCst, SeqCst, |left| left.checked_sub(1)) {
                Ok(_) => Ok(format!("{request:?}")),
                Err(_) => Err(ExportError::Busy),
            }
        }
    }

    #[tokio::test]
    async fn the_mixes_a_full_queue_could_not_take_are_named() {
        let body = body_of(&[("main", "a1"), ("9:16", "b2"), ("Teaser", "c3")]);
        let (status, answer) = error_of(post(room(1), &body).await).await;
        assert_eq!(status, StatusCode::ACCEPTED);
        assert_eq!(answer["jobs"], serde_json::json!([expected("main", "a1", true)]));
        assert_eq!(answer["not_queued"], serde_json::json!(["9:16", "Teaser"]));

        let (status, answer) = error_of(post(room(0), &body).await).await;
        assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
        assert_eq!(answer["error"]["code"], "busy");
    }

    #[tokio::test]
    async fn a_film_takes_1_to_20_mixes_each_once() {
        let names: Vec<String> = (1..=21).map(|n| format!("Clip {n}")).collect();
        let mixes: Vec<(&str, &str)> = names.iter().map(|name| (name.as_str(), "a1")).collect();
        let (status, answer) = error_of(post(Echo, &body_of(&mixes[..20])).await).await;
        assert_eq!(status, StatusCode::ACCEPTED, "{answer}");
        for bad in [
            body_of(&[]),
            body_of(&mixes),
            body_of(&[("Teaser", "a1"), ("teaser", "b2")]),
            body_of(&[("", "a1")]),
            body_of(&[("main", "../x")]),
        ] {
            let (status, answer) = error_of(post(Echo, &bad).await).await;
            assert_eq!(status, StatusCode::BAD_REQUEST, "{bad}");
            assert_eq!(answer["error"]["code"], "invalid_export");
        }
    }

    #[tokio::test]
    async fn an_id_that_would_change_the_engine_url_is_refused() {
        let request = json(r#"{"version":"../../settings"}"#);
        let error = handoff(State(Echo), Path("p1".into()), Ok(request)).await.map(|_| ()).expect_err("accepted");
        let (status, body) = error_of(error.into_response()).await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert_eq!(body["error"]["code"], "invalid_export");
    }

    #[test]
    fn engine_ids_are_plain_and_at_most_64_long() {
        assert!(id("a-B_9".into(), "project").is_ok());
        assert!(id("a".repeat(64), "project").is_ok());
        for bad in [String::new(), "a".repeat(65), "a.b".into(), "a/b".into(), "é".into()] {
            assert!(id(bad.clone(), "project").is_err(), "{bad}");
        }
    }

    #[tokio::test]
    async fn a_handoff_carries_the_mix_it_is_for() {
        let request = json(r#"{"version":"v7","branch":"Teaser – 9:16"}"#);
        let (_, Json(answer)) =
            handoff(State(Echo), Path("p1".into()), Ok(request)).await.map_err(|error| error.0).expect("queued");
        let expected = ExportRequest::Handoff {
            project_id: "p1".into(),
            version: "v7".into(),
            branch: Some("Teaser – 9:16".into()),
            processed_audio: false,
        };
        assert_eq!(answer.job, format!("{expected:?}"));
    }

    #[tokio::test]
    async fn a_mix_name_no_project_could_have_is_refused() {
        for bad in [String::new(), "   ".into(), "x".repeat(81)] {
            let request = json(&serde_json::json!({"version": "v7", "branch": bad}).to_string());
            let error = handoff(State(Echo), Path("p1".into()), Ok(request)).await.map(|_| ()).expect_err("accepted");
            let (status, body) = error_of(error.into_response()).await;
            assert_eq!(status, StatusCode::BAD_REQUEST, "{bad:?}");
            assert_eq!(body["error"]["code"], "invalid_export");
        }
        let longest = json(&serde_json::json!({"version": "v7", "branch": "é".repeat(80)}).to_string());
        assert!(handoff(State(Echo), Path("p1".into()), Ok(longest)).await.is_ok());
    }

    #[tokio::test]
    async fn a_full_queue_says_when_to_come_back() {
        let response = ApiError(ExportError::Busy).into_response();
        assert_eq!(response.headers()["retry-after"], "30");
        let (status, body) = error_of(response).await;
        assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
        assert_eq!(body["error"]["code"], "busy");
    }

    #[test]
    fn the_contract_names_both_routes_the_router_serves() {
        let (router, api) = router::<Echo>().split_for_parts();
        let _: axum::Router = router.with_state(Echo);
        let paths: Vec<String> = api.paths.paths.keys().cloned().collect();
        assert_eq!(paths, ["/api/projects/{pid}/exports/film", "/api/projects/{pid}/exports/handoff"]);
    }
}
