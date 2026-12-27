//! `GET /api/projects/{pid}/sound-facts?media=&kind=&sounds=&cursor=`: one line about each recording, then its moments,
//! best first. It answers with what is kept and starts one job for the recordings the engine has not heard yet, so a
//! second request sends nothing to the engine.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::future::Future;

use axum::Json;
use axum::extract::rejection::{PathRejection, QueryRejection};
use axum::extract::{Path, Query, State};
use axum::routing::get;
use cutroom_core::id::safe_segment;
use cutroom_core::store::sound_facts::{ListedMoment, MomentFilter, SoundAnalysis};
use cutroom_core::{PageRequest, Store};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use utoipa::{OpenApi, ToSchema};
use utoipa_axum::router::OpenApiRouter;

use super::{Facts, Kind, PHRASE_CHARS, PHRASES, answers, facts_of, summary};
use crate::SuiteError;

/// Moments on a page when none are asked for.
const PAGE: u32 = 20;
/// Most media ids one request names.
const NAMED: usize = 50;
/// Most reasons listed for parts that are not there.
const REASONS: usize = 20;

/// A recording of a project that can be listened to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SoundFile {
    /// The engine media id.
    pub media_id: String,
    /// The recording: its file, size, time and track.
    pub file_key: String,
}

/// What answers now.
#[derive(Clone, Debug, Default)]
pub struct Listener {
    /// The engine's version, models and abilities ([`super::Engine::sound_key`]).
    pub key: String,
    /// It can guess emotion.
    pub emotion: bool,
    /// Why it cannot look for a sound described in words; `None` when it can.
    pub no_sounds: Option<String>,
}

/// How a request to listen ended.
#[derive(Clone, Debug, PartialEq)]
pub enum Started {
    /// The job that listens, as the API shows it.
    Job(Value),
    /// Not now; a later request asks again.
    Later,
    /// The last job failed a moment ago, for this reason, and is not tried again yet.
    Failed(String),
}

/// What the route needs from the server.
pub trait SoundState: Clone + Send + Sync + 'static {
    /// Our records.
    fn store(&self) -> &Store;

    /// Emotion is among what the owner allows.
    fn emotion_wanted(&self) -> bool;

    /// The project's recordings with sound.
    fn recordings(&self, project: &str) -> impl Future<Output = Result<Vec<SoundFile>, SuiteError>> + Send;

    /// What the engine can do now, or why nothing can be heard.
    fn listener(&self) -> impl Future<Output = Result<Listener, String>> + Send;

    /// The job of this kind waiting or running for the project, as the API shows it.
    fn listening(&self, project: &str) -> impl Future<Output = Result<Option<Value>, SuiteError>> + Send;

    /// Queues a job that listens to these recordings, and looks for `phrases` in them, unless one is waiting or
    /// running.
    fn start_sound_facts(
        &self,
        project: &str,
        media: Vec<String>,
        phrases: Vec<String>,
    ) -> impl Future<Output = Result<Started, SuiteError>> + Send;
}

/// The `OpenAPI` paths and schemas of this route.
#[derive(OpenApi)]
#[openapi(paths(list))]
struct SoundApi;

/// The route, with its full `/api` path.
pub fn router<S: SoundState>() -> OpenApiRouter<S> {
    OpenApiRouter::with_openapi(SoundApi::openapi()).route("/api/projects/{pid}/sound-facts", get(list::<S>))
}

/// One moment of a recording.
#[derive(Debug, Serialize, ToSchema)]
pub struct SoundFact {
    /// The media item.
    pub media_id: String,
    /// What kind.
    pub kind: Kind,
    /// The sound, phrase or emotion it names; untrusted model output.
    pub label: String,
    /// Start, seconds of the media.
    pub start: f64,
    /// End, seconds of the media.
    pub end: f64,
    /// 0 to 1, within its kind.
    pub score: f64,
}

/// One page of sound facts.
#[derive(Debug, Default, Serialize, ToSchema)]
pub struct SoundFactsPage {
    /// One line per recording (loudness, noise, who speaks how long), on the first page only.
    pub files: Vec<String>,
    /// The moments, best first.
    pub items: Vec<SoundFact>,
    /// Cursor of the next page.
    pub next_cursor: Option<String>,
    /// Parts that are not there, with why.
    pub skipped: Vec<String>,
    /// What to remember about experimental kinds on this page.
    pub caveats: Vec<String>,
    /// The job listening to what is still unheard, as `GET /api/jobs/{id}` shows it.
    pub job: Option<Value>,
    /// Why nothing more can be heard.
    pub note: Option<String>,
}

/// The query of the route.
#[derive(Debug, Default, Deserialize)]
struct SoundQuery {
    /// Media ids, comma separated.
    #[serde(default)]
    media: String,
    kind: Option<String>,
    /// Sounds described in words, comma separated.
    #[serde(default)]
    sounds: String,
    cursor: Option<String>,
    limit: Option<u32>,
}

/// A checked query.
struct Asked {
    media: Vec<String>,
    kind: Option<Kind>,
    sounds: Vec<String>,
    page: PageRequest,
}

fn listed(value: &str) -> Vec<String> {
    let mut seen = BTreeSet::new();
    let parts = value.split(',').map(|v| v.split_whitespace().collect::<Vec<_>>().join(" "));
    parts.filter(|v| !v.is_empty() && seen.insert(v.clone())).collect()
}

fn checked(query: SoundQuery) -> Result<Asked, SuiteError> {
    let bad = |why: &str| Err(SuiteError::BadRequest(why.into()));
    let media = listed(&query.media);
    if media.len() > NAMED || !media.iter().all(|id| safe_segment(id)) {
        return bad("Name at most 50 media ids, separated by commas.");
    }
    let kind = match query.kind.as_deref().filter(|k| !k.is_empty()) {
        None => None,
        Some(name) => Some(Kind::parse(name).ok_or_else(|| {
            SuiteError::UnknownKind("kind is laughter, loud, pause, louder, faster, sound or emotion.".into())
        })?),
    };
    let sounds = listed(&query.sounds);
    if sounds.len() > PHRASES || sounds.iter().any(|s| s.chars().count() > PHRASE_CHARS) {
        return bad("Describe at most 16 sounds of at most 200 characters each.");
    }
    if !sounds.is_empty() && media.is_empty() {
        return bad("Name the media to look for these sounds in.");
    }
    let page = PageRequest::new(query.cursor, Some(query.limit.unwrap_or(PAGE)))
        .map_err(|error| SuiteError::BadRequest(error.to_string()))?;
    Ok(Asked { media, kind, sounds, page })
}

fn stored(error: cutroom_core::Error) -> SuiteError {
    match error {
        cutroom_core::Error::Invalid(why) => SuiteError::BadRequest(why),
        other => SuiteError::Internal(other.to_string()),
    }
}

/// What a project's recordings sound like. The first read starts a job that listens to what is still unheard.
#[utoipa::path(get, path = "/api/projects/{pid}/sound-facts", tag = "suite",
    params(("pid" = String, Path), ("media" = Option<String>, Query), ("kind" = Option<String>, Query),
        ("sounds" = Option<String>, Query), ("cursor" = Option<String>, Query), ("limit" = Option<u32>, Query)),
    responses((status = 200, body = SoundFactsPage), (status = 400), (status = 404), (status = 422),
        (status = 502)))]
async fn list<S: SoundState>(
    State(state): State<S>,
    project: Result<Path<String>, PathRejection>,
    query: Result<Query<SoundQuery>, QueryRejection>,
) -> Result<Json<SoundFactsPage>, SuiteError> {
    let Path(project) = project.map_err(|e| SuiteError::BadRequest(e.body_text()))?;
    let Query(query) = query.map_err(|e| SuiteError::BadRequest(e.body_text()))?;
    if !safe_segment(&project) {
        return Err(SuiteError::BadRequest("That is not a project id.".into()));
    }
    Ok(Json(sound_facts(&state, &project, checked(query)?).await?))
}

async fn sound_facts<S: SoundState>(state: &S, project: &str, asked: Asked) -> Result<SoundFactsPage, SuiteError> {
    let mut files = state.recordings(project).await?;
    if !asked.media.is_empty() {
        files.retain(|file| asked.media.contains(&file.media_id));
        if files.is_empty() {
            return Err(SuiteError::NotFound("This project has no such recording.".into()));
        }
    }
    let mut page = SoundFactsPage::default();
    if files.is_empty() {
        return Ok(page);
    }
    let ids: Vec<String> = files.iter().map(|file| file.media_id.clone()).collect();
    // Asked before what is kept is read: a job that ends in between has saved its facts by then.
    let running = state.listening(project).await?;
    let kept = state.store().sound_analyses(project.to_owned(), &ids).await.map_err(stored)?;
    let kept: HashMap<&str, &SoundAnalysis> = kept.iter().map(|a| (a.media_id.as_str(), a)).collect();
    listen(state, project, &files, &kept, &asked, running, &mut page).await?;

    let facts: Vec<(&str, Facts)> =
        ids.iter().filter_map(|id| Some((id.as_str(), facts_of(kept.get(id.as_str())?)))).collect();
    if asked.page.cursor.is_none() {
        page.files = facts.iter().map(|(id, facts)| summary(id, facts)).collect();
    }
    page.skipped = skipped(&facts);
    let filter = MomentFilter {
        media_ids: ids.clone(),
        kind: asked.kind.map(|kind| kind.name().to_owned()),
        emotion: state.emotion_wanted(),
    };
    let found = state.store().sound_moments(project.to_owned(), filter, asked.page).await.map_err(stored)?;
    page.next_cursor = found.next_cursor;
    page.items = found.items.into_iter().filter_map(item).collect();
    let kinds: BTreeSet<&str> = page.items.iter().filter_map(|i| i.kind.caveat()).collect();
    page.caveats = kinds.into_iter().map(str::to_owned).collect();
    Ok(page)
}

/// Starts the job when a recording has not been heard by what answers now, or a sound has not been looked for in it.
async fn listen<S: SoundState>(
    state: &S,
    project: &str,
    files: &[SoundFile],
    kept: &HashMap<&str, &SoundAnalysis>,
    asked: &Asked,
    running: Option<Value>,
    page: &mut SoundFactsPage,
) -> Result<(), SuiteError> {
    let listener = state.listener().await;
    if let Err(why) = &listener {
        page.note = Some(why.clone());
    }
    let now = listener.as_ref().ok();
    let sounds = match now.and_then(|now| now.no_sounds.clone()) {
        Some(why) if !asked.sounds.is_empty() => {
            page.note = Some(why);
            &[][..]
        }
        _ => &asked.sounds[..],
    };
    let emotion = state.emotion_wanted() && now.is_some_and(|now| now.emotion);
    let due: Vec<String> = files
        .iter()
        .filter(|file| {
            let Some(found) = kept.get(file.media_id.as_str()) else { return true };
            let searched = facts_of(found).phrases;
            !answers(found, &file.file_key, now.map(|now| now.key.as_str()), emotion)
                || sounds.iter().any(|sound| !searched.contains(sound))
        })
        .map(|file| file.media_id.clone())
        .collect();
    if now.is_some() && !due.is_empty() {
        let started = match running {
            Some(job) => Started::Job(job),
            None => state.start_sound_facts(project, due, sounds.to_vec()).await?,
        };
        match started {
            Started::Job(job) => page.job = Some(job),
            Started::Later => {}
            Started::Failed(why) => page.note = Some(why),
        }
    }
    Ok(())
}

/// Each missing part with its reason, and how many recordings miss it.
fn skipped(facts: &[(&str, Facts)]) -> Vec<String> {
    let mut reasons: BTreeMap<(&str, &str), usize> = BTreeMap::new();
    for skipped in facts.iter().flat_map(|(_, facts)| &facts.skipped) {
        *reasons.entry((&skipped.part, &skipped.reason)).or_default() += 1;
    }
    let line = |((part, reason), count): ((&str, &str), usize)| match count {
        1 => format!("{part}: {reason}"),
        _ => format!("{part}: {reason} ({count} files)"),
    };
    reasons.into_iter().take(REASONS).map(line).collect()
}

fn item(listed: ListedMoment) -> Option<SoundFact> {
    let moment = listed.moment;
    Some(SoundFact {
        media_id: listed.media_id,
        kind: Kind::parse(&moment.kind)?,
        label: moment.label,
        start: moment.start_s,
        end: moment.end_s,
        score: moment.score,
    })
}
