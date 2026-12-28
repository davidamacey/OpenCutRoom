//! The voice routes of cutroom's API. Handlers check the request and queue a job, or read the voices.
//!
//! | Route | What |
//! |---|---|
//! | `GET /api/voice/capabilities` | which of clean, separate and narrate can run |
//! | `GET /api/voice/voices?cursor=&limit=` | voices |
//! | `POST /api/voice/previews` | job: speak a short text |
//! | `GET /api/voice/previews/{id}` | the preview's audio |
//! | `POST /api/projects/{pid}/audio/clean` | job |
//! | `POST /api/projects/{pid}/audio/separate` | job |
//! | `POST /api/projects/{pid}/audio/narrate` | job |

use std::future::Future;

use axum::Json;
use axum::extract::rejection::{JsonRejection, QueryRejection};
use axum::extract::{Path, Query, State};
use axum::http::{StatusCode, header};
use axum::response::IntoResponse;
use axum::routing::{get, post};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use utoipa::{IntoParams, OpenApi, ToSchema};
use utoipa_axum::router::OpenApiRouter;
use uuid::Uuid;

use super::jobs::{Words, preview_path};
use super::provider::{AudioProvider, Capabilities, SuiteAudio, Voice};
use super::{Keep, VoiceConfig, VoiceError, VoiceJob};
use crate::audio::Preset;

const DEFAULT_LIMIT: usize = 50;
const MAX_LIMIT: usize = 200;

/// What the voice routes need from the server.
pub trait VoiceState: Clone + Send + Sync + 'static {
    /// The settings as they are now.
    fn voice_config(&self) -> impl Future<Output = Result<VoiceConfig, VoiceError>> + Send;

    /// Queue [`super::run_voice_job`] as a durable job of kind [`VoiceJob::kind`] with the job as its input, and
    /// return the job as the API shows it.
    fn submit_voice_job(&self, job: VoiceJob) -> impl Future<Output = Result<Value, VoiceError>> + Send;
}

/// The `OpenAPI` paths and schemas of these routes.
#[derive(OpenApi)]
#[openapi(paths(capabilities, voices, preview, preview_audio, clean, separate, narrate))]
struct VoiceApi;

/// The voice routes, with their full `/api` paths, ready to merge into the server's router.
pub fn router<S: VoiceState>() -> OpenApiRouter<S> {
    OpenApiRouter::with_openapi(VoiceApi::openapi())
        .route("/api/voice/capabilities", get(capabilities::<S>))
        .route("/api/voice/voices", get(voices::<S>))
        .route("/api/voice/previews", post(preview::<S>))
        .route("/api/voice/previews/{id}", get(preview_audio::<S>))
        .route("/api/projects/{pid}/audio/clean", post(clean::<S>))
        .route("/api/projects/{pid}/audio/separate", post(separate::<S>))
        .route("/api/projects/{pid}/audio/narrate", post(narrate::<S>))
}

/// One page of a list.
#[derive(Debug, Serialize, ToSchema)]
pub struct VoicePage {
    /// The voices.
    pub items: Vec<Voice>,
    /// Send back as `cursor` for the next page.
    pub next_cursor: Option<String>,
}

/// The query of `GET /api/voice/voices`.
#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
struct PageQuery {
    /// From the previous page's `next_cursor`.
    cursor: Option<String>,
    /// 1–200, default 50.
    limit: Option<usize>,
}

/// The answer of a route that starts a voice job.
#[derive(Debug, Serialize, ToSchema)]
pub struct VoiceAccepted {
    /// The queued job, as `GET /api/jobs/{id}` shows it.
    pub job: Value,
}

/// The voices after `cursor` (`model|voice`) in a list sorted by model and voice.
fn page(voices: Vec<Voice>, cursor: Option<&str>, limit: usize) -> Result<VoicePage, VoiceError> {
    let after = match cursor {
        Some(c) => Some(c.split_once('|').ok_or_else(|| VoiceError::BadRequest("That cursor is not valid.".into()))?),
        None => None,
    };
    let mut items: Vec<Voice> = voices
        .into_iter()
        .filter(|v| after.is_none_or(|key| (v.model.as_str(), v.id.as_str()) > key))
        .take(limit + 1)
        .collect();
    let more = items.len() > limit;
    items.truncate(limit);
    let next_cursor = items.last().filter(|_| more).map(|v| format!("{}|{}", v.model, v.id));
    Ok(VoicePage { items, next_cursor })
}

/// Which of clean, separate and narrate can run now, and why not.
#[utoipa::path(get, path = "/api/voice/capabilities", tag = "voice",
    responses((status = 200, body = Capabilities), (status = 502)))]
async fn capabilities<S: VoiceState>(State(state): State<S>) -> Result<Json<Capabilities>, VoiceError> {
    let provider = SuiteAudio::new(&state.voice_config().await?)?;
    Ok(Json(provider.capabilities().await))
}

/// One page of the voices that can speak now, by model and voice.
#[utoipa::path(get, path = "/api/voice/voices", tag = "voice", params(PageQuery),
    responses((status = 200, body = VoicePage), (status = 400), (status = 409), (status = 502)))]
async fn voices<S: VoiceState>(
    State(state): State<S>,
    query: Result<Query<PageQuery>, QueryRejection>,
) -> Result<Json<VoicePage>, VoiceError> {
    let Query(query) = query.map_err(|e| VoiceError::BadRequest(e.body_text()))?;
    let limit = query.limit.unwrap_or(DEFAULT_LIMIT).clamp(1, MAX_LIMIT);
    let voices = SuiteAudio::new(&state.voice_config().await?)?.voices().await?;
    Ok(Json(page(voices, query.cursor.as_deref(), limit)?))
}

type Body<T> = Result<Json<T>, JsonRejection>;

fn body<T>(parsed: Body<T>) -> Result<T, VoiceError> {
    parsed.map(|Json(b)| b).map_err(|e| VoiceError::BadRequest(e.body_text()))
}

type Accepted = Result<(StatusCode, Json<VoiceAccepted>), VoiceError>;

async fn submit<S: VoiceState>(state: &S, job: VoiceJob) -> Accepted {
    job.validate()?;
    let job = state.submit_voice_job(job).await?;
    Ok((StatusCode::ACCEPTED, Json(VoiceAccepted { job })))
}

/// Speaks a short text to hear a voice; starts a job.
#[utoipa::path(post, path = "/api/voice/previews", tag = "voice", request_body = Words,
    responses((status = 202, body = VoiceAccepted), (status = 400), (status = 409),
        (status = 429, description = "The job queue is full; see Retry-After")))]
async fn preview<S: VoiceState>(State(state): State<S>, parsed: Body<Words>) -> Accepted {
    submit(&state, VoiceJob::Preview { words: body(parsed)? }).await
}

/// A preview's audio.
#[utoipa::path(get, path = "/api/voice/previews/{id}", tag = "voice", params(("id" = Uuid, Path)),
    responses((status = 200, body = Vec<u8>, content_type = "audio/wav"), (status = 404)))]
async fn preview_audio<S: VoiceState>(
    State(state): State<S>,
    Path(id): Path<String>,
) -> Result<impl IntoResponse, VoiceError> {
    let gone = || VoiceError::NotFound("That preview is gone. Play it again.".into());
    let id = Uuid::parse_str(&id).map_err(|_| gone())?;
    let bytes = tokio::fs::read(preview_path(&state.voice_config().await?, id)).await.map_err(|_| gone())?;
    let headers = [
        (header::CONTENT_TYPE, "audio/wav"),
        (header::CACHE_CONTROL, "private, max-age=3600"),
        (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
    ];
    Ok((headers, bytes))
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
struct CleanBody {
    /// The clip.
    clip_id: String,
    /// 0 to 1; all of it when absent.
    strength: Option<f32>,
    /// The mix to change; the one open in the editor when absent.
    branch: Option<String>,
}

/// Takes the noise out of a clip's sound; starts a job.
#[utoipa::path(post, path = "/api/projects/{pid}/audio/clean", tag = "voice", params(("pid" = String, Path)),
    request_body = CleanBody, responses((status = 202, body = VoiceAccepted), (status = 400), (status = 409),
        (status = 429, description = "The job queue is full; see Retry-After")))]
async fn clean<S: VoiceState>(
    State(state): State<S>,
    Path(project_id): Path<String>,
    parsed: Body<CleanBody>,
) -> Accepted {
    let CleanBody { clip_id, strength, branch } = body(parsed)?;
    submit(&state, VoiceJob::Clean { project_id, clip_id, strength, branch }).await
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
struct SeparateBody {
    /// The clip.
    clip_id: String,
    /// The sound, in English.
    prompt: String,
    /// Which part replaces the clip's sound.
    #[serde(default)]
    keep: Keep,
    /// How much work to put in; the engine's default when absent.
    preset: Option<Preset>,
    /// The `seed` of an earlier separation's result, to repeat that run; a new one is drawn when absent. Text, as a
    /// 64-bit number.
    seed: Option<String>,
    /// The mix to change; the one open in the editor when absent.
    branch: Option<String>,
}

fn seed(text: Option<String>) -> Result<Option<u64>, VoiceError> {
    text.map(|text| text.parse().map_err(|_| VoiceError::BadRequest("That is not a seed.".into()))).transpose()
}

/// Keeps or takes out one described sound of a clip; starts a job.
#[utoipa::path(post, path = "/api/projects/{pid}/audio/separate", tag = "voice", params(("pid" = String, Path)),
    request_body = SeparateBody, responses((status = 202, body = VoiceAccepted), (status = 400), (status = 409),
        (status = 429, description = "The job queue is full; see Retry-After")))]
async fn separate<S: VoiceState>(
    State(state): State<S>,
    Path(project_id): Path<String>,
    parsed: Body<SeparateBody>,
) -> Accepted {
    let SeparateBody { clip_id, prompt, keep, preset, seed: text, branch } = body(parsed)?;
    let seed = seed(text)?;
    submit(&state, VoiceJob::Separate { project_id, clip_id, prompt, keep, preset, seed, branch }).await
}

#[derive(Debug, Deserialize, ToSchema)]
struct NarrateBody {
    #[serde(flatten)]
    words: Words,
    /// Timeline seconds where it starts.
    at: f64,
    /// The mix to change; the one open in the editor when absent.
    branch: Option<String>,
}

/// Speaks a text onto the timeline; starts a job.
#[utoipa::path(post, path = "/api/projects/{pid}/audio/narrate", tag = "voice", params(("pid" = String, Path)),
    request_body = NarrateBody, responses((status = 202, body = VoiceAccepted), (status = 400), (status = 409),
        (status = 429, description = "The job queue is full; see Retry-After")))]
async fn narrate<S: VoiceState>(
    State(state): State<S>,
    Path(project_id): Path<String>,
    parsed: Body<NarrateBody>,
) -> Accepted {
    let NarrateBody { words, at, branch } = body(parsed)?;
    submit(&state, VoiceJob::Narrate { project_id, words, at, branch }).await
}

#[cfg(test)]
mod tests {
    use super::*;

    fn voice(model: &str, id: &str) -> Voice {
        Voice {
            model: model.into(),
            model_name: model.into(),
            id: id.into(),
            name: id.into(),
            language: None,
            saved: false,
            max_chars: 10,
            licence: None,
        }
    }

    #[test]
    fn a_seed_is_a_64_bit_number_as_text() {
        assert_eq!(seed(None).unwrap(), None);
        assert_eq!(seed(Some("18446744073709551615".into())).unwrap(), Some(u64::MAX));
        for bad in ["", "-1", "18446744073709551616", "seven"] {
            assert!(seed(Some(bad.into())).is_err(), "{bad}");
        }
    }

    #[test]
    fn voices_page_by_model_and_voice() {
        let all = vec![voice("a", "1"), voice("a", "2"), voice("b", "1")];
        let first = page(all.clone(), None, 2).unwrap();
        assert_eq!(first.items.len(), 2);
        assert_eq!(first.next_cursor.as_deref(), Some("a|2"));
        let second = page(all.clone(), first.next_cursor.as_deref(), 2).unwrap();
        assert_eq!(second.items, vec![voice("b", "1")]);
        assert_eq!(second.next_cursor, None);
        assert!(page(all, Some("nonsense"), 2).is_err());
    }
}
