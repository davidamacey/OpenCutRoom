//! The job behind `POST /api/projects/{pid}/masks/follow`: has the subjects followed through the clip's part of its
//! file, adds the mask video to the project's **Masks** folder and proposes it on the clip as a change to review.

use std::path::Path;
use std::time::Duration;

use cutroom_core::id::safe_segment;
use cutroom_core::{JobContext, JobFailure, JobKind};
use cutroom_suite::masks::{FollowedClip, MaskAbilities, MaskError, MaskService, Matte, MatteJob, make_matte};
use cutroom_suite::voice::ProjectEngine;
use reqwest::Method;
use serde_json::{Value, json};
use tokio_util::sync::CancellationToken;

use super::{FollowMask, video_of};
use crate::speakers::{CALL, media_list};
use crate::state::AppState;

/// The job kind.
const KIND: &str = "mask_follow";
/// A minute of video on a slow card, with waits for a busy service.
const JOB_TIMEOUT: Duration = Duration::from_secs(4 * 3600);
/// The media bin's folder for mask videos.
const FOLDER: &str = "Masks";

/// One follow at a time: a mask service has one card.
pub(super) const JOB: JobKind = JobKind { name: KIND, concurrency: 1, timeout: JOB_TIMEOUT };

/// What one follow works with.
pub(super) struct Follow {
    pub(super) state: AppState,
    pub(super) project: String,
    pub(super) request: FollowMask,
    pub(super) service: MaskService,
    pub(super) abilities: MaskAbilities,
}

/// Adds the mask video to the project, or finds it there from the same asking before; answers its media id.
async fn add(
    state: &AppState,
    editor: &ProjectEngine,
    project: &str,
    name: &str,
    matte: &Matte,
    cancel: &CancellationToken,
) -> Result<String, JobFailure> {
    if let Some(id) = matte.media_in(project).await {
        let listed = media_list(state, project).await?;
        if listed.iter().any(|media| media.id == id && media.is_there()) {
            return Ok(id);
        }
    }
    let stem = Path::new(name).file_stem().and_then(|s| s.to_str()).unwrap_or("clip");
    let uploaded = async {
        let id = editor.upload_as("video", project, &matte.file, &format!("{stem} (mask).mov")).await?;
        editor.wait_ready(project, &id, cancel).await.map(|_| id)
    };
    let id = tokio::select! {
        () = cancel.cancelled() => return Err(MaskError::Cancelled.into()),
        uploaded = uploaded => uploaded?,
    };
    if safe_segment(&id) {
        let path = format!("/projects/{project}/media/{id}/organize");
        let to = json!({ "action": "move", "folder": FOLDER });
        // The mask works from any folder.
        if let Err(error) = state.engine_client.call::<Value>(Method::POST, &path, Some(&to), CALL).await {
            tracing::warn!(%error, "the mask video was not moved to its folder");
        }
    }
    matte.remember(project, &id).await?;
    Ok(id)
}

impl Follow {
    pub(super) async fn run(self, ctx: JobContext) -> Result<Value, JobFailure> {
        let Self { state, project, request, service, abilities } = self;
        let editor = crate::wire::voice::editor(&state)?;
        let mix = request.branch.as_deref();
        let clip = FollowedClip::find(&editor.timeline(&project, mix).await?, &request.clip_id)?;
        let media = editor.media(&project, clip.media_id()).await?;
        let video = video_of(&state, &project, clip.media_id()).await?;
        let (from, to) = clip.span_us(media.duration);

        let progress = ctx.progress.clone();
        let report = move |fraction: f64, step: &str| progress.set(0.9 * fraction, Some(step.to_owned()));
        let job = MatteJob {
            provider: &service,
            abilities: &abilities,
            ffmpeg: &state.config.ffmpeg,
            data_dir: &state.config.data_dir,
            source: &video.file,
            source_key: &video.file_key,
            span_us: (request.start_us.unwrap_or(from), request.end_us.unwrap_or(to)),
            direction: request.direction,
            quality: request.quality,
            subjects: &request.subjects,
        };
        let matte = make_matte(&job, &report, &ctx.cancel).await?;

        ctx.progress.set(0.92, "Adding the mask to the project".to_owned());
        let media_id = add(&state, &editor, &project, &media.name, &matte, &ctx.cancel).await?;
        // Read again: the edit may have changed while the subject was followed.
        let now = FollowedClip::find(&editor.timeline(&project, mix).await?, &request.clip_id);
        let now = now
            .ok()
            .filter(|now| now.media_id() == clip.media_id())
            .ok_or_else(|| JobFailure::new("The clip changed in the meantime. The mask video is in the media bin."))?;
        if ctx.cancel.is_cancelled() {
            return Err(MaskError::Cancelled.into());
        }
        let ops = [now.give(&media_id, matte.start_us, request.used_for)];
        let change = editor.propose(&project, mix, &ops, &format!("Mask the subject of {}", media.name)).await?;
        Ok(json!({ "media_id": media_id, "change_id": change, "start_us": matte.start_us, "frames": matte.frames }))
    }
}
