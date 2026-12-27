//! The suite routes of cutroom's API (build plan §3, the rows marked `suite`). Handlers check the request, call
//! the `OpenProcessor` client, filter the answer and return it.

use std::collections::BTreeSet;
use std::future::Future;

use axum::Json;
use axum::extract::rejection::{JsonRejection, PathRejection, QueryRejection};
use axum::extract::{Path, Query, State};
use axum::http::{StatusCode, header};
use axum::response::IntoResponse;
use axum::routing::{get, post};
use cutroom_core::Store;
use cutroom_core::id::safe_segment;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use utoipa::{OpenApi, ToSchema};
use utoipa_axum::router::OpenApiRouter;

use crate::measure::EngineReads;
use crate::op::{Filter, OpClient, Page, Quality, wire};
use crate::privacy::{self, List};
use crate::pull::PullRequest;
use crate::{SuiteError, facts, shots};

const DEFAULT_LIMIT: u32 = 50;
const MAX_LIMIT: u32 = 200;
const MAX_QUERY_CHARS: usize = 500;
/// Most chips dropped, picked or applied at once (`OpenProcessor`'s own bound is 20 of each).
const MAX_CHOICES: usize = 20;
/// How the keys `OpenProcessor` gives its places begin.
const PLACE_KEYS: [&str; 3] = ["country:", "admin1:", "locality:"];

/// A pull waiting to run: what [`SuiteState::submit_pull`] queues and hands to [`crate::run_pull`].
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PullJob {
    /// The engine project.
    pub project_id: String,
    /// What to pull.
    pub request: PullRequest,
}

/// Where one library item lives in cutroom, from the record a pull leaves.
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
pub trait SuiteState: EngineReads + Clone + 'static {
    /// Our records.
    fn store(&self) -> &Store;

    /// Queue [`crate::run_facts`] for a project as a job, unless one is waiting or running, and return the job as the
    /// API shows it; `None` when the last one failed just now, so that a page left open does not retry at every look.
    fn start_facts(&self, project: &str) -> impl Future<Output = Result<Option<Value>, SuiteError>> + Send;

    /// A client built from the current settings; [`SuiteError::NotConfigured`] when there is no address.
    fn op_client(&self) -> impl Future<Output = Result<OpClient, SuiteError>> + Send;

    /// Queue [`crate::run_pull`] as a durable job and return the job as the API shows it. Each item is
    /// recorded as it is imported, so that [`SuiteState::pull_links`] finds it however the job ends.
    fn submit_pull(&self, job: PullJob) -> impl Future<Output = Result<Value, SuiteError>> + Send;

    /// The records of pulls of one item, newest first, in projects that still exist.
    fn pull_links(&self, image_id: &str) -> impl Future<Output = Result<Vec<SuiteLink>, SuiteError>> + Send;
}

/// The `OpenAPI` paths and schemas of these routes.
#[derive(OpenApi)]
#[openapi(paths(projects, albums, items, item, thumbnail, memories, moments, understand, people, links, pull))]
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
        .route("/api/op/understand", get(understand::<S>))
        .route("/api/op/people", get(people::<S>))
        .route("/api/op/links", get(links::<S>))
        .route("/api/projects/{pid}/pull", post(pull::<S>))
        .merge(facts::router())
        .merge(shots::router())
}

/// The query of every list: paging plus the filters the routes use.
#[derive(Debug, Default, Deserialize)]
pub(crate) struct ListQuery {
    cursor: Option<String>,
    limit: Option<u32>,
    #[serde(default)]
    q: String,
    album: Option<String>,
    op_project: Option<String>,
    /// Person ids, comma separated.
    #[serde(default)]
    person: String,
    /// Object classes, comma separated.
    #[serde(default)]
    object: String,
    /// A place's name, or place keys, comma separated.
    #[serde(default)]
    place: String,
    taken_from: Option<String>,
    taken_to: Option<String>,
    favourite: Option<bool>,
    quality: Option<Quality>,
    media_kind: Option<wire::MediaKind>,
}

/// The parts of a comma separated value.
fn listed(value: &str) -> Vec<String> {
    value.split(',').map(str::trim).filter(|v| !v.is_empty()).map(str::to_owned).collect()
}

/// A day, `2026-06-14`.
fn day(value: Option<&String>) -> Result<Option<String>, SuiteError> {
    let Some(value) = value.map(|v| v.trim()).filter(|v| !v.is_empty()) else { return Ok(None) };
    let digits = |at: std::ops::Range<usize>| value.as_bytes()[at].iter().all(u8::is_ascii_digit);
    let shaped = value.len() == 10 && digits(0..4) && digits(5..7) && digits(8..10);
    if !shaped || value.as_bytes()[4] != b'-' || value.as_bytes()[7] != b'-' {
        return Err(SuiteError::BadRequest("Write a day as 2026-06-14.".into()));
    }
    Ok(Some(value.to_owned()))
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

    /// The search terms asked for. A place given by name is not looked up yet.
    fn filter(&self) -> Result<Filter, SuiteError> {
        if [&self.person, &self.object, &self.place].iter().any(|v| v.chars().count() > MAX_QUERY_CHARS) {
            return Err(SuiteError::BadRequest("A search filter is too long.".into()));
        }
        Ok(Filter {
            person: listed(&self.person),
            place: listed(&self.place),
            class_name: listed(&self.object),
            taken_from: day(self.taken_from.as_ref())?,
            taken_to: day(self.taken_to.as_ref())?,
            favourite: self.favourite,
            quality: self.quality,
            media_kind: self.media_kind,
        })
    }

    async fn library(&self, client: &OpClient) -> Result<String, SuiteError> {
        match &self.op_project {
            Some(slug) => Ok(slug.clone()),
            None => client.default_library().await,
        }
    }
}

pub(crate) type Parsed = Result<Query<ListQuery>, QueryRejection>;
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
    let client = state.op_client().await?;
    let answer = client.detail(&project, &image).await?;
    let visible = if answer.people.is_empty() { BTreeSet::new() } else { client.visible_people(&project).await? };
    Ok(Json(privacy::detail(answer, &visible)))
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

/// Library search by words, by filters or by both; a video that matched carries the span.
#[utoipa::path(get, path = "/api/op/moments", tag = "suite",
    params(("q" = Option<String>, Query), ("person" = Option<String>, Query, description = "Person ids, comma separated"),
        ("place" = Option<String>, Query, description = "A place's name, or place keys, comma separated"),
        ("object" = Option<String>, Query, description = "Kinds of object, comma separated"),
        ("taken_from" = Option<String>, Query, description = "First day, `2026-06-14`"),
        ("taken_to" = Option<String>, Query, description = "Last day"),
        ("favourite" = Option<bool>, Query), ("quality" = Option<Quality>, Query),
        ("media_kind" = Option<wire::MediaKind>, Query),
        ("op_project" = Option<String>, Query), ("cursor" = Option<String>, Query), ("limit" = Option<u32>, Query)),
    responses((status = 200, body = List<privacy::Item>), (status = 400), (status = 409), (status = 502)))]
async fn moments<S: SuiteState>(
    State(state): State<S>,
    parsed: Parsed,
) -> Result<Json<List<privacy::Item>>, SuiteError> {
    let (_, _, answer): (_, _, wire::Tiles) = search(&state, parsed, MAX_LIMIT).await?;
    Ok(Json(privacy::tiles(answer)))
}

/// The library search `GET /api/op/moments` makes, with at most `most` results, and the client and library it used.
pub(crate) async fn search<S: SuiteState, T: DeserializeOwned>(
    state: &S,
    parsed: Parsed,
    most: u32,
) -> Result<(OpClient, String, T), SuiteError> {
    let query = query(parsed)?;
    let words = query.words()?;
    let mut filter = query.filter()?;
    if words.is_empty() && filter.is_empty() {
        return Err(SuiteError::BadRequest("Type what to look for, or pick a person or another filter.".into()));
    }
    let client = state.op_client().await?;
    let project = query.library(&client).await?;
    if !filter.place.iter().all(|place| PLACE_KEYS.iter().any(|key| place.starts_with(key))) {
        let name = query.place.trim();
        filter.place = client
            .place_named(&project, name)
            .await?
            .ok_or_else(|| SuiteError::BadRequest(format!("The library has no place called \"{name}\".")))?;
    }
    let mut page = query.page();
    page.limit = page.limit.min(most);
    let answer = client.search(&project, words, &filter, &page).await?;
    Ok((client, project, answer))
}

/// A typed sentence as the filters and words `GET /api/op/moments` takes. `drop`, `pick` and `apply` name a chip each
/// and may be repeated.
#[utoipa::path(get, path = "/api/op/understand", tag = "suite",
    params(("q" = String, Query), ("op_project" = Option<String>, Query),
        ("drop" = Option<Vec<String>>, Query, description = "Chips taken away"),
        ("pick" = Option<Vec<String>>, Query, description = "Alternatives chosen in place of a chip"),
        ("apply" = Option<Vec<String>>, Query, description = "Offered chips turned into filters")),
    responses((status = 200, body = privacy::Understood), (status = 400), (status = 409), (status = 502)))]
async fn understand<S: SuiteState>(
    State(state): State<S>,
    parsed: Result<Query<Vec<(String, String)>>, QueryRejection>,
) -> Result<Json<privacy::Understood>, SuiteError> {
    let Query(pairs) = parsed.map_err(|e| SuiteError::BadRequest(e.body_text()))?;
    let one = |name: &str| pairs.iter().find(|(key, _)| key == name).map(|(_, value)| value.trim());
    let sentence = one("q").filter(|q| (1..=MAX_QUERY_CHARS).contains(&q.chars().count()));
    let sentence = sentence.ok_or_else(|| SuiteError::BadRequest("Type a sentence of up to 500 characters.".into()))?;
    let choice =
        |(key, value): &&(String, String)| matches!(key.as_str(), "drop" | "pick" | "apply") && !value.is_empty();
    let mut choices: Vec<_> = pairs.iter().filter(choice).map(|(k, v)| (k.as_str(), v.as_str())).collect();
    if choices.len() > MAX_CHOICES {
        return Err(SuiteError::BadRequest("Change at most 20 chips at a time.".into()));
    }
    let client = state.op_client().await?;
    let project = match one("op_project") {
        Some(slug) => slug.to_owned(),
        None => client.default_library().await?,
    };
    let mut answer = client.understand(&project, sentence, &choices).await?;
    let people = answer.chips.iter().any(|chip| chip.kind == "person");
    let visible = if people { client.visible_people(&project).await? } else { BTreeSet::new() };
    let refused: Vec<_> =
        answer.chips.iter().filter(|c| c.applied && !privacy::carries(c, &visible)).take(MAX_CHOICES).collect();
    let left_out: Vec<String> = refused.iter().map(|chip| chip.typed.clone()).collect();
    if !refused.is_empty() {
        // Dropped, a chip's words go back into the words to search with, so nothing typed is lost.
        let ids: Vec<String> = refused.iter().map(|chip| chip.chip_id.clone()).collect();
        choices.extend(ids.iter().map(|id| ("drop", id.as_str())));
        answer = client.understand(&project, sentence, &choices).await?;
    }
    Ok(Json(privacy::understood(answer, left_out, &visible)))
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
