//! `POST /api/projects/{pid}/smooth-motion`: makes a slowed clip's motion smooth ([`cutroom_suite::smooth`]). The job
//! copies the part of the file the clip plays with pictures drawn in between, adds the copy to the project and proposes
//! the swap as a change to review.

use std::path::Path as FilePath;
use std::time::Duration;

use axum::Json;
use axum::extract::rejection::{JsonRejection, PathRejection};
use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::routing::post;
use cutroom_core::id::{mix_name, safe_segment};
use cutroom_core::{JobContext, JobFailure, JobKind, Jobs};
use cutroom_suite::smooth::{SlowClip, make};
use cutroom_suite::voice::VoiceError;
use cutroom_suite::voice::jobs::work_folder;
use reqwest::Method;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use utoipa::{OpenApi, ToSchema};
use utoipa_axum::router::OpenApiRouter;

use crate::speakers::{CALL, media_list, open};
use crate::state::AppState;

const KIND: &str = "smooth_motion";
/// A minute of 4K takes hours on a slow processor.
const JOB_TIMEOUT: Duration = Duration::from_secs(8 * 3600);

/// One copy at a time: each keeps a processor core busy.
pub fn register(jobs: &Jobs) {
    jobs.register(JobKind { name: KIND, concurrency: 1, timeout: JOB_TIMEOUT });
}

#[derive(OpenApi)]
#[openapi(paths(smooth))]
struct SmoothApi;

/// The route, with its full `/api` path.
pub fn router() -> OpenApiRouter<AppState> {
    OpenApiRouter::with_openapi(SmoothApi::openapi()).route("/api/projects/{pid}/smooth-motion", post(smooth))
}

/// Which clip to make smooth.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct SmoothMotion {
    /// A video clip that plays slower than its file.
    clip_id: String,
    /// The mix to change; the one open in the editor when absent.
    #[serde(skip_serializing_if = "Option::is_none")]
    branch: Option<String>,
}

/// The answer of a route that starts a job.
#[derive(Debug, Serialize, ToSchema)]
pub struct SmoothAccepted {
    /// The queued job, as `GET /api/jobs/{id}` shows it.
    job: Value,
}

/// Draws the pictures a slowed clip lacks, at most 60 seconds as it plays; starts a job.
#[utoipa::path(post, path = "/api/projects/{pid}/smooth-motion", tag = "jobs", params(("pid" = String, Path)),
    request_body = SmoothMotion, responses((status = 202, body = SmoothAccepted), (status = 400),
        (status = 429, description = "The job queue is full; see Retry-After")))]
async fn smooth(
    State(state): State<AppState>,
    project: Result<Path<String>, PathRejection>,
    body: Result<Json<SmoothMotion>, JsonRejection>,
) -> Result<(StatusCode, Json<SmoothAccepted>), VoiceError> {
    let bad = |why: String| VoiceError::BadRequest(why);
    let Path(project) = project.map_err(|e| bad(e.body_text()))?;
    let Json(request) = body.map_err(|e| bad(e.body_text()))?;
    if !safe_segment(&project) || !safe_segment(&request.clip_id) {
        return Err(bad("That is not a usable id.".into()));
    }
    if request.branch.as_deref().is_some_and(|mix| !mix_name(mix)) {
        return Err(bad("That is not the name of a mix.".into()));
    }
    let input = serde_json::to_value(&request).map_err(|e| VoiceError::Internal(e.to_string()))?;
    let (worker, of) = (state.clone(), Some(project.clone()));
    let queued = state.jobs.submit(KIND, of, input, move |ctx| run(worker, project, request, ctx)).await;
    Ok((StatusCode::ACCEPTED, Json(SmoothAccepted { job: super::voice::shown(queued)? })))
}

/// Pictures a second of the project.
async fn project_fps(state: &AppState, project: &str) -> Result<f64, JobFailure> {
    let path = format!("/projects/{project}?view=header");
    let answer: Value = state.engine_client.call(Method::GET, &path, None, CALL).await?;
    let fps = answer["project"]["settings"]["fps"].as_f64().filter(|fps| *fps > 0.0);
    fps.ok_or_else(|| JobFailure::new("The project's frame rate could not be read."))
}

async fn run(state: AppState, project: String, request: SmoothMotion, ctx: JobContext) -> Result<Value, JobFailure> {
    let editor = super::voice::editor(&state)?;
    let mix = request.branch.as_deref();
    let clip = SlowClip::find(&editor.timeline(&project, mix).await?, &request.clip_id)?;
    let media = editor.media(&project, &clip.media_id).await?;
    let copy = clip.copy(&media, project_fps(&state, &project).await?)?;
    let listed = media_list(&state, &project).await?;
    let source = listed.iter().find(|m| m.id == clip.media_id);
    let source = source.ok_or_else(|| JobFailure::new("The clip's file is not in the project."))?;
    let opened = open(&state, &project, source).await.map_err(|_| JobFailure::new("The clip's file is not there."))?;

    let work = work_folder(&state.config.data_dir).await?;
    let out = work.path().join("smooth.mov");
    let progress = ctx.progress.clone();
    let report = move |fraction: f64, step: &str| progress.set(0.9 * fraction, Some(step.to_owned()));
    make(&state.config.ffmpeg, &opened.file, &out, copy, opened.heard, &report, &ctx.cancel).await?;

    ctx.progress.set(0.92, "Adding the new file".to_owned());
    let stem = FilePath::new(&media.name).file_stem().and_then(|s| s.to_str()).unwrap_or("clip");
    let added = async {
        let id = editor.upload_as("video", &project, &out, &format!("{stem} (smooth).mov")).await?;
        editor.wait_ready(&project, &id, &ctx.cancel).await.map(|_| id)
    };
    let media_id = tokio::select! {
        () = ctx.cancel.cancelled() => return Err(VoiceError::Cancelled.into()),
        added = added => added?,
    };
    // Read again: the edit may have changed while the copy was made.
    let now = SlowClip::find(&editor.timeline(&project, mix).await?, &request.clip_id);
    let now = now
        .ok()
        .filter(|now| now.same_source(&clip))
        .ok_or_else(|| JobFailure::new("The clip changed in the meantime. The smooth copy is in the media bin."))?;
    if ctx.cancel.is_cancelled() {
        return Err(VoiceError::Cancelled.into());
    }
    let ops = [now.swap(&copy, &media_id)];
    let change = editor.propose(&project, mix, &ops, &format!("Smooth the slow motion of {}", media.name)).await?;
    Ok(json!({ "media_id": media_id, "change_id": change }))
}

#[cfg(test)]
#[cfg(unix)]
mod tests;
