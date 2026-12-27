//! `GET /api/projects/{pid}/reel-check?mix=&music=&target_s=`: gathers what is known about the media of a timeline (the
//! library's stacks, the sound facts, the transcripts, the music's beats) and checks the cut against it
//! ([`cutroom_engine::reel_check`]). It reads only: nothing is changed and no job is started, so what was never
//! analysed is reported as not done.

use std::collections::{BTreeMap, HashMap};

use axum::Json;
use axum::extract::rejection::{PathRejection, QueryRejection};
use axum::extract::{Path, Query, State};
use axum::routing::get;
use cutroom_core::PageRequest;
use cutroom_core::id::safe_segment;
use cutroom_core::store::sound_facts::MomentFilter;
use cutroom_engine::reel_check::{Cut, Known, MediaItem, Music, ReelReport};
use cutroom_suite::SuiteError;
use cutroom_suite::audio::Ability;
use cutroom_suite::audio::facts::{Kind, Spoken, facts_of};
use cutroom_suite::facts::LIBRARY_SERVICE;
use cutroom_suite::measure::EngineReads;
use cutroom_suite::voice::{self, ProjectEngine, ProjectEngineAddress, VoiceError};
use serde::Deserialize;
use serde_json::Value;
use utoipa::OpenApi;
use utoipa_axum::router::OpenApiRouter;

use crate::state::AppState;

/// Most transcripts read for one check.
const TRANSCRIPTS: usize = 100;
/// Most pages of laughs read for one check.
const LAUGH_PAGES: usize = 20;
/// The longest target, seconds, and the longest mix name.
const DAY_S: f64 = 86_400.0;
const MIX_CHARS: usize = 80;

#[derive(OpenApi)]
#[openapi(paths(reel_check))]
struct ReelApi;

/// The check's route, with its full `/api` path.
pub fn router() -> OpenApiRouter<AppState> {
    OpenApiRouter::with_openapi(ReelApi::openapi()).route("/api/projects/{pid}/reel-check", get(reel_check))
}

#[derive(Debug, Deserialize)]
struct ReelQuery {
    mix: Option<String>,
    music: Option<String>,
    target_s: Option<f64>,
}

/// Checks the newest timeline of a project (or of one mix) as a finished cut.
#[utoipa::path(get, path = "/api/projects/{pid}/reel-check", tag = "suite",
    params(("pid" = String, Path), ("mix" = Option<String>, Query), ("music" = Option<String>, Query),
        ("target_s" = Option<f64>, Query)),
    responses((status = 200, body = ReelReport), (status = 400), (status = 404), (status = 502)))]
async fn reel_check(
    State(state): State<AppState>,
    project: Result<Path<String>, PathRejection>,
    query: Result<Query<ReelQuery>, QueryRejection>,
) -> Result<Json<ReelReport>, SuiteError> {
    let Path(project) = project.map_err(|e| SuiteError::BadRequest(e.body_text()))?;
    let Query(query) = query.map_err(|e| SuiteError::BadRequest(e.body_text()))?;
    let bad = |why: &str| Err(SuiteError::BadRequest(why.into()));
    if !safe_segment(&project) {
        return bad("That is not a project id.");
    }
    if query.music.as_deref().is_some_and(|id| !safe_segment(id)) {
        return bad("That is not a media id.");
    }
    if query.mix.as_deref().is_some_and(|mix| mix.chars().count() > MIX_CHARS) {
        return bad("That is not a mix name.");
    }
    if query.target_s.is_some_and(|target| !(target > 0.0 && target <= DAY_S)) {
        return bad("target_s is the wanted length in seconds, above 0.");
    }
    Ok(Json(check(&state, &project, &query).await?))
}

async fn check(state: &AppState, project: &str, query: &ReelQuery) -> Result<ReelReport, SuiteError> {
    let cut = read_cut(state, project, query.mix.as_deref()).await?;
    let music = match cut.music(query.music.as_deref()) {
        Ok(media_id) => Ok(Music { beats: beats(state, project, &media_id).await, media_id }),
        Err(why) => Err(why),
    };
    let tune = music.as_ref().ok().map(|music| music.media_id.as_str());
    let heard = cut.sound_media(tune);
    let mut known = Known { words: words(state, project, &heard).await?, ..Known::default() };
    stacks(state, project, &cut.picture_media(), &mut known).await?;
    sound(state, project, &heard, &mut known).await?;
    Ok(cut.check(&known, music.as_ref().map_err(String::as_str), query.target_s))
}

fn engine_failed(error: VoiceError) -> SuiteError {
    match error {
        VoiceError::NotFound(why) => SuiteError::NotFound(why),
        other => SuiteError::Engine(other.to_string()),
    }
}

fn stored(error: &cutroom_core::Error) -> SuiteError {
    SuiteError::Internal(error.to_string())
}

/// The media and the timeline, from the engine.
async fn read_cut(state: &AppState, project: &str, mix: Option<&str>) -> Result<Cut, SuiteError> {
    let mut answer = state.read(&format!("/projects/{project}/media")).await?;
    let media: Vec<MediaItem> = serde_json::from_value(answer["media"].take())
        .map_err(|_| SuiteError::Engine("its media list could not be read.".into()))?;
    let address = state.engine.ready().and_then(|ready| {
        let token = voice::Secret::new(ready.editor_token.expose())?;
        Some(ProjectEngineAddress { base_url: ready.base_url(), token })
    });
    let address = address.ok_or_else(|| SuiteError::Engine("it is not running.".into()))?;
    let engine = ProjectEngine::new(address).map_err(engine_failed)?;
    let timeline: Value = engine.timeline(project, mix).await.map_err(engine_failed)?;
    Cut::new(&timeline, &media).map_err(SuiteError::Engine)
}

/// The music's beats as the engine hears them, or why there are none. The engine's own words are not passed on.
async fn beats(state: &AppState, project: &str, media: &str) -> Result<Vec<f64>, String> {
    let path = format!("/projects/{project}/media/{media}/music-beats");
    let answer = state.read(&path).await.map_err(|error| {
        tracing::debug!(%error, "no beats for the check");
        "The engine could not read the music's beats.".to_owned()
    })?;
    let beats: Vec<f64> = answer["beats"].as_array().into_iter().flatten().filter_map(Value::as_f64).collect();
    if beats.is_empty() {
        return Err("The engine found no steady beat in the music.".into());
    }
    Ok(beats)
}

#[derive(Deserialize)]
struct Transcript {
    segments: Vec<Spoken>,
}

/// The word times of each file. A file without a transcript, or with one that has no word times, is left out.
async fn words(
    state: &AppState,
    project: &str,
    media: &[String],
) -> Result<HashMap<String, Vec<(f64, f64)>>, SuiteError> {
    let mut words = HashMap::new();
    for id in media.iter().filter(|id| safe_segment(id)).take(TRANSCRIPTS) {
        let answer = match state.read(&format!("/projects/{project}/media/{id}/transcript")).await {
            Ok(answer) => answer,
            Err(SuiteError::NotFound(_)) => continue,
            Err(error) => return Err(error),
        };
        let Ok(transcript) = Transcript::deserialize(answer) else { continue };
        if transcript.segments.iter().any(|segment| segment.words.is_empty()) {
            continue;
        }
        let spoken = transcript.segments.iter().flat_map(|s| &s.words).map(|w| (w.start, w.end));
        words.insert(id.clone(), spoken.collect());
    }
    Ok(words)
}

/// The library's stacks of the files it has been asked about.
async fn stacks(state: &AppState, project: &str, media: &[String], known: &mut Known) -> Result<(), SuiteError> {
    let linked = state.store.library_facts(project.to_owned(), LIBRARY_SERVICE.to_owned(), media).await;
    for item in linked.map_err(|e| stored(&e))? {
        if item.facts.read_at.is_some() {
            known.stacks.insert(item.media_id, item.facts.stack_id);
        }
    }
    Ok(())
}

/// The kept sound facts: loudness, noise and laughs.
async fn sound(state: &AppState, project: &str, media: &[String], known: &mut Known) -> Result<(), SuiteError> {
    let mut listened = BTreeMap::new();
    for analysis in state.store.sound_analyses(project.to_owned(), media).await.map_err(|e| stored(&e))? {
        let facts = facts_of(&analysis);
        if let Some(loudness) = facts.loudness_lufs {
            known.loudness.insert(analysis.media_id.clone(), loudness);
        }
        if let Some(noise) = facts.background_db {
            known.noise.insert(analysis.media_id.clone(), noise);
        }
        let skipped = facts.skipped.iter().any(|s| s.part == Ability::Events.name() || s.part == "all");
        if !skipped {
            listened.insert(analysis.media_id, Vec::new());
        }
    }
    // An empty filter would mean every file.
    if listened.is_empty() {
        return Ok(());
    }
    let filter = MomentFilter {
        media_ids: listened.keys().cloned().collect(),
        kind: Some(Kind::Laughter.name().to_owned()),
        emotion: false,
    };
    let mut cursor = None;
    for _ in 0..LAUGH_PAGES {
        let page = PageRequest::new(cursor, Some(cutroom_core::page::LIMIT_MAX)).map_err(|e| stored(&e))?;
        let found =
            state.store.sound_moments(project.to_owned(), filter.clone(), page).await.map_err(|e| stored(&e))?;
        for laugh in found.items {
            if let Some(laughs) = listened.get_mut(&laugh.media_id) {
                laughs.push((laugh.moment.start_s, laugh.moment.end_s));
            }
        }
        cursor = found.next_cursor;
        if cursor.is_none() {
            known.laughs.extend(listened);
            break;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests;
