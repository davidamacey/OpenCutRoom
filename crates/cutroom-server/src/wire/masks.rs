//! AI masks ([`cutroom_suite::masks`]): what the mask service can do, finding a subject in one frame, and following it
//! through a clip. The service is the one at the address in the settings; without one the feature is off.

mod follow;

use axum::Json;
use axum::extract::rejection::{JsonRejection, PathRejection};
use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::routing::{get, post};
use cutroom_core::Jobs;
use cutroom_core::id::{mix_name, safe_segment};
use cutroom_suite::masks::{
    FollowDirection, FollowedSubject, MaskAbilities, MaskError, MaskFrame, MaskProvider, MaskQuality, MaskService,
    MaskSubject, MaskUse, check_marks, check_range, check_subjects, find_in_file,
};
use cutroom_suite::voice::VoiceError;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use tokio::sync::Semaphore;
use tokio_util::sync::CancellationToken;
use utoipa::{OpenApi, ToSchema};
use utoipa_axum::router::OpenApiRouter;

use crate::speakers::{Opened, media_list, open};
use crate::state::AppState;

/// Finds that run at once: each decodes a frame.
static FINDS: Semaphore = Semaphore::const_new(4);

/// Registers the follow job.
pub fn register(jobs: &Jobs) {
    jobs.register(follow::JOB);
}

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
    /// What the mask service can do, when it answers.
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
    /// The subjects to follow, 1 to 4, each with all its prompts in time order. One mask covers them all. Prompts on one
    /// frame of the file are taken together.
    #[schema(min_items = 1, max_items = 4)]
    subjects: Vec<FollowedSubject>,
    /// What the mask is for; to cut the subject out when absent. A mask the clip has keeps how its edge was set.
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
        check_marks(&self.subjects)
    }
}

/// The answer of a route that starts a job.
#[derive(Debug, Serialize, ToSchema)]
pub struct FollowAccepted {
    /// The queued job, as `GET /api/jobs/{id}` shows it.
    job: Value,
}

/// The mask service of the settings in effect.
fn service(state: &AppState) -> Result<MaskService, MaskError> {
    MaskService::new(state.settings.get().masks_url.as_deref().ok_or(MaskError::NotConfigured)?)
}

fn project_id(path: Result<Path<String>, PathRejection>) -> Result<String, MaskError> {
    let Path(project) = path.map_err(|e| MaskError::BadRequest(e.body_text()))?;
    if safe_segment(&project) { Ok(project) } else { Err(MaskError::BadRequest("That is not a project id.".into())) }
}

fn body_of<T>(body: Result<Json<T>, JsonRejection>) -> Result<T, MaskError> {
    body.map(|Json(body)| body).map_err(|e| MaskError::BadRequest(e.body_text()))
}

/// A video of the project as it is on disk now.
async fn video_of(state: &AppState, project: &str, media: &str) -> Result<Opened, MaskError> {
    let listed = media_list(state, project).await.map_err(|e| MaskError::Engine(e.to_string()))?;
    let gone = || MaskError::NotFound("That file is not in the project.".into());
    let found = listed.iter().find(|m| m.id == media && m.is_there()).ok_or_else(gone)?;
    if !found.is_video() {
        return Err(MaskError::BadRequest("Pick a video.".into()));
    }
    open(state, project, found).await.map_err(|_| gone())
}

/// Whether AI masks can be made now, with the reason when they cannot, and what the mask service can do.
#[utoipa::path(get, path = "/api/masks", tag = "masks", responses((status = 200, body = MaskStatus)))]
async fn mask_status(State(state): State<AppState>) -> Json<MaskStatus> {
    let asked = match service(&state) {
        Ok(service) => service.abilities().await,
        Err(error) => Err(error),
    };
    Json(match asked {
        Ok(abilities) => {
            let ready = abilities.find || abilities.follow;
            let reason = (!ready).then(|| "AI masks are off: the mask service cannot make them now.".to_owned());
            MaskStatus { ready, reason, abilities: Some(abilities) }
        }
        Err(error) => {
            tracing::debug!(?error, "no mask service to ask");
            MaskStatus { ready: false, reason: Some(error.to_string()), abilities: None }
        }
    })
}

/// Finds subjects in one frame of a video and answers their masks at once. Changes nothing.
#[utoipa::path(post, path = "/api/projects/{pid}/masks/find", tag = "masks", params(("pid" = String, Path)),
    request_body = FindMask, responses((status = 200, body = MaskFrame), (status = 400), (status = 404),
        (status = 409, description = "AI masks are off; the message says why"),
        (status = 429, description = "The mask service is busy; see Retry-After"),
        (status = 502, description = "The mask service did not answer, or not as agreed")))]
async fn find_mask(
    State(state): State<AppState>,
    project: Result<Path<String>, PathRejection>,
    body: Result<Json<FindMask>, JsonRejection>,
) -> Result<Json<MaskFrame>, MaskError> {
    let project = project_id(project)?;
    let request = body_of(body)?;
    if !safe_segment(&request.media_id) {
        return Err(MaskError::BadRequest("That is not a media id.".into()));
    }
    check_subjects(&request.subjects)?;
    let service = service(&state)?;
    let _turn = FINDS.try_acquire().map_err(|_| MaskError::Busy { retry_after_s: 2 })?;
    let video = video_of(&state, &project, &request.media_id).await?;
    // A page that gives up drops this handler, which ends the work.
    let cancel = CancellationToken::new();
    let ffmpeg = &state.config.ffmpeg;
    let found = find_in_file(&service, ffmpeg, &video.file, request.time_us, &request.subjects, &cancel).await?;
    Ok(Json(found))
}

/// Follows subjects through a clip's part of its file, adds the mask to the project and proposes it on the clip as a
/// change to review; starts a job.
#[utoipa::path(post, path = "/api/projects/{pid}/masks/follow", tag = "masks", params(("pid" = String, Path)),
    request_body = FollowMask, responses((status = 202, body = FollowAccepted), (status = 400),
        (status = 409, description = "AI masks are off, or the service cannot do this; the message says why"),
        (status = 429, description = "The job queue is full; see Retry-After"),
        (status = 502, description = "The mask service did not answer, or not as agreed")))]
async fn follow_mask(
    State(state): State<AppState>,
    project: Result<Path<String>, PathRejection>,
    body: Result<Json<FollowMask>, JsonRejection>,
) -> Result<(StatusCode, Json<FollowAccepted>), MaskError> {
    let project = project_id(project)?;
    let request = body_of(body)?;
    request.check()?;
    let service = service(&state)?;
    let abilities = service.abilities().await?;
    let prompts = request.subjects.iter().flat_map(|s| &s.prompts).map(|p| &p.prompt);
    abilities.allows(request.subjects.len(), prompts, request.quality)?;
    let input = serde_json::to_value(&request).map_err(|e| MaskError::Internal(e.to_string()))?;
    let jobs = state.jobs.clone();
    let of = Some(project.clone());
    let follow = follow::Follow { state, project, request, service, abilities };
    let queued = jobs.submit(follow::JOB.name, of, input, move |ctx| follow.run(ctx)).await;
    let job = super::voice::shown(queued).map_err(|error| match error {
        VoiceError::Busy(why) => MaskError::QueueFull(why),
        other => MaskError::Internal(other.to_string()),
    })?;
    Ok((StatusCode::ACCEPTED, Json(FollowAccepted { job })))
}

#[cfg(test)]
#[cfg(unix)]
mod tests;
