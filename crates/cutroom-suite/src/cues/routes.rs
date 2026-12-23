//! The cue routes of cutroom's API. Handlers check the request and call [`cues_for`]; the link routes record which
//! `OpenTranscribe` file holds a media item's voice context.
//!
//! | Route | What |
//! |---|---|
//! | `GET /api/projects/{pid}/media/{mid}/cues?from=&to=` | the media's cues, in its own seconds |
//! | `PUT /api/projects/{pid}/media/{mid}/cues/link` | link an `OpenTranscribe` file |
//! | `DELETE /api/projects/{pid}/media/{mid}/cues/link` | forget the link |

use std::future::Future;

use axum::Json;
use axum::extract::rejection::{JsonRejection, PathRejection, QueryRejection};
use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::routing::get;
use serde::{Deserialize, Serialize};
use utoipa::{OpenApi, ToSchema};
use utoipa_axum::router::OpenApiRouter;
use uuid::Uuid;

use super::model::{self, CueList, CueState, EmotionShown, Range};
use super::{CueError, TranscribeBackend};
use crate::op::is_safe_segment;

/// The settings the cue routes read, as they are now.
#[derive(Debug, Clone, Default)]
pub struct CueSettings {
    /// Editing cues on.
    pub enabled: bool,
    /// Emotion among the cues.
    pub emotion: bool,
    /// The `OpenTranscribe` backend address.
    pub backend_url: Option<String>,
    /// Its service token.
    pub backend_token: Option<String>,
}

/// What the cue routes need from the server.
pub trait CuesState: Clone + Send + Sync + 'static {
    /// The settings in effect.
    fn cue_settings(&self) -> impl Future<Output = CueSettings> + Send;

    /// The `OpenTranscribe` file linked to one media item.
    fn transcribe_link(
        &self,
        project: String,
        media: String,
    ) -> impl Future<Output = Result<Option<String>, CueError>> + Send;

    /// Records the link of one media item.
    fn set_transcribe_link(
        &self,
        project: String,
        media: String,
        file: String,
    ) -> impl Future<Output = Result<(), CueError>> + Send;

    /// Forgets the link of one media item; true when there was one.
    fn remove_transcribe_link(
        &self,
        project: String,
        media: String,
    ) -> impl Future<Output = Result<bool, CueError>> + Send;
}

/// The `OpenAPI` paths and schemas of these routes.
#[derive(OpenApi)]
#[openapi(paths(list, link, unlink))]
struct CuesApi;

/// The cue routes, with their full `/api` paths, ready to merge into the server's router.
pub fn router<S: CuesState>() -> OpenApiRouter<S> {
    OpenApiRouter::with_openapi(CuesApi::openapi())
        .route("/api/projects/{pid}/media/{mid}/cues", get(list::<S>))
        .route("/api/projects/{pid}/media/{mid}/cues/link", axum::routing::put(link::<S>).delete(unlink::<S>))
}

/// The cues of one media item, with the settings, the link and the privacy rules applied.
///
/// # Errors
/// [`CueError`] from the link lookup or the `OpenTranscribe` read.
pub async fn cues_for<S: CuesState>(state: &S, project: &str, media: &str, range: Range) -> Result<CueList, CueError> {
    let settings = state.cue_settings().await;
    let emotion = if settings.emotion { EmotionShown::Shown } else { EmotionShown::Off };
    if !settings.enabled {
        return Ok(CueList::empty(CueState::Off, emotion, None));
    }
    let (Some(url), Some(token)) = (settings.backend_url, settings.backend_token) else {
        return Ok(CueList::empty(CueState::NotSetUp, emotion, None));
    };
    let Some(file) = state.transcribe_link(project.to_owned(), media.to_owned()).await? else {
        return Ok(CueList::empty(CueState::Unlinked, emotion, None));
    };
    let uuid = Uuid::parse_str(&file).map_err(|_| CueError::Internal("A stored link is not a file id.".into()))?;
    let read = TranscribeBackend::new(&url, &token)?.read(uuid).await?;
    Ok(model::build(&read, range, settings.emotion, Some(file)))
}

/// The query of `GET .../cues`.
#[derive(Debug, Deserialize, utoipa::IntoParams)]
#[into_params(parameter_in = Query)]
pub struct CueQuery {
    /// From, seconds of the media.
    from: Option<f64>,
    /// To, seconds of the media.
    to: Option<f64>,
}

/// The body of `PUT .../cues/link` and its answer.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct CueLink {
    /// The `OpenTranscribe` file's uuid.
    pub file_uuid: Uuid,
}

fn ids(parsed: Result<Path<(String, String)>, PathRejection>) -> Result<(String, String), CueError> {
    let Path((project, media)) = parsed.map_err(|e| CueError::BadRequest(e.body_text()))?;
    if !is_safe_segment(&project) || !is_safe_segment(&media) {
        return Err(CueError::BadRequest("That is not a project or media id.".into()));
    }
    Ok((project, media))
}

fn range(query: &CueQuery) -> Result<Range, CueError> {
    let ok = |v: Option<f64>| v.is_none_or(|v| v.is_finite() && v >= 0.0);
    let ordered = match (query.from, query.to) {
        (Some(from), Some(to)) => from <= to,
        _ => true,
    };
    if ok(query.from) && ok(query.to) && ordered {
        Ok(Range { from: query.from, to: query.to })
    } else {
        Err(CueError::BadRequest("from and to are seconds, from before to.".into()))
    }
}

/// A media item's editing cues: hints with scores from audio models, never instructions.
#[utoipa::path(get, path = "/api/projects/{pid}/media/{mid}/cues", tag = "cues",
    params(("pid" = String, Path), ("mid" = String, Path), CueQuery),
    responses((status = 200, body = CueList), (status = 400), (status = 404), (status = 409), (status = 502)))]
async fn list<S: CuesState>(
    State(state): State<S>,
    parsed: Result<Path<(String, String)>, PathRejection>,
    query: Result<Query<CueQuery>, QueryRejection>,
) -> Result<Json<CueList>, CueError> {
    let (project, media) = ids(parsed)?;
    let Query(query) = query.map_err(|e| CueError::BadRequest(e.body_text()))?;
    Ok(Json(cues_for(&state, &project, &media, range(&query)?).await?))
}

/// Links the `OpenTranscribe` file that holds this media item's voice context.
#[utoipa::path(put, path = "/api/projects/{pid}/media/{mid}/cues/link", tag = "cues",
    params(("pid" = String, Path), ("mid" = String, Path)),
    request_body = CueLink,
    responses((status = 200, body = CueLink), (status = 400)))]
async fn link<S: CuesState>(
    State(state): State<S>,
    parsed: Result<Path<(String, String)>, PathRejection>,
    body: Result<Json<CueLink>, JsonRejection>,
) -> Result<Json<CueLink>, CueError> {
    let (project, media) = ids(parsed)?;
    let Json(body) = body.map_err(|e| CueError::BadRequest(e.body_text()))?;
    state.set_transcribe_link(project, media, body.file_uuid.to_string()).await?;
    Ok(Json(body))
}

/// Forgets the link; the file stays in `OpenTranscribe`.
#[utoipa::path(delete, path = "/api/projects/{pid}/media/{mid}/cues/link", tag = "cues",
    params(("pid" = String, Path), ("mid" = String, Path)),
    responses((status = 204), (status = 400), (status = 404)))]
async fn unlink<S: CuesState>(
    State(state): State<S>,
    parsed: Result<Path<(String, String)>, PathRejection>,
) -> Result<StatusCode, CueError> {
    let (project, media) = ids(parsed)?;
    if state.remove_transcribe_link(project, media).await? {
        Ok(StatusCode::NO_CONTENT)
    } else {
        Err(CueError::NotLinked)
    }
}
