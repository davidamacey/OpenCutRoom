//! The routes of the free sound libraries, merged into [`crate::routes::router`].

use axum::{
    Json,
    extract::{Path, Query, State, rejection::JsonRejection, rejection::QueryRejection},
    http::{HeaderMap, StatusCode, header},
    response::Response,
    routing::{get, post},
};
use serde::{Deserialize, Serialize};
use utoipa::{OpenApi, ToSchema};
use utoipa_axum::router::OpenApiRouter;

use super::{AddSound, AddedSound, LibrarySounds, SoundSearch};
use crate::{
    error::GenError,
    jobs::GenWork,
    routes::{GenState, JobAccepted, read, submit},
};

#[derive(OpenApi)]
// A job's result is any JSON in the contract; this one is named here so the page gets its type.
#[openapi(paths(library, search, preview, add), components(schemas(AddedSound)))]
struct LibraryApi;

pub(crate) fn router<S: GenState>() -> OpenApiRouter<S> {
    OpenApiRouter::with_openapi(LibraryApi::openapi())
        .route("/api/sounds", get(library::<S>))
        .route("/api/sounds/search", get(search::<S>))
        .route("/api/sounds/preview", get(preview::<S>))
        .route("/api/projects/{pid}/sounds", post(add::<S>))
}

/// Whether free sounds can be searched for.
#[derive(Debug, Serialize, ToSchema)]
pub struct SoundLibrary {
    /// False when nothing can be searched for or added now.
    pub available: bool,
    /// Why not.
    pub reason: Option<String>,
}

/// Whether free sounds can be searched for and added now. Nothing is sent to a library.
#[utoipa::path(get, path = "/api/sounds", tag = "sounds", responses((status = 200, body = SoundLibrary)))]
async fn library<S: GenState>(State(state): State<S>) -> Json<SoundLibrary> {
    let ready = match state.provider() {
        Some(provider) => provider.library_ready().await,
        None => Err(GenError::NotConfigured),
    };
    Json(SoundLibrary { available: ready.is_ok(), reason: ready.err().map(|error| error.to_string()) })
}

/// Searches one library of free sounds and music. The words are sent to that library.
#[utoipa::path(get, path = "/api/sounds/search", tag = "sounds", params(SoundSearch),
    responses((status = 200, body = LibrarySounds), (status = 400),
        (status = 409, description = "The library is not set up, with the reason"),
        (status = 429, description = "The library takes no more searches for now; see Retry-After"), (status = 502)))]
async fn search<S: GenState>(
    State(state): State<S>,
    query: Result<Query<SoundSearch>, QueryRejection>,
) -> Result<Json<LibrarySounds>, GenError> {
    let Query(search) = query.map_err(|e| GenError::Invalid(format!("The search is not valid: {}", e.body_text())))?;
    search.validate()?;
    let provider = state.provider().ok_or(GenError::NotConfigured)?;
    provider.search_sounds(&search).await.map(Json)
}

/// The query of `GET /api/sounds/preview`.
#[derive(Debug, Deserialize)]
pub struct PreviewQuery {
    /// The `preview_url` of a search result.
    url: String,
}

/// Plays a search result's `preview_url`, whole or by `Range`. Only the libraries' own file servers are asked.
#[utoipa::path(get, path = "/api/sounds/preview", tag = "sounds", params(("url" = String, Query)),
    responses((status = 200, description = "The sound"), (status = 206), (status = 400), (status = 502)))]
async fn preview<S: GenState>(
    State(state): State<S>,
    Query(query): Query<PreviewQuery>,
    headers: HeaderMap,
) -> Result<Response, GenError> {
    state.previews().open(&query.url, headers.get(header::RANGE)).await
}

/// Fetches one sound of a library into the project's media, with its licence and credit line; with a time it is also
/// proposed on the track "Music" or "Effects". Starts a job whose result is an `AddedSound`.
#[utoipa::path(post, path = "/api/projects/{pid}/sounds", tag = "sounds", params(("pid" = String, Path)),
    request_body = AddSound, responses((status = 202, body = JobAccepted), (status = 400), (status = 409),
        (status = 429, description = "The job queue is full; see Retry-After")))]
async fn add<S: GenState>(
    State(state): State<S>,
    Path(project): Path<String>,
    body: Result<Json<AddSound>, JsonRejection>,
) -> Result<(StatusCode, Json<JobAccepted>), GenError> {
    submit(state, project, GenWork::LibrarySound(read(body)?)).await
}
