//! AI masks ([`cutroom_suite::masks`]): what the mask service can do, finding a subject in one frame, and following it
//! through a clip. No adapter to a mask service exists yet, so every route says that the feature is off and why.

use axum::Json;
use axum::extract::rejection::{JsonRejection, PathRejection};
use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::routing::{get, post};
use cutroom_core::Settings;
use cutroom_core::id::{mix_name, safe_segment};
use cutroom_suite::masks::{
    FollowDirection, FollowedSubject, MaskAbilities, MaskError, MaskFrame, MaskQuality, MaskSubject, MaskUse,
    check_followed, check_range, check_subjects,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use utoipa::{OpenApi, ToSchema};
use utoipa_axum::router::OpenApiRouter;

use crate::state::AppState;

#[derive(OpenApi)]
#[openapi(paths(mask_status, find_mask, follow_mask))]
struct MasksApi;

/// The routes, with their full `/api` paths.
pub fn router() -> OpenApiRouter<AppState> {
    OpenApiRouter::with_openapi(MasksApi::openapi())
        .route("/api/masks", get(mask_status))
        .route("/api/projects/{pid}/masks/find", post(find_mask))
        .route("/api/projects/{pid}/masks/follow", post(follow_mask))
}

/// Whether AI masks can be made now.
#[derive(Debug, Serialize, ToSchema)]
pub struct MaskStatus {
    /// They can.
    ready: bool,
    /// Why not, in a sentence.
    reason: Option<String>,
    /// What the mask service can do, when it is ready.
    abilities: Option<MaskAbilities>,
}

/// A frame of a video and what to find in it.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct FindMask {
    /// The video, an item of the project's media.
    media_id: String,
    /// The time in the file; the frame shown then is used, and the answer has that frame's own time.
    time_us: u64,
    /// The subjects to find, 1 to 4.
    #[schema(min_items = 1, max_items = 4)]
    subjects: Vec<MaskSubject>,
}

/// A clip and the subjects to follow through it.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct FollowMask {
    /// A video clip. Its file is followed, and the change gives it the mask.
    clip_id: String,
    /// The mix to change; the one open in the editor when absent.
    branch: Option<String>,
    /// Where in the file to start; where the clip does, with what its transitions show, when absent.
    start_us: Option<u64>,
    /// Where in the file to end, at most 60 seconds later; where the clip does when absent.
    end_us: Option<u64>,
    /// Which way to follow; both when absent.
    #[serde(default)]
    direction: FollowDirection,
    /// Quick or careful; careful when absent.
    #[serde(default)]
    quality: MaskQuality,
    /// The subjects to follow, 1 to 4, each with all its prompts. One mask covers them all.
    #[schema(min_items = 1, max_items = 4)]
    subjects: Vec<FollowedSubject>,
    /// What the mask is for; to cut the subject out when absent.
    #[serde(rename = "use", default)]
    used_for: MaskUse,
}

impl FollowMask {
    fn check(&self) -> Result<(), MaskError> {
        let bad = |why: &str| Err(MaskError::BadRequest(why.into()));
        if !safe_segment(&self.clip_id) {
            return bad("That is not a clip id.");
        }
        if self.branch.as_deref().is_some_and(|mix| !mix_name(mix)) {
            return bad("That is not the name of a mix.");
        }
        if let (Some(start), Some(end)) = (self.start_us, self.end_us) {
            check_range(start, end)?;
        }
        check_followed(&self.subjects)
    }
}

/// The answer of a route that starts a job.
#[derive(Debug, Serialize, ToSchema)]
pub struct FollowAccepted {
    /// The queued job, as `GET /api/jobs/{id}` shows it.
    job: Value,
}

/// Why there is no mask service to ask.
fn off(settings: &Settings) -> MaskError {
    match settings.masks_url {
        None => MaskError::NotConfigured,
        Some(_) => MaskError::Unavailable("AI masks are off: this version cannot use a mask service yet.".into()),
    }
}

fn project_id(path: Result<Path<String>, PathRejection>) -> Result<String, MaskError> {
    let Path(project) = path.map_err(|e| MaskError::BadRequest(e.body_text()))?;
    if safe_segment(&project) { Ok(project) } else { Err(MaskError::BadRequest("That is not a project id.".into())) }
}

fn body_of<T>(body: Result<Json<T>, JsonRejection>) -> Result<T, MaskError> {
    body.map(|Json(body)| body).map_err(|e| MaskError::BadRequest(e.body_text()))
}

/// Whether AI masks can be made now, with the reason when they cannot, and what the mask service can do.
#[utoipa::path(get, path = "/api/masks", tag = "masks", responses((status = 200, body = MaskStatus)))]
async fn mask_status(State(state): State<AppState>) -> Json<MaskStatus> {
    let reason = off(&state.settings.get()).to_string();
    Json(MaskStatus { ready: false, reason: Some(reason), abilities: None })
}

/// Finds subjects in one frame of a video and answers their masks at once. Changes nothing.
#[utoipa::path(post, path = "/api/projects/{pid}/masks/find", tag = "masks", params(("pid" = String, Path)),
    request_body = FindMask, responses((status = 200, body = MaskFrame), (status = 400),
        (status = 409, description = "AI masks are off; the message says why"),
        (status = 429, description = "The mask service is busy; see Retry-After")))]
async fn find_mask(
    State(state): State<AppState>,
    project: Result<Path<String>, PathRejection>,
    body: Result<Json<FindMask>, JsonRejection>,
) -> Result<Json<MaskFrame>, MaskError> {
    project_id(project)?;
    let request = body_of(body)?;
    if !safe_segment(&request.media_id) {
        return Err(MaskError::BadRequest("That is not a media id.".into()));
    }
    check_subjects(&request.subjects)?;
    Err(off(&state.settings.get()))
}

/// Follows subjects through a clip's part of its file, adds the mask to the project and proposes it on the clip as a
/// change to review; starts a job.
#[utoipa::path(post, path = "/api/projects/{pid}/masks/follow", tag = "masks", params(("pid" = String, Path)),
    request_body = FollowMask, responses((status = 202, body = FollowAccepted), (status = 400),
        (status = 409, description = "AI masks are off; the message says why"),
        (status = 429, description = "The job queue is full; see Retry-After")))]
async fn follow_mask(
    State(state): State<AppState>,
    project: Result<Path<String>, PathRejection>,
    body: Result<Json<FollowMask>, JsonRejection>,
) -> Result<(StatusCode, Json<FollowAccepted>), MaskError> {
    project_id(project)?;
    body_of(body)?.check()?;
    Err(off(&state.settings.get()))
}

#[cfg(test)]
mod tests;
