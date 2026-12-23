//! The suite routes of cutroom's API (build plan §3, the rows marked `suite`). Handlers check the request, call
//! the `OpenProcessor` client, filter the answer and return it.

use std::future::Future;

use axum::extract::rejection::{JsonRejection, PathRejection, QueryRejection};
use axum::extract::{Path, Query, State};
use axum::http::{StatusCode, header};
use axum::response::IntoResponse;
use axum::routing::{get, post};
use axum::{Json, Router};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::SuiteError;
use crate::op::{OpClient, Page, is_safe_segment, wire};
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
#[derive(Debug, Clone, Serialize, Deserialize)]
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

/// The suite routes, with their full `/api` paths, ready to merge into the server's router.
pub fn router<S: SuiteState>() -> Router<S> {
    Router::new()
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

async fn projects<S: SuiteState>(
    State(state): State<S>,
    parsed: Parsed,
) -> Result<Json<List<privacy::Library>>, SuiteError> {
    let page = query(parsed)?.page();
    let answer = state.op_client().await?.projects(&page).await?;
    Ok(Json(privacy::libraries(answer)))
}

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

async fn item<S: SuiteState>(
    State(state): State<S>,
    ids: Ids<(String, String)>,
) -> Result<Json<privacy::ItemDetail>, SuiteError> {
    let (project, image) = path(ids)?;
    let answer = state.op_client().await?.detail(&project, &image).await?;
    Ok(Json(privacy::detail(answer)))
}

/// The thumbnail needs the key, so the browser gets it through cutroom.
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

async fn links<S: SuiteState>(
    State(state): State<S>,
    parsed: Result<Query<LinkQuery>, QueryRejection>,
) -> Result<Json<List<SuiteLink>>, SuiteError> {
    let Query(query) = parsed.map_err(|e| SuiteError::BadRequest(e.body_text()))?;
    if !is_safe_segment(&query.asset) {
        return Err(SuiteError::BadRequest("That is not an OpenProcessor id.".into()));
    }
    let mut items = state.pull_links(&query.asset).await?;
    items.retain(|link| query.op_project.as_ref().is_none_or(|p| p == &link.op_project));
    Ok(Json(List { items, next_cursor: None }))
}

async fn pull<S: SuiteState>(
    State(state): State<S>,
    ids: Ids<String>,
    body: Result<Json<PullRequest>, JsonRejection>,
) -> Result<impl IntoResponse, SuiteError> {
    let project_id = path(ids)?;
    if !is_safe_segment(&project_id) {
        return Err(SuiteError::BadRequest("That is not a project id.".into()));
    }
    let Json(request) = body.map_err(|e| SuiteError::BadRequest(e.body_text()))?;
    request.validate()?;
    // Fail now, not in the job, when OpenProcessor is not set up.
    state.op_client().await?;
    let job = state.submit_pull(PullJob { project_id, request }).await?;
    Ok((StatusCode::ACCEPTED, Json(json!({ "job": job }))))
}
