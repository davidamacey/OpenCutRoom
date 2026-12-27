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
use cutroom_core::id::safe_segment;
use cutroom_core::store::sound_facts::{SoundAnalysis, SoundMoment};
use serde::{Deserialize, Serialize};
use utoipa::{OpenApi, ToSchema};
use utoipa_axum::router::OpenApiRouter;
use uuid::Uuid;

use super::model::{self, CueList, CueState, EmotionShown, Range};
use super::{CueError, TranscribeBackend};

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

    /// The audio engine's sound facts of one media item.
    fn heard(
        &self,
        project: String,
        media: String,
    ) -> impl Future<Output = Result<Option<(SoundAnalysis, Vec<SoundMoment>)>, CueError>> + Send;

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

/// The cues of one media item, with the settings, the link and the privacy rules applied: what the audio engine heard,
/// and for a file linked by hand what `OpenTranscribe` has besides.
///
/// # Errors
/// [`CueError`] from the lookups or, when the engine heard nothing, the `OpenTranscribe` read.
pub async fn cues_for<S: CuesState>(state: &S, project: &str, media: &str, range: Range) -> Result<CueList, CueError> {
    let settings = state.cue_settings().await;
    let emotion = if settings.emotion { EmotionShown::Shown } else { EmotionShown::Off };
    if !settings.enabled {
        return Ok(CueList::empty(CueState::Off, emotion, None));
    }
    let heard = state.heard(project.to_owned(), media.to_owned()).await?;
    let heard = heard.map(|(analysis, moments)| model::heard(&analysis, &moments, range, settings.emotion));
    let (Some(url), Some(token)) = (&settings.backend_url, &settings.backend_token) else {
        return Ok(heard.unwrap_or_else(|| CueList::empty(CueState::NotSetUp, emotion, None)));
    };
    let Some(file) = state.transcribe_link(project.to_owned(), media.to_owned()).await? else {
        return Ok(heard.unwrap_or_else(|| CueList::empty(CueState::Unlinked, emotion, None)));
    };
    let library = linked(url, token, file.clone(), range, settings.emotion).await;
    match (heard, library) {
        (None, library) => library,
        (Some(heard), Ok(library)) => Ok(model::merge(heard, library)),
        // Said beside the cues: what the engine heard stands.
        (Some(heard), Err(error)) => Ok(model::without_library(heard, &error.to_string(), file)),
    }
}

/// The cues of the `OpenTranscribe` file linked by hand.
async fn linked(url: &str, token: &str, file: String, range: Range, emotion: bool) -> Result<CueList, CueError> {
    let uuid = Uuid::parse_str(&file).map_err(|_| CueError::Internal("A stored link is not a file id.".into()))?;
    let read = TranscribeBackend::new(url, token)?.read(uuid).await?;
    Ok(model::build(&read, range, emotion, Some(file)))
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
    if !safe_segment(&project) || !safe_segment(&media) {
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
