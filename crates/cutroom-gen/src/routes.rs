//! The `gen` rows of the cutroom HTTP surface. The server merges [`router`] under its login layer; the `OpenAPI` paths
//! and schemas come with it.

use std::{future::Future, path::PathBuf, sync::Arc};

use axum::{
    Json,
    extract::{Path, Query, State, rejection::JsonRejection},
    http::StatusCode,
    routing::{get, post},
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use utoipa::{OpenApi, ToSchema};
use utoipa_axum::router::OpenApiRouter;
use uuid::Uuid;

use crate::{
    engine::{HttpEngine, safe_id},
    error::GenError,
    jobs::{GenJob, GenParams, GenWork, JobDeps},
    library::{self, preview::Previews},
    provider::{Catalog, GenModel, GenerationProvider, PollPolicy},
    sound::{PlaceSound, PlacedSound, SoundParams, SoundResult},
    takes::{Take, TakesStore, use_patch},
};

/// The newest version of the mix open in the editor.
const HEAD: &str = "head";
const DEFAULT_LIMIT: u32 = 50;
const MAX_LIMIT: u32 = 200;

/// What the routes and jobs need from the server.
pub trait GenState: Clone + Send + Sync + 'static {
    /// The takes repository.
    type Takes: TakesStore;

    /// The provider for the current settings; `None` when none is configured.
    fn provider(&self) -> Option<Arc<dyn GenerationProvider>>;
    /// The engine client.
    fn engine(&self) -> HttpEngine;
    /// The takes repository.
    fn takes(&self) -> Self::Takes;
    /// cutroom's data folder.
    fn data_dir(&self) -> PathBuf;
    /// What plays a library's sound before it is added.
    fn previews(&self) -> Previews;
    /// Queue `job` as a durable job of kind [`GenJob::kind`] that calls [`crate::jobs::run`], with `job` as its
    /// input; returns the `Job` as JSON.
    fn submit(&self, job: GenJob) -> impl Future<Output = Result<Value, GenError>> + Send;

    /// What a job runs with.
    ///
    /// # Errors
    /// [`GenError::NotConfigured`].
    fn deps(&self) -> Result<JobDeps<Self::Takes>, GenError> {
        Ok(JobDeps {
            provider: self.provider().ok_or(GenError::NotConfigured)?,
            engine: self.engine(),
            takes: self.takes(),
            data_dir: self.data_dir(),
            poll: PollPolicy::default(),
        })
    }
}

/// The `OpenAPI` paths and schemas of these routes.
#[derive(OpenApi)]
// A job's result is any JSON in the contract; the sound one is named here so the page gets its type.
#[openapi(paths(models, image, video, sound, place_sound, takes, use_take), components(schemas(SoundResult)))]
struct GenApi;

/// The generation and takes routes, at their full `/api` paths.
pub fn router<S: GenState>() -> OpenApiRouter<S> {
    OpenApiRouter::with_openapi(GenApi::openapi())
        .route("/api/gen/models", get(models::<S>))
        .route("/api/projects/{pid}/gen/image", post(image::<S>))
        .route("/api/projects/{pid}/gen/video", post(video::<S>))
        .route("/api/projects/{pid}/gen/sound", post(sound::<S>))
        .route("/api/projects/{pid}/gen/sound/place", post(place_sound::<S>))
        .route("/api/projects/{pid}/takes", get(takes::<S>))
        .route("/api/projects/{pid}/takes/{take}/use", post(use_take::<S>))
        .merge(library::routes::router())
}

/// `GET /api/gen/models`: the provider's models, or why there are none.
#[derive(Debug, Serialize, ToSchema)]
pub struct ModelsResponse {
    /// False when generation cannot be used now.
    pub available: bool,
    /// A generation server is set up; when false, the page asks for one rather than reporting a failure.
    pub configured: bool,
    /// Why not.
    pub reason: Option<String>,
    /// Image, video and sound models.
    pub items: Vec<GenModel>,
    /// Always `None`: the whole list comes at once.
    pub next_cursor: Option<String>,
    /// The chat model that can rewrite prompts, when one is reachable.
    pub chat_model: Option<String>,
}

#[utoipa::path(get, path = "/api/gen/models", tag = "gen", responses((status = 200, body = ModelsResponse)))]
async fn models<S: GenState>(State(state): State<S>) -> Json<ModelsResponse> {
    let provider = state.provider();
    let configured = provider.is_some();
    let answer = match provider {
        Some(provider) => provider.catalog().await,
        None => Err(GenError::NotConfigured),
    };
    let (catalog, reason) = match answer {
        Ok(catalog) => (catalog, None),
        Err(error) => (Catalog::default(), Some(error.to_string())),
    };
    Json(ModelsResponse {
        available: reason.is_none(),
        configured,
        reason,
        items: catalog.models,
        next_cursor: None,
        chat_model: catalog.chat_model,
    })
}

/// The answer to a generation request.
#[derive(Debug, Serialize, ToSchema)]
pub struct JobAccepted {
    /// The queued job, as `GET /api/jobs/{id}` shows it.
    pub job: Value,
}

pub(crate) fn read<T>(body: Result<Json<T>, JsonRejection>) -> Result<T, GenError> {
    let read = body.map(|Json(value)| value);
    read.map_err(|e| GenError::Invalid(format!("The request is not valid: {}", e.body_text())))
}

pub(crate) async fn submit<S: GenState>(
    state: S,
    project_id: String,
    work: GenWork,
) -> Result<(StatusCode, Json<JobAccepted>), GenError> {
    let job = GenJob { project_id, work };
    job.validate()?;
    if state.provider().is_none() {
        return Err(GenError::NotConfigured);
    }
    let job = state.submit(job).await?;
    Ok((StatusCode::ACCEPTED, Json(JobAccepted { job })))
}

#[utoipa::path(post, path = "/api/projects/{pid}/gen/image", tag = "gen", params(("pid" = String, Path)),
    request_body = GenParams, responses((status = 202, body = JobAccepted), (status = 400), (status = 409),
        (status = 429, description = "The job queue is full; see Retry-After")))]
async fn image<S: GenState>(
    State(state): State<S>,
    Path(project): Path<String>,
    body: Result<Json<GenParams>, JsonRejection>,
) -> Result<(StatusCode, Json<JobAccepted>), GenError> {
    submit(state, project, GenWork::Image(read(body)?)).await
}

#[utoipa::path(post, path = "/api/projects/{pid}/gen/video", tag = "gen", params(("pid" = String, Path)),
    request_body = GenParams, responses((status = 202, body = JobAccepted), (status = 400), (status = 409),
        (status = 429, description = "The job queue is full; see Retry-After")))]
async fn video<S: GenState>(
    State(state): State<S>,
    Path(project): Path<String>,
    body: Result<Json<GenParams>, JsonRejection>,
) -> Result<(StatusCode, Json<JobAccepted>), GenError> {
    submit(state, project, GenWork::Video(read(body)?)).await
}

/// Makes music or a sound effect and adds it to the project's media; with a time or a gap it is also proposed on the
/// timeline, with a clip it becomes its take. Starts a job whose result is a `SoundResult`.
#[utoipa::path(post, path = "/api/projects/{pid}/gen/sound", tag = "gen", params(("pid" = String, Path)),
    request_body = SoundParams, responses((status = 202, body = JobAccepted), (status = 400), (status = 409),
        (status = 429, description = "The job queue is full; see Retry-After")))]
async fn sound<S: GenState>(
    State(state): State<S>,
    Path(project): Path<String>,
    body: Result<Json<SoundParams>, JsonRejection>,
) -> Result<(StatusCode, Json<JobAccepted>), GenError> {
    submit(state, project, GenWork::Sound(read(body)?)).await
}

/// Proposes a sound of the project's media on the timeline, on the track "Music" or "Effects" or in a gap, as a change
/// to review: for the version chosen after listening.
#[utoipa::path(post, path = "/api/projects/{pid}/gen/sound/place", tag = "gen", params(("pid" = String, Path)),
    request_body = PlaceSound, responses((status = 200, body = PlacedSound), (status = 400), (status = 404),
        (status = 409, description = "The editor is still reading the file"), (status = 502)))]
async fn place_sound<S: GenState>(
    State(state): State<S>,
    Path(project): Path<String>,
    body: Result<Json<PlaceSound>, JsonRejection>,
) -> Result<Json<PlacedSound>, GenError> {
    read(body)?.propose(&state.engine(), &project).await.map(Json)
}

/// The query of `GET .../takes`.
#[derive(Debug, Deserialize)]
pub struct TakesQuery {
    /// The clip.
    pub clip: String,
    /// The `next_cursor` of the previous page.
    pub cursor: Option<String>,
    /// 1 to 200, default 50.
    pub limit: Option<u32>,
}

/// One take as listed.
#[derive(Debug, Serialize, ToSchema)]
pub struct TakeView {
    /// The take.
    #[serde(flatten)]
    pub take: Take,
    /// Whether this is the take in use.
    pub chosen: bool,
}

/// A page of takes, newest first.
#[derive(Debug, Serialize, ToSchema)]
pub struct TakesPage {
    /// The takes.
    pub items: Vec<TakeView>,
    /// Pass as `cursor` for older ones.
    pub next_cursor: Option<String>,
}

#[utoipa::path(get, path = "/api/projects/{pid}/takes", tag = "gen",
    params(("pid" = String, Path), ("clip" = String, Query), ("cursor" = Option<String>, Query),
        ("limit" = Option<u32>, Query)),
    responses((status = 200, body = TakesPage), (status = 400)))]
async fn takes<S: GenState>(
    State(state): State<S>,
    Path(project): Path<String>,
    Query(query): Query<TakesQuery>,
) -> Result<Json<TakesPage>, GenError> {
    safe_id(&project, "project")?;
    safe_id(&query.clip, "clip")?;
    let limit = query.limit.unwrap_or(DEFAULT_LIMIT);
    if !(1..=MAX_LIMIT).contains(&limit) {
        return Err(GenError::Invalid("limit must be from 1 to 200.".into()));
    }
    let page = state.takes().list(project.clone(), query.clip.clone(), query.cursor, limit).await?;
    let shown = match state.engine().timeline(&project, HEAD).await {
        Ok(timeline) => timeline.clip(&query.clip).and_then(|c| c.media_id.clone()),
        // The last one used is still worth showing when the engine is down.
        Err(error) => {
            tracing::warn!(%error, "takes listed without the timeline");
            None
        }
    };
    let chosen = state.takes().in_use(project, query.clip, shown).await?;
    let items = page.items.into_iter().map(|take| TakeView { chosen: chosen == Some(take.id), take }).collect();
    Ok(Json(TakesPage { items, next_cursor: page.next_cursor }))
}

/// The answer to `use`.
#[derive(Debug, Serialize, ToSchema)]
pub struct UseResponse {
    /// The take now in use.
    pub take: Take,
    /// The change to review; `None` when the clip already showed this take.
    pub change_id: Option<String>,
}

#[utoipa::path(post, path = "/api/projects/{pid}/takes/{take}/use", tag = "gen",
    params(("pid" = String, Path), ("take" = Uuid, Path)),
    responses((status = 200, body = UseResponse), (status = 404), (status = 502)))]
async fn use_take<S: GenState>(
    State(state): State<S>,
    Path((project, take)): Path<(String, Uuid)>,
) -> Result<Json<UseResponse>, GenError> {
    safe_id(&project, "project")?;
    let missing = || GenError::NotFound("That take does not exist.".into());
    let found = state.takes().take(take).await?;
    if found.project != project {
        return Err(missing());
    }
    let clip_id = found.clip.as_deref().ok_or_else(missing)?;
    let engine = state.engine();
    let timeline = engine.timeline(&project, HEAD).await?;
    let clip =
        timeline.clip(clip_id).ok_or_else(|| GenError::NotFound("That clip is no longer on the timeline.".into()))?;
    let change_id = if clip.media_id.as_deref() == Some(found.media_id.as_str()) {
        None
    } else {
        let duration = engine.media(&project, &found.media_id).await?.duration;
        let patch = use_patch(clip, &found.media_id, duration);
        let ops = json!([{ "op": "updateClip", "clipId": clip_id, "patch": patch }]);
        Some(engine.propose(&project, None, ops, "Use another take").await?)
    };
    let take = state.takes().mark_used(take).await?;
    Ok(Json(UseResponse { take, change_id }))
}

#[cfg(test)]
mod tests;
