//! Sound facts (`cutroom_suite::audio::facts`): which recordings a project has, the job that has the engine hear them,
//! and the analysis of a recording as the speakers job leaves it. A recording already analysed by what answers now is
//! not sent again, in this project or another.

use std::time::Duration;

use cutroom_core::{Job, JobContext, JobFailure, JobKind, JobState, Jobs, Store, now_ms};
use cutroom_engine::ClientError;
use cutroom_suite::SuiteError;
use cutroom_suite::audio::facts::routes::{Listener, SoundFile, SoundState, Started};
use cutroom_suite::audio::facts::{Analysed, Ask, Skipped, Spoken, answers, facts_of};
use cutroom_suite::audio::{Ability, Engine, EngineConfig, EngineError, Progress, Recording, Turn};
use reqwest::Method;
use serde::Deserialize;
use serde_json::{Value, json};
use tokio_util::sync::CancellationToken;

use crate::speakers::{CALL, Media, Opened, media_list, open};
use crate::state::AppState;

/// The job kind.
const KIND: &str = "sound_facts";
/// The longest one job may take, with its waits.
const JOB_TIMEOUT: Duration = Duration::from_secs(6 * 3600);
/// How long after a failed job the next one may start.
const RETRY_MS: i64 = 5 * 60 * 1000;
/// Longest the engine may take to say what it offers while a page waits.
const CONNECT: Duration = Duration::from_secs(3);

/// One job at a time: the engine's card is shared.
pub fn register(jobs: &Jobs) {
    jobs.register(JobKind { name: KIND, concurrency: 1, timeout: JOB_TIMEOUT });
}

#[expect(clippy::needless_pass_by_value, reason = "the shape `map_err` takes")]
fn internal(error: cutroom_core::Error) -> SuiteError {
    SuiteError::Internal(error.to_string())
}

fn engine_config(state: &AppState) -> Result<EngineConfig, EngineError> {
    EngineConfig::from_settings(&state.settings.get()).ok_or(EngineError::NotConfigured)
}

#[derive(Deserialize)]
struct Transcript {
    segments: Vec<Spoken>,
}

/// The words of a recording's transcript; none when it has no transcript.
pub(crate) async fn words(state: &AppState, project: &str, media: &str) -> Result<Vec<Spoken>, ClientError> {
    let path = format!("/projects/{project}/media/{media}/transcript");
    match state.engine_client.call::<Transcript>(Method::GET, &path, None, CALL).await {
        Ok(transcript) => Ok(transcript.segments),
        Err(ClientError::Status { status: 404, .. }) => Ok(Vec::new()),
        Err(error) => Err(error),
    }
}

/// What a caller wants of a recording besides its kept analysis.
#[derive(Clone, Copy)]
pub(crate) struct Wanted<'a> {
    /// The transcript's words; without them pauses and pace are unknown.
    pub(crate) words: &'a [Spoken],
    /// The speakers' turns, which are not kept.
    pub(crate) speakers: bool,
}

/// What answers now, for one run of work.
pub(crate) struct Hearing {
    engine: Engine,
    key: String,
    emotion: bool,
}

impl Hearing {
    pub(crate) async fn connect(state: &AppState) -> Result<Self, EngineError> {
        let engine = Engine::connect(&engine_config(state)?).await?;
        let key = engine.sound_key().await;
        let emotion = state.settings.get().cues_emotion && engine.missing(Ability::Emotion).is_none();
        Ok(Self { engine, key, emotion })
    }

    pub(crate) fn engine(&self) -> &Engine {
        &self.engine
    }

    /// Whether this analysis needs nothing more: it answers for the file, and has the words if there are any now.
    fn still(&self, stored: &cutroom_core::store::sound_facts::SoundAnalysis, file_key: &str, words: bool) -> bool {
        answers(stored, file_key, Some(&self.key), self.emotion) && (!words || facts_of(stored).words)
    }

    /// Has the recording's analysis kept: the one of the same file when it answers, else heard now. Returns the
    /// speakers' turns when a job heard them.
    pub(crate) async fn keep(
        &self,
        state: &AppState,
        project: &str,
        opened: &Opened,
        wanted: Wanted<'_>,
        progress: Progress<'_>,
        cancel: &CancellationToken,
    ) -> Result<Option<Vec<Turn>>, EngineError> {
        let Wanted { words, speakers } = wanted;
        let store = &state.store;
        let media = &opened.media_id;
        let failed = |error: cutroom_core::Error| EngineError::Io(std::io::Error::other(error));
        let mine = store.sound_of_media(project.to_owned(), media.clone()).await.map_err(failed)?;
        let has_words = !words.is_empty();
        let mut kept = mine.is_some_and(|(a, _)| self.still(&a, &opened.file_key, has_words));
        if !kept {
            let same = store.sound_of_file(opened.file_key.clone(), self.key.clone()).await.map_err(failed)?;
            if let Some((mut analysis, moments)) = same.filter(|(a, _)| self.still(a, &opened.file_key, has_words)) {
                project.clone_into(&mut analysis.project);
                analysis.media_id.clone_from(media);
                store.save_sound(analysis, moments).await.map_err(failed)?;
                kept = true;
            }
        }
        if kept && !speakers {
            return Ok(None);
        }
        let ask = (!kept).then_some(Ask { words, emotion: self.emotion });
        let recording = Recording {
            ffmpeg: &state.config.ffmpeg,
            file: &opened.file,
            heard: opened.heard,
            work_dir: &state.config.data_dir.join("speakers"),
        };
        let listened = self.engine.listen(recording, ask, progress, cancel).await?;
        if let Some(analysed) = listened.analysed {
            self.save(&state.store, project, opened, analysed).await.map_err(failed)?;
        }
        Ok(listened.turns)
    }

    async fn save(
        &self,
        store: &Store,
        project: &str,
        opened: &Opened,
        analysed: Analysed,
    ) -> cutroom_core::Result<()> {
        let (analysis, moments) = analysed.kept(project, &opened.media_id, &opened.file_key, &self.key);
        store.save_sound(analysis, moments).await
    }
}

/// The recordings of a project: everything with sound that is there.
async fn recordings_of(state: &AppState, project: &str) -> Result<Vec<Media>, SuiteError> {
    let media = media_list(state, project).await.map_err(|error| SuiteError::Engine(error.to_string()))?;
    Ok(media.into_iter().filter(Media::has_sound).collect())
}

/// Listens to one recording, and looks for `phrases` it was not searched for yet.
async fn hear(
    state: &AppState,
    hearing: &Hearing,
    project: &str,
    opened: &Opened,
    phrases: &[String],
    ctx: &JobContext,
    progress: Progress<'_>,
) -> Result<(), EngineError> {
    let failed = |error: cutroom_core::Error| EngineError::Io(std::io::Error::other(error));
    let spoken = words(state, project, &opened.media_id)
        .await
        .map_err(|error| EngineError::Failed(format!("the transcript could not be read: {error}")))?;
    let wanted = Wanted { words: &spoken, speakers: false };
    hearing.keep(state, project, opened, wanted, progress, &ctx.cancel).await?;
    let Some((analysis, _)) =
        state.store.sound_of_media(project.to_owned(), opened.media_id.clone()).await.map_err(failed)?
    else {
        return Ok(());
    };
    let mut facts = facts_of(&analysis);
    let new: Vec<String> = phrases.iter().filter(|p| !facts.phrases.contains(p)).cloned().collect();
    if new.is_empty() {
        return Ok(());
    }
    let recording = Recording {
        ffmpeg: &state.config.ffmpeg,
        file: &opened.file,
        heard: opened.heard,
        work_dir: &state.config.data_dir.join("speakers"),
    };
    let found = match hearing.engine.find_sounds(recording, &new, progress, &ctx.cancel).await {
        Ok(found) => found,
        // Said once beside the recording; the phrases are not asked again.
        Err(EngineError::Missing(reason)) => {
            facts.skipped.push(Skipped { part: Ability::SoundSpans.name().into(), reason });
            Vec::new()
        }
        Err(error) => return Err(error),
    };
    facts.phrases.extend(new);
    let facts = serde_json::to_value(facts).unwrap_or_default();
    state.store.add_sound_moments(project.to_owned(), opened.media_id.clone(), facts, found).await.map_err(failed)?;
    Ok(())
}

/// Whether it is the file that is at fault, so that trying it again gives the same answer.
const fn is_the_file(error: &EngineError) -> bool {
    matches!(error, EngineError::Extract(_))
}

async fn run(
    state: AppState,
    project: String,
    media: Vec<String>,
    phrases: Vec<String>,
    ctx: JobContext,
) -> Result<Value, JobFailure> {
    let hearing = Hearing::connect(&state).await.map_err(|error| JobFailure::new(error.to_string()))?;
    let listed = recordings_of(&state, &project).await.map_err(JobFailure::from)?;
    let due: Vec<&Media> = listed.iter().filter(|m| media.contains(&m.id)).collect();
    let mut heard = 0_u32;
    for (at, found) in due.iter().enumerate() {
        if ctx.cancel.is_cancelled() {
            return Err(JobFailure::new("Cancelled."));
        }
        #[expect(clippy::cast_precision_loss, reason = "item counts are far below 2^52")]
        let share = |done: f64| (at as f64 + done) / due.len() as f64;
        let progress = ctx.progress.clone();
        let report = move |fraction: f64, step: &str| progress.set(share(fraction), Some(step.to_owned()));
        // A file that has gone since it was listed is left out.
        let Ok(opened) = open(&state, &project, found).await else { continue };
        match hear(&state, &hearing, &project, &opened, &phrases, &ctx, &report).await {
            Ok(()) => heard += 1,
            Err(error) if is_the_file(&error) => {
                let skipped = vec![Skipped { part: "all".into(), reason: error.to_string() }];
                let facts =
                    cutroom_suite::audio::facts::Facts { skipped, phrases: phrases.clone(), ..Default::default() };
                let analysed = Analysed { facts, moments: Vec::new() };
                hearing.save(&state.store, &project, &opened, analysed).await.map_err(JobFailure::from)?;
            }
            Err(error) => return Err(JobFailure::new(error.to_string())),
        }
    }
    Ok(json!({ "heard": heard }))
}

fn shown(job: &Job) -> Result<Value, SuiteError> {
    serde_json::to_value(job).map_err(|error| SuiteError::Internal(error.to_string()))
}

async fn last_job(state: &AppState, project: &str) -> Result<Option<Job>, SuiteError> {
    let last = state.store.recent_jobs_of_kinds(&[KIND], Some(project.to_owned()), 1).await.map_err(internal)?;
    Ok(last.into_iter().next())
}

impl SoundState for AppState {
    fn store(&self) -> &Store {
        &self.store
    }

    fn emotion_wanted(&self) -> bool {
        self.settings.get().cues_emotion
    }

    async fn recordings(&self, project: &str) -> Result<Vec<SoundFile>, SuiteError> {
        let mut files = Vec::new();
        for media in recordings_of(self, project).await? {
            if let Ok(opened) = open(self, project, &media).await {
                files.push(SoundFile { media_id: opened.media_id, file_key: opened.file_key });
            }
        }
        Ok(files)
    }

    async fn listener(&self) -> Result<Listener, String> {
        let config = engine_config(self).map_err(|error| error.to_string())?;
        let connected = tokio::time::timeout(CONNECT, async {
            let engine = Engine::connect(&config).await?;
            if let Some(reason) = engine.analyses() {
                return Err(EngineError::Missing(reason.to_owned()));
            }
            let key = engine.sound_key().await;
            Ok(Listener {
                key,
                emotion: engine.missing(Ability::Emotion).is_none(),
                no_sounds: engine.missing(Ability::SoundSpans),
            })
        });
        match connected.await {
            Ok(answer) => answer.map_err(|error| error.to_string()),
            Err(_) => Err("The audio engine did not answer.".into()),
        }
    }

    async fn listening(&self, project: &str) -> Result<Option<Value>, SuiteError> {
        let last = last_job(self, project).await?;
        last.filter(|job| !job.state.is_finished()).map(|job| shown(&job)).transpose()
    }

    async fn start_sound_facts(
        &self,
        project: &str,
        media: Vec<String>,
        phrases: Vec<String>,
    ) -> Result<Started, SuiteError> {
        match last_job(self, project).await? {
            // Another request got here first.
            Some(job) if !job.state.is_finished() => return shown(&job).map(Started::Job),
            Some(job) if job.state != JobState::Succeeded && now_ms() - job.updated_at < RETRY_MS => {
                return Ok(job.error.map_or(Started::Later, Started::Failed));
            }
            _ => {}
        }
        let (state, owner) = (self.clone(), project.to_owned());
        let input = json!({ "project_id": project, "media": media, "sounds": phrases });
        let job = self
            .jobs
            .submit(KIND, Some(project.to_owned()), input, move |ctx| run(state, owner, media, phrases, ctx))
            .await;
        match job {
            Ok(job) => shown(&job).map(Started::Job),
            // A full queue is no reason to refuse what is known already.
            Err(cutroom_core::Error::Busy(_)) => Ok(Started::Later),
            Err(error) => Err(internal(error)),
        }
    }
}

#[cfg(test)]
#[cfg(unix)]
mod tests;
