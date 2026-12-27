//! `POST /api/projects/{pid}/audio/fit`: fits a song to a length on its bars ([`cutroom_engine::music_fit`]). The job
//! reads the bars from the engine and proposes the cut as a change to review.

use std::time::Duration;

use axum::Json;
use axum::extract::rejection::{JsonRejection, PathRejection};
use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::routing::post;
use cutroom_core::id::{mix_name, safe_segment};
use cutroom_core::{JobContext, JobFailure, JobKind, Jobs};
use cutroom_engine::music_fit::{Place, Song, picture_end};
use cutroom_suite::voice::{ProjectEngine, VoiceError};
use reqwest::Method;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use utoipa::{OpenApi, ToSchema};
use utoipa_axum::router::OpenApiRouter;
use uuid::Uuid;

use crate::state::AppState;

const KIND: &str = "music_fit";
/// The engine decodes the whole song, at most twenty minutes of it.
const READING: Duration = Duration::from_secs(5 * 60);
/// The longest length or position, seconds.
const DAY_S: f64 = 86_400.0;

/// One song at a time.
pub fn register(jobs: &Jobs) {
    jobs.register(JobKind { name: KIND, concurrency: 1, timeout: Duration::from_secs(10 * 60) });
}

#[derive(OpenApi)]
#[openapi(paths(fit))]
struct FitApi;

/// The route, with its full `/api` path.
pub fn router() -> OpenApiRouter<AppState> {
    OpenApiRouter::with_openapi(FitApi::openapi()).route("/api/projects/{pid}/audio/fit", post(fit))
}

/// Which song to fit, and to what length.
#[derive(Debug, Clone, Default, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct FitMusic {
    /// The song's clip, on a sound track. Give this or `media_id`.
    #[serde(skip_serializing_if = "Option::is_none")]
    clip_id: Option<String>,
    /// A song in the project that is not on the timeline: it goes on the Music track.
    #[serde(skip_serializing_if = "Option::is_none")]
    media_id: Option<String>,
    /// Where a song named by `media_id` starts, in timeline seconds; 0 when absent.
    #[serde(skip_serializing_if = "Option::is_none")]
    at: Option<f64>,
    /// How long the song is to play, in seconds; to the end of the picture when absent.
    #[serde(skip_serializing_if = "Option::is_none")]
    target_s: Option<f64>,
    /// The mix to change; the one open in the editor when absent.
    #[serde(skip_serializing_if = "Option::is_none")]
    branch: Option<String>,
}

impl FitMusic {
    fn validate(&self) -> Result<(), VoiceError> {
        let bad = |why: &str| Err(VoiceError::BadRequest(why.into()));
        match (&self.clip_id, &self.media_id) {
            (Some(id), None) | (None, Some(id)) if safe_segment(id) => {}
            _ => return bad("Give the song's clip_id or its media_id."),
        }
        if self.at.is_some_and(|at| self.media_id.is_none() || !(0.0..=DAY_S).contains(&at)) {
            return bad("`at` is where a song given by media_id starts, in seconds.");
        }
        if self.target_s.is_some_and(|target| !(target > 0.0 && target <= DAY_S)) {
            return bad("target_s is the wanted length in seconds, above 0.");
        }
        if self.branch.as_deref().is_some_and(|mix| !mix_name(mix)) {
            return bad("That is not the name of a mix.");
        }
        Ok(())
    }

    fn place(&self, timeline: &Value) -> Result<Place, JobFailure> {
        match (&self.clip_id, &self.media_id) {
            (Some(clip), _) => Ok(Place::of_clip(timeline, clip)?),
            (None, Some(media)) => Ok(Place::new(media, self.at.unwrap_or(0.0))),
            (None, None) => Err(JobFailure::new("Pick a song.")),
        }
    }
}

/// The answer of a route that starts a job.
#[derive(Debug, Serialize, ToSchema)]
pub struct FitAccepted {
    /// The queued job, as `GET /api/jobs/{id}` shows it.
    job: Value,
}

/// Cuts whole bars out of a song so that it lasts as long as the video, or as asked; starts a job.
#[utoipa::path(post, path = "/api/projects/{pid}/audio/fit", tag = "voice", params(("pid" = String, Path)),
    request_body = FitMusic, responses((status = 202, body = FitAccepted), (status = 400),
        (status = 429, description = "The job queue is full; see Retry-After")))]
async fn fit(
    State(state): State<AppState>,
    project: Result<Path<String>, PathRejection>,
    body: Result<Json<FitMusic>, JsonRejection>,
) -> Result<(StatusCode, Json<FitAccepted>), VoiceError> {
    let Path(project) = project.map_err(|e| VoiceError::BadRequest(e.body_text()))?;
    if !safe_segment(&project) {
        return Err(VoiceError::BadRequest("That is not a project id.".into()));
    }
    let Json(request) = body.map_err(|e| VoiceError::BadRequest(e.body_text()))?;
    request.validate()?;
    let input = serde_json::to_value(&request).map_err(|e| VoiceError::Internal(e.to_string()))?;
    let (worker, of) = (state.clone(), Some(project.clone()));
    let queued = state.jobs.submit(KIND, of, input, move |ctx| run(worker, project, request, ctx)).await;
    Ok((StatusCode::ACCEPTED, Json(FitAccepted { job: super::voice::shown(queued)? })))
}

async fn run(state: AppState, project: String, request: FitMusic, ctx: JobContext) -> Result<Value, JobFailure> {
    tokio::select! {
        () = ctx.cancel.cancelled() => Err(JobFailure::new("Cancelled.")),
        done = propose(&state, &project, &request, &ctx) => done,
    }
}

async fn propose(state: &AppState, project: &str, request: &FitMusic, ctx: &JobContext) -> Result<Value, JobFailure> {
    let editor = super::voice::editor(state)?;
    let mix = request.branch.as_deref();
    let song = async |editor: &ProjectEngine| -> Result<(Value, Place), JobFailure> {
        let timeline = editor.timeline(project, mix).await?;
        let place = request.place(&timeline)?;
        Ok((timeline, place))
    };
    let (_, place) = song(&editor).await?;
    let media = editor.media(project, &place.media_id).await?;
    if !media.has_sound() {
        return Err(JobFailure::new("This file has no sound."));
    }
    ctx.progress.set(0.1, "Finding the bars".to_owned());
    let path = format!("/projects/{project}/media/{}/music-beats", place.media_id);
    let reading: Song = state.engine_client.call(Method::GET, &path, None, READING).await?;
    ctx.progress.set(0.8, "Cutting the song".to_owned());

    // Read again: the edit may have changed while the song was measured.
    let (timeline, now) = song(&editor).await?;
    if now.media_id != place.media_id {
        return Err(JobFailure::new("The clip changed in the meantime. Try again."));
    }
    let target = request.target_s.unwrap_or_else(|| picture_end(&timeline) - now.at);
    if target <= 0.0 {
        return Err(JobFailure::new("There is no picture after the start of the song to fit it to. Give a length."));
    }
    let fit = reading.fit(now.source_in, target)?;
    let ops = now.ops(&timeline, &fit, || Uuid::new_v4().to_string())?;
    let length = fit.length();
    let change = editor.propose(project, mix, &ops, &format!("Fit {} to {length:.1} s", media.name)).await?;
    let joins: Vec<f64> = fit.joins().iter().map(|join| now.at + join).collect();
    Ok(json!({
        "media_id": now.media_id, "change_id": change, "length_s": length, "target_s": target, "joins_s": joins,
    }))
}

#[cfg(test)]
mod tests;
