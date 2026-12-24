//! `POST /api/projects/{pid}/exports/film` and `.../handoff`: validate, queue, answer
//! `202 {"job": ...}`. The server implements [`ExportsState`] and merges [`router`].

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

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
struct FilmBody {
    version: String,
    quality: Quality,
    #[serde(default)]
    ingest: bool,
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
            | ExportError::Stalled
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

#[utoipa::path(
    post,
    path = "/api/projects/{pid}/exports/film",
    operation_id = "export_film",
    tag = "exports",
    params(("pid" = String, Path, description = "Engine project id")),
    request_body = FilmBody,
    responses(
        (status = 202, description = "Queued: {\"job\": Job}", body = Object),
        (status = 400, description = "The request is wrong"),
        (status = 409, description = "A setting the export needs is missing"),
        (status = 503, description = "The job queue is full; see Retry-After"),
    )
)]
async fn film<S: ExportsState>(
    State(state): State<S>,
    Path(project_id): Path<String>,
    request: Result<Json<FilmBody>, JsonRejection>,
) -> Answer<S::Job> {
    let request = body(request)?;
    let request = ExportRequest::Film {
        project_id: id(project_id, "the project")?,
        version: id(request.version, "the version")?,
        quality: request.quality,
        ingest: request.ingest,
    };
    start(&state, request).await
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

    #[tokio::test]
    async fn queues_a_film_and_answers_202() {
        let request = json(r#"{"version":"v7","quality":"high","ingest":true}"#);
        let (status, Json(answer)) =
            film(State(Echo), Path("p1".into()), Ok(request)).await.map_err(|error| error.0).expect("queued");
        assert_eq!(status, StatusCode::ACCEPTED);
        let expected =
            ExportRequest::Film { project_id: "p1".into(), version: "v7".into(), quality: Quality::High, ingest: true };
        assert_eq!(answer.job, format!("{expected:?}"));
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
