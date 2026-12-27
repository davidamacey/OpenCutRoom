//! The suite routes of cutroom's API (build plan §3, the rows marked `suite`). Handlers check the request, call
//! the `OpenProcessor` client, filter the answer and return it.

use std::future::Future;

use axum::Json;
use axum::extract::rejection::{JsonRejection, PathRejection, QueryRejection};
use axum::extract::{Path, Query, State};
use axum::http::{StatusCode, header};
use axum::response::IntoResponse;
use axum::routing::{get, post};
use cutroom_core::id::safe_segment;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use utoipa::{OpenApi, ToSchema};
use utoipa_axum::router::OpenApiRouter;

use crate::SuiteError;
use crate::op::{OpClient, Page, wire};
use crate::privacy::{self, List};
use crate::pull::PullRequest;

const DEFAULT_LIMIT: u32 = 50;
const MAX_LIMIT: u32 = 200;
const MAX_QUERY_CHARS: usize = 500;

/// A pull waiting to run: what [`SuiteState::submit_pull`] queues and hands to [`crate::run_pull`].
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PullJob {
    /// The engine project.
    pub project_id: String,
    /// What to pull.
    pub request: PullRequest,
}

/// Where one library item lives in cutroom, from the record a finished pull leaves.
#[derive(Debug, Clone, Serialize, Deserialize, utoipa::ToSchema)]
#[schema(as = OpPullLink)]
pub struct SuiteLink {
    /// Engine project.
    pub project_id: String,
    /// Engine media.
    pub media_id: String,
    /// Library slug.
    pub op_project: String,
    /// `OpenProcessor` id.
    pub image_id: String,
}

/// What the suite routes need from the server.
pub trait SuiteState: Clone + Send + Sync + 'static {
    /// A client built from the current settings; [`SuiteError::NotConfigured`] when there is no address.
    fn op_client(&self) -> impl Future<Output = Result<OpClient, SuiteError>> + Send;

    /// Queue [`crate::run_pull`] as a durable job and return the job as the API shows it. When the job ends, each
    /// item of its result is recorded so that [`SuiteState::pull_links`] finds it.
    fn submit_pull(&self, job: PullJob) -> impl Future<Output = Result<Value, SuiteError>> + Send;

    /// The records of pulls of one item, newest first, in projects that still exist.
    fn pull_links(&self, image_id: &str) -> impl Future<Output = Result<Vec<SuiteLink>, SuiteError>> + Send;
}

/// The `OpenAPI` paths and schemas of these routes.
#[derive(OpenApi)]
#[openapi(paths(projects, albums, items, item, thumbnail, memories, moments, people, links, pull))]
struct SuiteApi;

/// The answer to a pull request.
#[derive(Debug, Serialize, ToSchema)]
pub struct PullAccepted {
    /// The queued job, as `GET /api/jobs/{id}` shows it.
    pub job: Value,
}

/// The suite routes, with their full `/api` paths, ready to merge into the server's router.
pub fn router<S: SuiteState>() -> OpenApiRouter<S> {
    OpenApiRouter::with_openapi(SuiteApi::openapi())
        .route("/api/op/projects", get(projects::<S>))
        .route("/api/op/projects/{id}/albums", get(albums::<S>))
        .route("/api/op/projects/{id}/items", get(items::<S>))
        .route("/api/op/projects/{id}/items/{image_id}", get(item::<S>))
        .route("/api/op/projects/{id}/thumbnails/{image_id}", get(thumbnail::<S>))
        .route("/api/op/projects/{id}/memories", get(memories::<S>))
        .route("/api/op/moments", get(moments::<S>))
        .route("/api/op/people", get(people::<S>))
        .route("/api/op/links", get(links::<S>))
        .route("/api/projects/{pid}/pull", post(pull::<S>))
}

/// The query of every list: paging plus the filters the routes use.
#[derive(Debug, Default, Deserialize)]
struct ListQuery {
    cursor: Option<String>,
    limit: Option<u32>,
    #[serde(default)]
    q: String,
    album: Option<String>,
    op_project: Option<String>,
    /// Person ids, comma separated.
    #[serde(default)]
    person: String,
}

impl ListQuery {
    fn page(&self) -> Page {
        Page { cursor: self.cursor.clone(), limit: self.limit.unwrap_or(DEFAULT_LIMIT).clamp(1, MAX_LIMIT) }
    }

    fn words(&self) -> Result<&str, SuiteError> {
        let q = self.q.trim();
        if q.chars().count() > MAX_QUERY_CHARS {
            return Err(SuiteError::BadRequest("The search text is too long.".into()));
        }
        Ok(q)
    }

    async fn library(&self, client: &OpClient) -> Result<String, SuiteError> {
        match &self.op_project {
            Some(slug) => Ok(slug.clone()),
            None => client.default_library().await,
        }
    }
}

type Parsed = Result<Query<ListQuery>, QueryRejection>;
type Ids<T> = Result<Path<T>, PathRejection>;

fn query(parsed: Parsed) -> Result<ListQuery, SuiteError> {
    parsed.map(|Query(q)| q).map_err(|e| SuiteError::BadRequest(e.body_text()))
}

fn path<T>(parsed: Ids<T>) -> Result<T, SuiteError> {
    parsed.map(|Path(p)| p).map_err(|e| SuiteError::BadRequest(e.body_text()))
}

#[utoipa::path(get, path = "/api/op/projects", tag = "suite",
    params(("cursor" = Option<String>, Query), ("limit" = Option<u32>, Query)),
    responses((status = 200, body = List<privacy::Library>), (status = 400), (status = 409), (status = 502)))]
async fn projects<S: SuiteState>(
    State(state): State<S>,
    parsed: Parsed,
) -> Result<Json<List<privacy::Library>>, SuiteError> {
    let page = query(parsed)?.page();
    let answer = state.op_client().await?.projects(&page).await?;
    Ok(Json(privacy::libraries(answer)))
}

#[utoipa::path(get, path = "/api/op/projects/{id}/albums", tag = "suite",
    params(("id" = String, Path), ("q" = Option<String>, Query), ("cursor" = Option<String>, Query), ("limit" = Option<u32>, Query)),
    responses((status = 200, body = List<privacy::Album>), (status = 400), (status = 409), (status = 502)))]
async fn albums<S: SuiteState>(
    State(state): State<S>,
    ids: Ids<String>,
    parsed: Parsed,
) -> Result<Json<List<privacy::Album>>, SuiteError> {
    let (project, query) = (path(ids)?, query(parsed)?);
    let answer = state.op_client().await?.albums(&project, query.words()?, &query.page()).await?;
    Ok(Json(privacy::albums(answer)))
}

/// An album's photos and videos, or every video when no album is named.
#[utoipa::path(get, path = "/api/op/projects/{id}/items", tag = "suite",
    params(("id" = String, Path), ("album" = Option<String>, Query), ("cursor" = Option<String>, Query), ("limit" = Option<u32>, Query)),
    responses((status = 200, body = List<privacy::Item>), (status = 400), (status = 409), (status = 502)))]
async fn items<S: SuiteState>(
    State(state): State<S>,
    ids: Ids<String>,
    parsed: Parsed,
) -> Result<Json<List<privacy::Item>>, SuiteError> {
    let (project, query) = (path(ids)?, query(parsed)?);
    let client = state.op_client().await?;
    let list = match &query.album {
        Some(album) => privacy::tiles(client.album_items(&project, album, &query.page()).await?),
        None => privacy::videos(client.videos(&project, &query.page()).await?),
    };
    Ok(Json(list))
}

#[utoipa::path(get, path = "/api/op/projects/{id}/items/{image_id}", tag = "suite",
    params(("id" = String, Path), ("image_id" = String, Path)),
    responses((status = 200, body = privacy::ItemDetail), (status = 400), (status = 409), (status = 502)))]
async fn item<S: SuiteState>(
    State(state): State<S>,
    ids: Ids<(String, String)>,
) -> Result<Json<privacy::ItemDetail>, SuiteError> {
    let (project, image) = path(ids)?;
    let answer = state.op_client().await?.detail(&project, &image).await?;
    Ok(Json(privacy::detail(answer)))
}

/// The thumbnail needs the key, so the browser gets it through cutroom.
#[utoipa::path(get, path = "/api/op/projects/{id}/thumbnails/{image_id}", tag = "suite",
    params(("id" = String, Path), ("image_id" = String, Path)),
    responses((status = 200, body = Vec<u8>, content_type = "image/*"), (status = 404), (status = 409), (status = 502)))]
async fn thumbnail<S: SuiteState>(
    State(state): State<S>,
    ids: Ids<(String, String)>,
) -> Result<impl IntoResponse, SuiteError> {
    let (project, image) = path(ids)?;
    let (kind, bytes) = state.op_client().await?.thumbnail(&project, &image).await?;
    let headers = [
        (header::CONTENT_TYPE, kind),
        (header::CACHE_CONTROL, "private, max-age=3600".to_owned()),
        (header::X_CONTENT_TYPE_OPTIONS, "nosniff".to_owned()),
    ];
    Ok((headers, bytes))
}

#[utoipa::path(get, path = "/api/op/projects/{id}/memories", tag = "suite",
    params(("id" = String, Path), ("cursor" = Option<String>, Query), ("limit" = Option<u32>, Query)),
    responses((status = 200, body = List<privacy::Memory>), (status = 400), (status = 409), (status = 502)))]
async fn memories<S: SuiteState>(
    State(state): State<S>,
    ids: Ids<String>,
    parsed: Parsed,
) -> Result<Json<List<privacy::Memory>>, SuiteError> {
    let (project, query) = (path(ids)?, query(parsed)?);
    let answer = state.op_client().await?.memories(&project, &query.page()).await?;
    Ok(Json(privacy::memories(answer)))
}

/// Library search; a video that matched carries the span.
#[utoipa::path(get, path = "/api/op/moments", tag = "suite",
    params(("q" = Option<String>, Query), ("person" = Option<String>, Query, description = "Person ids, comma separated"),
        ("op_project" = Option<String>, Query), ("cursor" = Option<String>, Query), ("limit" = Option<u32>, Query)),
    responses((status = 200, body = List<privacy::Item>), (status = 400), (status = 409), (status = 502)))]
async fn moments<S: SuiteState>(
    State(state): State<S>,
    parsed: Parsed,
) -> Result<Json<List<privacy::Item>>, SuiteError> {
    let query = query(parsed)?;
    let words = query.words()?;
    let persons: Vec<String> = query.person.split(',').filter(|p| !p.is_empty()).map(str::to_owned).collect();
    if words.is_empty() && persons.is_empty() {
        return Err(SuiteError::BadRequest("Type what to look for, or pick a person.".into()));
    }
    let client = state.op_client().await?;
    let project = query.library(&client).await?;
    let answer: wire::Tiles = client.search(&project, words, &persons, &query.page()).await?;
    Ok(Json(privacy::tiles(answer)))
}

#[utoipa::path(get, path = "/api/op/people", tag = "suite",
    params(("op_project" = Option<String>, Query), ("cursor" = Option<String>, Query), ("limit" = Option<u32>, Query)),
    responses((status = 200, body = List<privacy::Person>), (status = 400), (status = 409), (status = 502)))]
async fn people<S: SuiteState>(
    State(state): State<S>,
    parsed: Parsed,
) -> Result<Json<List<privacy::Person>>, SuiteError> {
    let query = query(parsed)?;
    let client = state.op_client().await?;
    let project = query.library(&client).await?;
    let answer = client.people(&project, &query.page()).await?;
    Ok(Json(privacy::people(answer)))
}

#[derive(Debug, Deserialize)]
struct LinkQuery {
    asset: String,
    op_project: Option<String>,
}

#[utoipa::path(get, path = "/api/op/links", tag = "suite",
    params(("asset" = String, Query), ("op_project" = Option<String>, Query)),
    responses((status = 200, body = List<SuiteLink>), (status = 400)))]
async fn links<S: SuiteState>(
    State(state): State<S>,
    parsed: Result<Query<LinkQuery>, QueryRejection>,
) -> Result<Json<List<SuiteLink>>, SuiteError> {
    let Query(query) = parsed.map_err(|e| SuiteError::BadRequest(e.body_text()))?;
    if !safe_segment(&query.asset) {
        return Err(SuiteError::BadRequest("That is not an OpenProcessor id.".into()));
    }
    let mut items = state.pull_links(&query.asset).await?;
    items.retain(|link| query.op_project.as_ref().is_none_or(|p| p == &link.op_project));
    Ok(Json(List { items, next_cursor: None }))
}

#[utoipa::path(post, path = "/api/projects/{pid}/pull", tag = "suite",
    params(("pid" = String, Path)),
    request_body = PullRequest,
    responses((status = 202, body = PullAccepted), (status = 400), (status = 409),
        (status = 429, description = "The job queue is full; see Retry-After")))]
async fn pull<S: SuiteState>(
    State(state): State<S>,
    ids: Ids<String>,
    body: Result<Json<PullRequest>, JsonRejection>,
) -> Result<impl IntoResponse, SuiteError> {
    let project_id = path(ids)?;
    if !safe_segment(&project_id) {
        return Err(SuiteError::BadRequest("That is not a project id.".into()));
    }
    let Json(request) = body.map_err(|e| SuiteError::BadRequest(e.body_text()))?;
    request.validate()?;
    // Fail now, not in the job, when OpenProcessor is not set up.
    state.op_client().await?;
    let job = state.submit_pull(PullJob { project_id, request }).await?;
    Ok((StatusCode::ACCEPTED, Json(PullAccepted { job })))
}
