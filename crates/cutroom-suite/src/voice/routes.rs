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

use axum::extract::rejection::{JsonRejection, QueryRejection};
use axum::extract::{Path, Query, State};
use axum::http::{StatusCode, header};
use axum::response::IntoResponse;
use axum::routing::{get, post};
use axum::{Json, Router};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use uuid::Uuid;

use super::jobs::{Words, preview_path};
use super::provider::{AudioProvider, Capabilities, SuiteAudio, Voice};
use super::{Keep, VoiceConfig, VoiceError, VoiceJob};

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

/// The voice routes, with their full `/api` paths, ready to merge into the server's router.
pub fn router<S: VoiceState>() -> Router<S> {
    Router::new()
        .route("/api/voice/capabilities", get(capabilities::<S>))
        .route("/api/voice/voices", get(voices::<S>))
        .route("/api/voice/previews", post(preview::<S>))
        .route("/api/voice/previews/{id}", get(preview_audio::<S>))
        .route("/api/projects/{pid}/audio/clean", post(clean::<S>))
        .route("/api/projects/{pid}/audio/separate", post(separate::<S>))
        .route("/api/projects/{pid}/audio/narrate", post(narrate::<S>))
}

/// One page of a list.
#[derive(Debug, Serialize)]
pub struct VoicePage {
    /// The voices.
    pub items: Vec<Voice>,
    /// Send back as `cursor` for the next page.
    pub next_cursor: Option<String>,
}

#[derive(Debug, Deserialize)]
struct PageQuery {
    cursor: Option<String>,
    limit: Option<usize>,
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

async fn capabilities<S: VoiceState>(State(state): State<S>) -> Result<Json<Capabilities>, VoiceError> {
    let provider = SuiteAudio::new(&state.voice_config().await?)?;
    Ok(Json(provider.capabilities().await))
}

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

async fn submit<S: VoiceState>(state: &S, job: VoiceJob) -> Result<(StatusCode, Json<Value>), VoiceError> {
    job.validate()?;
    let queued = state.submit_voice_job(job).await?;
    Ok((StatusCode::ACCEPTED, Json(json!({ "job": queued }))))
}

async fn preview<S: VoiceState>(
    State(state): State<S>,
    parsed: Body<Words>,
) -> Result<(StatusCode, Json<Value>), VoiceError> {
    submit(&state, VoiceJob::Preview { words: body(parsed)? }).await
}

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

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct CleanBody {
    clip_id: String,
    strength: Option<f32>,
}

async fn clean<S: VoiceState>(
    State(state): State<S>,
    Path(project_id): Path<String>,
    parsed: Body<CleanBody>,
) -> Result<(StatusCode, Json<Value>), VoiceError> {
    let CleanBody { clip_id, strength } = body(parsed)?;
    submit(&state, VoiceJob::Clean { project_id, clip_id, strength }).await
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct SeparateBody {
    clip_id: String,
    prompt: String,
    #[serde(default)]
    keep: Keep,
}

async fn separate<S: VoiceState>(
    State(state): State<S>,
    Path(project_id): Path<String>,
    parsed: Body<SeparateBody>,
) -> Result<(StatusCode, Json<Value>), VoiceError> {
    let SeparateBody { clip_id, prompt, keep } = body(parsed)?;
    submit(&state, VoiceJob::Separate { project_id, clip_id, prompt, keep }).await
}

#[derive(Debug, Deserialize)]
struct NarrateBody {
    #[serde(flatten)]
    words: Words,
    at: f64,
}

async fn narrate<S: VoiceState>(
    State(state): State<S>,
    Path(project_id): Path<String>,
    parsed: Body<NarrateBody>,
) -> Result<(StatusCode, Json<Value>), VoiceError> {
    let NarrateBody { words, at } = body(parsed)?;
    submit(&state, VoiceJob::Narrate { project_id, words, at }).await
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
