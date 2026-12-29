//! Who speaks in each recording, from the `OpenTranscribe` engine to Scarlet.
//!
//! Scarlet started with `SCARLET_SPEAKERS=external` waits a while for `PUT /projects/:id/media/:mediaId/speaker-turns`
//! before it looks for the speakers itself. [`follow`] sees when a recording's transcript is complete and starts one
//! job, which has the engine hear the whole file once and hands its turns over. Without turns the job says that none
//! are coming, and Scarlet's own analysis runs at once.
//!
//! Scarlet tells of a finished transcript only to a page that shows the project, so its project list is read instead;
//! a project is looked into only while something happens in it.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, UNIX_EPOCH};

use cutroom_core::id::safe_segment;
use cutroom_core::{JobContext, JobFailure, JobKind, Jobs};
use cutroom_engine::ClientError;
use cutroom_suite::audio::{Ability, EngineError, Turn};
use cutroom_suite::voice::extract::{Heard, heard};
use jiff::Timestamp;
use reqwest::Method;
use serde::Deserialize;
use serde_json::{Value, json};
use tokio::time::Instant;
use tokio_util::sync::CancellationToken;

use crate::state::AppState;
use crate::wire::sound::{Hearing, Wanted, words};

const KIND: &str = "speakers";
/// The longest one recording may take, with its waits.
const JOB_TIMEOUT: Duration = Duration::from_hours(3);
/// How often Scarlet is asked while a transcript may be on its way, and otherwise.
const LOOK_ACTIVE: Duration = Duration::from_secs(10);
const LOOK_IDLE: Duration = Duration::from_secs(30);
/// How long a project is looked into after something happened in it.
const WATCHED: Duration = Duration::from_secs(600);
pub(crate) const CALL: Duration = Duration::from_secs(20);

/// One recording at a time: they share the engine's graphics card.
pub fn register(jobs: &Jobs) {
    jobs.register(JobKind { name: KIND, concurrency: 1, timeout: JOB_TIMEOUT });
}

#[derive(Deserialize)]
struct Projects {
    projects: Vec<Project>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Project {
    id: String,
    #[serde(default)]
    updated_at: Option<String>,
    #[serde(default)]
    activity: Vec<Activity>,
}

#[derive(Deserialize)]
struct Activity {
    kind: String,
}

#[derive(Deserialize)]
struct Listing {
    media: Vec<Media>,
}

/// A file of a project, as Scarlet lists it (`packages/timeline/src/mediaSchema.ts`).
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Media {
    pub(crate) id: String,
    path: String,
    #[serde(default)]
    kind: Option<String>,
    #[serde(default)]
    missing: bool,
    #[serde(default)]
    has_audio: Option<bool>,
    #[serde(default)]
    storage: Option<String>,
    #[serde(default)]
    audio_track: Option<Value>,
    #[serde(default)]
    audio_streams: Vec<Value>,
    #[serde(default)]
    voice_roles: Option<VoiceRoles>,
    #[serde(default)]
    last_transcription: Option<LastTranscription>,
}

/// Which of three isolated inputs (tracks 1 to 3 of 0 to 2) hold a voice each; the one left over is their mix.
#[derive(Deserialize)]
struct VoiceRoles {
    me: i64,
    other: i64,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct LastTranscription {
    #[serde(default)]
    completed_at: Option<Timestamp>,
}

impl Media {
    /// Its file is there, and its id can go into a path.
    pub(crate) fn is_there(&self) -> bool {
        !self.missing && safe_segment(&self.id)
    }

    pub(crate) fn is_video(&self) -> bool {
        self.kind.as_deref() == Some("video")
    }

    /// A file that is there and can be heard: not a picture, nor a video with no sound track.
    pub(crate) fn has_sound(&self) -> bool {
        self.is_there() && self.kind.as_deref() != Some("image") && self.has_audio != Some(false)
    }

    /// The track Scarlet hears speakers on (`recordingSpeakers.ts`, `speakerAudio`).
    fn track(&self) -> Option<Value> {
        match &self.voice_roles {
            Some(roles) => Some((3 - (roles.me - 1) - (roles.other - 1)).into()),
            None => self.audio_track.clone(),
        }
    }

    /// Its file. A file of the library has to be inside `folder`, the project's own.
    async fn file(&self, folder: &Path) -> std::io::Result<PathBuf> {
        if self.storage.as_deref() == Some("linked") {
            return tokio::fs::canonicalize(&self.path).await;
        }
        let folder = tokio::fs::canonicalize(folder).await?;
        let file = tokio::fs::canonicalize(folder.join(&self.path)).await?;
        if file.starts_with(&folder) { Ok(file) } else { Err(std::io::ErrorKind::NotFound.into()) }
    }
}

fn media_path(project: &str, media: &str) -> Option<String> {
    (safe_segment(project) && safe_segment(media)).then(|| format!("/projects/{project}/media?mediaId={media}"))
}

/// What the follower knows of Scarlet's projects.
struct Follower {
    /// Transcripts from before this are left alone.
    since: Timestamp,
    /// Each project's last change, as Scarlet writes it; `None` before the first look.
    changes: Option<HashMap<String, Option<String>>>,
    /// The projects looked into, and until when.
    watched: HashMap<String, Instant>,
    /// The transcripts a job was started for, by file.
    heard: HashMap<String, Timestamp>,
}

impl Follower {
    fn new(since: Timestamp) -> Self {
        Self { since, changes: None, watched: HashMap::new(), heard: HashMap::new() }
    }

    /// Notes what changed since the last look. The first look only learns what there is.
    fn note(&mut self, projects: Vec<Project>, now: Instant) {
        self.watched.retain(|_, until| *until > now);
        let mut changes = HashMap::with_capacity(projects.len());
        for project in projects {
            let transcribing = project.activity.iter().any(|activity| activity.kind == "transcribing");
            let edited = self.changes.as_ref().is_some_and(|known| known.get(&project.id) != Some(&project.updated_at));
            if transcribing || edited {
                self.watched.insert(project.id.clone(), now + WATCHED);
            }
            changes.insert(project.id, project.updated_at);
        }
        self.watched.retain(|project, _| changes.contains_key(project));
        self.changes = Some(changes);
    }

    /// When the new transcript of `media` was complete, if it has one that no job was started for.
    fn new_transcript(&self, media: &Media) -> Option<Timestamp> {
        let at = media.last_transcription.as_ref()?.completed_at?;
        (at > self.since && self.heard.get(&media.id) != Some(&at)).then_some(at)
    }

    /// Looks once and starts the jobs that are due.
    async fn look(&mut self, state: &AppState) -> Result<(), ClientError> {
        let listed: Projects = state.engine_client.call(Method::GET, "/projects", None, CALL).await?;
        self.note(listed.projects, Instant::now());
        for project in self.watched.keys().filter(|project| safe_segment(project)) {
            let path = format!("/projects/{project}/media");
            let listed: Listing = match state.engine_client.call(Method::GET, &path, None, CALL).await {
                Ok(listed) => listed,
                Err(error) => {
                    // One project that cannot be read does not hold up the others.
                    tracing::debug!(%error, "could not see a project's recordings");
                    continue;
                }
            };
            for media in listed.media {
                let Some(at) = self.new_transcript(&media) else { continue };
                match start(state, project, &media.id).await {
                    Ok(()) => {
                        self.heard.insert(media.id, at);
                    }
                    // Asked again at the next look.
                    Err(cutroom_core::Error::Busy(_)) => return Ok(()),
                    Err(error) => tracing::warn!(%error, "could not start listening for who speaks"),
                }
            }
        }
        Ok(())
    }
}

/// Follows Scarlet's transcripts while an engine is set up, or while Scarlet `waits` for this app's word.
pub async fn follow(state: AppState, waits: bool, shutdown: CancellationToken) {
    let mut follower = Follower::new(Timestamp::now());
    loop {
        if waits || state.settings.get().transcribe_url.is_some() {
            match follower.look(&state).await {
                Ok(()) | Err(ClientError::NotReady) => {}
                Err(error) => tracing::debug!(%error, "could not see which transcripts are complete"),
            }
        }
        let wait = if follower.watched.is_empty() { LOOK_IDLE } else { LOOK_ACTIVE };
        tokio::select! {
            () = tokio::time::sleep(wait) => {}
            () = shutdown.cancelled() => return,
        }
    }
}

async fn start(state: &AppState, project: &str, media: &str) -> cutroom_core::Result<()> {
    let input = json!({ "project_id": project, "media_id": media });
    let (owner, project, media) = (state.clone(), project.to_owned(), media.to_owned());
    let body = move |ctx: JobContext| async move { run(&owner, &project, &media, &ctx).await };
    let id = input["project_id"].as_str().map(str::to_owned);
    state.jobs.submit(KIND, id, input, body).await.map(drop)
}

/// The media of a project. `project` has been checked to be an id.
pub(crate) async fn media_list(state: &AppState, project: &str) -> Result<Vec<Media>, ClientError> {
    let path = format!("/projects/{project}/media");
    let listed: Listing = state.engine_client.call(Method::GET, &path, None, CALL).await?;
    Ok(listed.media)
}

/// A recording's file as it is on disk now.
pub(crate) struct Opened {
    pub(crate) media_id: String,
    pub(crate) file: PathBuf,
    pub(crate) heard: Heard,
    /// What Scarlet checks turns against: its size, time and track.
    stamp: Value,
    /// Names the recording: its file, size, time and track.
    pub(crate) file_key: String,
}

pub(crate) async fn open(state: &AppState, project: &str, media: &Media) -> std::io::Result<Opened> {
    let folder = state.config.engine_data_dir().join("projects").join(project).join("media");
    let file = media.file(&folder).await?;
    let found = tokio::fs::metadata(&file).await?;
    let modified = found.modified()?.duration_since(UNIX_EPOCH).unwrap_or_default();
    let track = media.track();
    let mut stamp = json!({ "size": found.len(), "mtimeMs": modified.as_secs_f64() * 1000.0 });
    if let Some(track) = &track {
        stamp["audioTrack"] = track.clone();
    }
    let file_key = format!("{}\n{stamp}", file.display());
    let heard = heard(track.as_ref(), media.audio_streams.len());
    Ok(Opened { media_id: media.id.clone(), file, heard, stamp, file_key })
}

/// The turns of a recording, and which file was heard: Scarlet refuses turns of a file or track that has changed since.
/// Its sound facts come from the same job.
async fn listen(
    state: &AppState,
    project: &str,
    media: &Media,
    ctx: &JobContext,
) -> Result<(Vec<Turn>, Value), EngineError> {
    let opened = open(state, project, media).await?;
    let hearing = Hearing::connect(state).await?;
    if let Some(reason) = hearing.engine().missing(Ability::Speakers) {
        return Err(EngineError::Missing(reason));
    }
    // The words only add pauses and pace to the facts; the speakers do not wait on them.
    let spoken = words(state, project, &media.id).await.unwrap_or_else(|error| {
        tracing::warn!(%error, "could not read a transcript for its sound facts");
        Vec::new()
    });
    let progress = ctx.progress.clone();
    let report = move |fraction: f64, step: &str| progress.set(fraction, Some(step.to_owned()));
    let wanted = Wanted { words: &spoken, speakers: true };
    let turns = hearing.keep(state, project, &opened, wanted, &report, &ctx.cancel).await?;
    Ok((turns.unwrap_or_default(), opened.stamp))
}

/// Whether Scarlet's own analysis is the ordinary answer to this, and not a fault to report.
const fn is_absent(error: &EngineError) -> bool {
    matches!(
        error,
        EngineError::NotConfigured | EngineError::Missing(_) | EngineError::Unreachable(_) | EngineError::KeyRefused
    )
}

async fn run(state: &AppState, project: &str, media: &str, ctx: &JobContext) -> Result<Value, JobFailure> {
    let path = media_path(project, media).ok_or_else(|| JobFailure::new("That is not a usable id."))?;
    let listed: Listing = state.engine_client.call(Method::GET, &path, None, CALL).await?;
    let found = listed.media.into_iter().next().ok_or_else(|| JobFailure::new("The recording is gone."))?;
    let route = format!("/projects/{project}/media/{media}/speaker-turns");
    let give = async |body: Value| -> Result<(), ClientError> {
        state.engine_client.call::<Value>(Method::PUT, &route, Some(&body), CALL).await.map(drop)
    };
    let failure = match listen(state, project, &found, ctx).await {
        Ok((turns, stamp)) => match give(json!({ "turns": turns, "heard": stamp })).await {
            Ok(()) => return Ok(json!({ "turns": turns.len() })),
            // The recording changed, or this Scarlet does not take turns: it finds the speakers itself.
            Err(ClientError::Status { status: 404 | 409, message, .. }) => {
                return Ok(json!({ "turns": null, "reason": message }));
            }
            Err(error) => (false, error.to_string()),
        },
        Err(error) => (is_absent(&error), error.to_string()),
    };
    if let Err(error) = give(json!({ "turns": null })).await {
        tracing::debug!(%error, "Scarlet was not told that no speaker turns are coming");
    }
    let (absent, reason) = failure;
    if absent { Ok(json!({ "turns": null, "reason": reason })) } else { Err(JobFailure::new(reason)) }
}

#[cfg(test)]
#[cfg(unix)]
mod tests;
