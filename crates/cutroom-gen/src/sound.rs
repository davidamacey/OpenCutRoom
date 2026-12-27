//! Music and sound effects: what can be asked for, the checks against what a model says it takes, and the job that
//! makes them, imports them with their licence and proposes them on the timeline or adds them as takes.
//!
//! A value the chosen model cannot use is refused with a reason, never dropped, and every limit comes from the model.

use std::{path::PathBuf, time::Duration};

use cutroom_core::{id::mix_name, jobs::CANCEL_GRACE, place::place_sound};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use utoipa::ToSchema;
use uuid::Uuid;

use crate::{
    engine::{HttpEngine, safe_id},
    error::GenError,
    gapfill::{Gap, TimelineView},
    jobs::{DAY, JobControl, JobDeps, PROVIDER, discard, folder, gap_ops, import, ingested, keep_original},
    provider::{Capability, Catalog, GenModel, SoundProgress, abortable, wait_for_sound},
    takes::{NewTake, TakesStore},
};

const PROMPT_CHARS: usize = 2000;
const LYRICS_CHARS: usize = 4000;
const MAX_COUNT: u8 = 4;
/// The engine's longest line about a file.
pub(crate) const FACTS_CHARS: usize = 400;
/// How long telling the server to stop may take: less than the job system leaves a cancelled job.
const STOP: Duration = CANCEL_GRACE.saturating_sub(Duration::from_secs(1));
pub(crate) const IN_THE_BIN: &str = "The sound is in the media bin.";

/// Music or a sound effect.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum SoundKind {
    /// Goes on the track "Music".
    Music,
    /// A sound effect or ambience; goes on the track "Effects".
    SoundEffect,
}

impl SoundKind {
    fn capability(self) -> Capability {
        match self {
            Self::Music => Capability::Music,
            Self::SoundEffect => Capability::SoundEffect,
        }
    }

    /// The word the sound service has for it.
    pub(crate) fn operation(self) -> &'static str {
        match self {
            Self::Music => "music",
            Self::SoundEffect => "sound_effect",
        }
    }

    fn track(self) -> &'static str {
        match self {
            Self::Music => "Music",
            Self::SoundEffect => "Effects",
        }
    }

    fn noun(self) -> &'static str {
        match self {
            Self::Music => "music",
            Self::SoundEffect => "a sound effect",
        }
    }
}

/// A value only some models take.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum SoundOption {
    /// A tempo.
    Bpm,
    /// A musical key.
    Key,
    /// Words to sing.
    Lyrics,
    /// A number that repeats a result.
    Seed,
}

/// The tempos a model takes, in beats per minute.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct TempoRange {
    /// Slowest.
    pub min: u16,
    /// Fastest.
    pub max: u16,
}

/// What a sound model can be asked for, as its server says.
#[derive(Debug, Clone, PartialEq, Serialize, ToSchema)]
pub struct SoundLimits {
    /// Shortest sound, seconds.
    pub min_seconds: f64,
    /// Longest sound, seconds.
    pub max_seconds: f64,
    /// Most versions of one request.
    pub max_count: u8,
    /// Its tempos, when it takes one.
    pub bpm: Option<TempoRange>,
    /// The optional values it takes; any other is refused.
    pub accepts: Vec<SoundOption>,
}

/// The terms a sound is under.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
pub struct SoundLicence {
    /// Its short name, such as `MIT`.
    pub id: String,
    /// Its text, a web address.
    pub url: Option<String>,
    /// Not for anything published or sold.
    pub home_use_only: bool,
}

/// What a person asked for. It is stored with the job.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct SoundParams {
    /// Music or a sound effect.
    pub sound: SoundKind,
    /// What is heard: mood, style and instruments, or the sound itself. 1 to 2000 characters.
    pub prompt: String,
    /// Length. Needed, except for a gap or a take: those are as long as the gap or the clip.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub seconds: Option<f64>,
    /// Model id; the first that takes the request when absent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    /// Tempo (music only). A wish: measure the beats of what comes back.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bpm: Option<u16>,
    /// Musical key, such as `F# minor` (music only).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub key: Option<String>,
    /// Words to sing (music only); instrumental without them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lyrics: Option<String>,
    /// Repeats a result.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub seed: Option<u32>,
    /// Versions to make, 1 (when absent) to 4. More than one cannot be placed: listen, then place the one you like.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub count: Option<u8>,
    /// Propose it from this time (seconds), on the track "Music" or "Effects".
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub at: Option<f64>,
    /// Or propose it in this gap of an audio track.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gap: Option<Gap>,
    /// Or add it as a take of this clip of an audio track.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub clip_id: Option<String>,
    /// The mix `at`, `gap` and `clip_id` belong to; the one open in the editor when absent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub branch: Option<String>,
}

fn invalid<T>(message: impl Into<String>) -> Result<T, GenError> {
    Err(GenError::Invalid(message.into()))
}

pub(crate) fn is_time(at: f64) -> bool {
    (0.0..=DAY).contains(&at)
}

/// `A` to `G`, sharp or flat, then `major` or `minor`.
fn is_key(key: &str) -> bool {
    let Some((note, mode)) = key.split_once(' ') else { return false };
    let mut note = note.chars();
    note.next().is_some_and(|c| ('A'..='G').contains(&c))
        && matches!(note.as_str(), "" | "#" | "b")
        && matches!(mode, "major" | "minor")
}

pub(crate) fn check_mix(branch: Option<&str>) -> Result<(), GenError> {
    if branch.is_some_and(|mix| !mix_name(mix)) { invalid("That is not the name of a mix.") } else { Ok(()) }
}

impl SoundParams {
    fn count(&self) -> u8 {
        self.count.unwrap_or(1)
    }

    /// The optional values asked for, with their names in a sentence.
    fn options(&self) -> impl Iterator<Item = (SoundOption, &'static str)> {
        [
            (self.bpm.is_some(), SoundOption::Bpm, "a tempo"),
            (self.key.is_some(), SoundOption::Key, "a musical key"),
            (self.lyrics.is_some(), SoundOption::Lyrics, "lyrics"),
            (self.seed.is_some(), SoundOption::Seed, "a seed"),
        ]
        .into_iter()
        .filter_map(|(asked, option, name)| asked.then_some((option, name)))
    }

    /// Check everything that can be checked without a network call.
    ///
    /// # Errors
    /// [`GenError::Invalid`].
    pub fn validate(&self) -> Result<(), GenError> {
        if !(1..=PROMPT_CHARS).contains(&self.prompt.trim().chars().count()) {
            return invalid("Describe the sound in 1 to 2000 characters.");
        }
        if let Some((_, name)) = self.options().find(|(option, _)| *option != SoundOption::Seed)
            && self.sound == SoundKind::SoundEffect
        {
            return invalid(format!("Only music takes {name}."));
        }
        if self.key.as_deref().is_some_and(|key| !is_key(key)) {
            return invalid("A key is written as C major or F# minor.");
        }
        if self.lyrics.as_deref().is_some_and(|l| !(1..=LYRICS_CHARS).contains(&l.trim().chars().count())) {
            return invalid("Lyrics are 1 to 4000 characters.");
        }
        if !(1..=MAX_COUNT).contains(&self.count()) {
            return invalid("Ask for 1 to 4 versions.");
        }
        if [self.at.is_some(), self.gap.is_some(), self.clip_id.is_some()].into_iter().filter(|set| *set).count() > 1 {
            return invalid("Choose a time, a gap or a clip, only one of them.");
        }
        if self.count() > 1 && (self.at.is_some() || self.gap.is_some()) {
            return invalid("Only one version can be placed. Make several without a place, then place the best.");
        }
        if self.at.is_some_and(|at| !is_time(at)) {
            return invalid("That time is outside the video.");
        }
        match self.seconds {
            Some(seconds) if !(seconds > 0.0 && seconds <= DAY) => {
                return invalid("The length must be a positive number of seconds.");
            }
            None if self.gap.is_none() && self.clip_id.is_none() => return invalid("Give the length in seconds."),
            _ => {}
        }
        if let Some(clip) = &self.clip_id {
            safe_id(clip, "clip")?;
        }
        if let Some(gap) = &self.gap {
            gap.validate()?;
        }
        check_mix(self.branch.as_deref())
    }
}

/// A sound to make, with only values its model takes.
#[derive(Debug, Clone, PartialEq)]
pub struct SoundRequest {
    /// Music or a sound effect.
    pub sound: SoundKind,
    /// Model id.
    pub model: String,
    /// What is heard.
    pub prompt: String,
    /// Length.
    pub seconds: f64,
    /// Tempo.
    pub bpm: Option<u16>,
    /// Musical key.
    pub key: Option<String>,
    /// Words to sing.
    pub lyrics: Option<String>,
    /// Repeats a result.
    pub seed: Option<u32>,
    /// Versions to make.
    pub count: u8,
}

/// One finished sound on the server.
#[derive(Debug, Clone, PartialEq)]
pub struct MadeSound {
    /// Its id there.
    pub id: String,
    /// The file's extension.
    pub extension: &'static str,
    /// Its measured length.
    pub seconds: f64,
    /// Its measured loudness; silence has none.
    pub loudness_lufs: Option<f64>,
    /// The model's exact version.
    pub revision: String,
    /// The terms it was made under.
    pub licence: SoundLicence,
    /// The seed used.
    pub seed: Option<u32>,
}

/// One sound now in the project's media.
#[derive(Debug, Clone, PartialEq, Serialize, ToSchema)]
pub struct SoundFile {
    /// The imported file.
    pub media_id: String,
    /// The take added, when a clip was given.
    pub take_id: Option<Uuid>,
    /// Measured length.
    pub seconds: f64,
    /// Measured loudness; silence has none.
    pub loudness_lufs: Option<f64>,
    /// Asking again with it repeats the sound.
    pub seed: Option<u32>,
}

/// The result of a `gen_sound` job, in `Job.result`.
#[derive(Debug, Clone, PartialEq, Serialize, ToSchema)]
pub struct SoundResult {
    /// Music or a sound effect.
    pub sound: SoundKind,
    /// The first (often the only) file.
    pub media_id: String,
    /// Every version made.
    pub items: Vec<SoundFile>,
    /// The change to review, when it was placed.
    pub change_id: Option<String>,
    /// The clip the change adds, or the one the takes belong to.
    pub clip_id: Option<String>,
    /// The prompt used.
    pub prompt: String,
    /// The model used.
    pub model: String,
    /// Its exact version.
    pub revision: String,
    /// The terms the sounds are under; also kept with each file.
    pub licence: SoundLicence,
}

/// Where the result goes, checked against the timeline before anything is generated.
enum Target {
    Library,
    Spot(Spot),
    Take { clip_id: String, original: Option<String>, seconds: f64 },
}

/// A place on the timeline.
pub(crate) enum Spot {
    At(f64),
    Gap(Gap),
}

/// A length, and whether it was asked for: only one that follows a gap or a clip may be stretched to fit a model.
#[derive(Clone, Copy)]
enum Length {
    Asked(f64),
    Fitting(f64),
}

async fn target<T: TakesStore>(project: &str, params: &SoundParams, deps: &JobDeps<T>) -> Result<Target, GenError> {
    if let Some(at) = params.at {
        return Ok(Target::Spot(Spot::At(at)));
    }
    if params.gap.is_none() && params.clip_id.is_none() {
        return Ok(Target::Library);
    }
    let head = deps.engine.header(project, params.branch.as_deref()).await?.head;
    let timeline = deps.engine.timeline(project, &head).await?;
    if let Some(gap) = &params.gap {
        gap.free_on(&timeline, "audio")?;
        return Ok(Target::Spot(Spot::Gap(gap.clone())));
    }
    let clip = timeline.tracks.iter().filter(|t| t.kind == "audio").flat_map(|t| &t.clips);
    let clip = clip.filter(|c| c.media_id.is_some()).find(|c| Some(&c.id) == params.clip_id.as_ref());
    let clip = clip.ok_or_else(|| GenError::NotFound("That clip is not on an audio track.".into()))?;
    Ok(Target::Take { clip_id: clip.id.clone(), original: clip.media_id.clone(), seconds: clip.source_span() })
}

/// The length to ask `model` for, once it takes everything else in the request.
fn fits(model: &GenModel, params: &SoundParams, length: Length) -> Result<f64, GenError> {
    let name = &model.name;
    let Some(limits) = &model.limits else {
        return Err(GenError::Unavailable(format!("Hearth does not say what {name} can make.")));
    };
    if let Some((_, what)) = params.options().find(|(option, _)| !limits.accepts.contains(option)) {
        return invalid(format!("{name} does not take {what}."));
    }
    if let (Some(bpm), Some(range)) = (params.bpm, limits.bpm)
        && !(range.min..=range.max).contains(&bpm)
    {
        return invalid(format!("{name} takes a tempo of {} to {}.", range.min, range.max));
    }
    if params.count() > limits.max_count {
        return invalid(format!("{name} makes at most {} versions at once.", limits.max_count));
    }
    let (min, max) = (limits.min_seconds, limits.max_seconds);
    match length {
        Length::Asked(seconds) if !(min..=max).contains(&seconds) => {
            invalid(format!("{name} makes {min} to {max} seconds."))
        }
        Length::Asked(seconds) => Ok(seconds),
        Length::Fitting(seconds) => Ok(seconds.min(max).max(min)),
    }
}

/// The model to use and the length to ask it for: the one named, else the first that takes the request.
fn choose<'a>(catalog: &'a Catalog, params: &SoundParams, length: Length) -> Result<(&'a GenModel, f64), GenError> {
    let need = params.sound.capability();
    if params.model.is_some() {
        let model = catalog.choose(params.model.as_deref(), need)?;
        return Ok((model, fits(model, params, length)?));
    }
    let mut refusal = None;
    for model in catalog.models.iter().filter(|m| m.available && m.capabilities.contains(&need)) {
        match fits(model, params, length) {
            Ok(seconds) => return Ok((model, seconds)),
            Err(why) => refusal = refusal.or(Some(why)),
        }
    }
    Err(refusal.unwrap_or_else(|| catalog.none_for(need)))
}

/// Run a sound job whose request has been checked.
pub(crate) async fn run<T: TakesStore>(
    project: &str,
    params: &SoundParams,
    deps: &JobDeps<T>,
    control: &JobControl,
) -> Result<SoundResult, GenError> {
    let target = target(project, params, deps).await?;
    let catalog = deps.provider.catalog().await?;
    let length = match (params.seconds, &target) {
        (Some(seconds), _) => Length::Asked(seconds),
        (None, Target::Spot(Spot::Gap(gap))) => Length::Fitting(gap.length()),
        (None, Target::Take { seconds, .. }) => Length::Fitting(*seconds),
        (None, _) => return invalid("Give the length in seconds."),
    };
    let (model, seconds) = choose(&catalog, params, length)?;
    let request = SoundRequest {
        sound: params.sound,
        model: model.id.clone(),
        prompt: params.prompt.trim().to_string(),
        seconds,
        bpm: params.bpm,
        key: params.key.clone(),
        lyrics: params.lyrics.clone(),
        seed: params.seed,
        count: params.count(),
    };
    control.step(0.05, "Generating")?;
    let made = make(deps, control, &request).await?;
    let first = made.first().ok_or_else(|| GenError::Upstream("Hearth made no sound.".into()))?;
    let (revision, licence) = (first.revision.clone(), first.licence.clone());

    let sounds: Vec<_> = made.iter().map(|sound| (sound.id.as_str(), sound.extension)).collect();
    let files = download(project, deps, control, &sounds).await?;
    let mut items = add(project, deps, &request, &made, files).await?;
    let media_id = items.first().map(|item| item.media_id.clone()).unwrap_or_default();
    let (mut change_id, mut clip_id) = (None, None);
    match target {
        Target::Library => {}
        Target::Spot(spot) => {
            let duration = ingested(&deps.engine, project, &media_id).await?;
            let on = Placing { project, mix: params.branch.as_deref(), sound: params.sound, media_id: &media_id };
            let placed = place(&deps.engine, on, &spot, duration, params.seconds).await.map_err(kept)?;
            change_id = Some(placed.change_id);
            clip_id = Some(placed.clip_id);
        }
        Target::Take { clip_id: clip, original, .. } => {
            keep_original(&deps.takes, project, &clip, original, control.job_id).await?;
            for item in &mut items {
                let take = NewTake {
                    project: project.to_string(),
                    clip: Some(clip.clone()),
                    media_id: item.media_id.clone(),
                    job: control.job_id,
                    provider: PROVIDER.to_string(),
                    model: Some(request.model.clone()),
                    prompt: request.prompt.clone(),
                };
                item.take_id = Some(deps.takes.insert(take).await?.id);
            }
            clip_id = Some(clip);
        }
    }
    let SoundRequest { sound, prompt, model, .. } = request;
    Ok(SoundResult { sound, media_id, items, change_id, clip_id, prompt, model, revision, licence })
}

/// A refusal of the place says that the sound itself was not lost.
pub(crate) fn kept(error: GenError) -> GenError {
    match error {
        GenError::Invalid(why) => GenError::Invalid(format!("{why} {IN_THE_BIN}")),
        GenError::Refused(why) => GenError::Refused(format!("{why} {IN_THE_BIN}")),
        other => other,
    }
}

/// Have the server make the sounds. When this stops waiting, the server is told to stop as well.
async fn make<T>(deps: &JobDeps<T>, control: &JobControl, request: &SoundRequest) -> Result<Vec<MadeSound>, GenError> {
    let id = deps.provider.start_sound(request).await?;
    let on_state = |state: &SoundProgress| {
        (control.progress)(0.1 + 0.7 * state.fraction.clamp(0.0, 1.0), &state.message);
    };
    let made = wait_for_sound(deps.provider.as_ref(), &id, deps.poll, &on_state, &control.cancel).await;
    if made.is_err() {
        end_on_server(deps, &id).await;
    }
    made
}

/// Tell the server to stop a sound job nobody waits for any more.
pub(crate) async fn end_on_server<T>(deps: &JobDeps<T>, id: &str) {
    match tokio::time::timeout(STOP, deps.provider.cancel_sound(id)).await {
        Ok(Ok(())) => {}
        Ok(Err(error)) => tracing::warn!(%error, "the sound job may still run on the server"),
        Err(_) => tracing::warn!("the server did not confirm in time that the sound job ended"),
    }
}

/// Copy every sound, given by its id on the server and its extension, into the project's folder. A failed or cancelled
/// run leaves nothing behind.
pub(crate) async fn download<T>(
    project: &str,
    deps: &JobDeps<T>,
    control: &JobControl,
    sounds: &[(&str, &str)],
) -> Result<Vec<PathBuf>, GenError> {
    let folder = folder(deps, project).await?;
    let mut files = Vec::with_capacity(sounds.len());
    let mut outcome = Ok(());
    for (id, extension) in sounds {
        let file = folder.join(format!("{}.{extension}", Uuid::new_v4().simple()));
        outcome = abortable(&control.cancel, deps.provider.save_sound(id, &file)).await;
        files.push(file);
        if outcome.is_err() {
            break;
        }
    }
    if let Err(error) = outcome.and_then(|()| control.step(0.9, "Adding to the project")) {
        for file in &files {
            // A download dropped half way leaves its partial file behind.
            discard(&file.with_extension("part")).await;
            discard(file).await;
        }
        return Err(error);
    }
    Ok(files)
}

/// Import the files, each with its licence. After a failure, those the engine did not take are removed.
async fn add<T>(
    project: &str,
    deps: &JobDeps<T>,
    request: &SoundRequest,
    made: &[MadeSound],
    files: Vec<PathBuf>,
) -> Result<Vec<SoundFile>, GenError> {
    let mut items = Vec::with_capacity(files.len());
    let mut left = made.iter().zip(files);
    while let Some((sound, file)) = left.next() {
        let added = async {
            let media_id = import(&deps.engine, project, &file, &request.model, &request.prompt).await?;
            deps.engine.describe(project, &media_id, &facts(request, sound)).await.map_err(|e| {
                GenError::Engine(format!("The licence could not be kept with the sound: {e} {IN_THE_BIN}"))
            })?;
            Ok(media_id)
        };
        match added.await {
            Ok(media_id) => items.push(SoundFile {
                media_id,
                take_id: None,
                seconds: sound.seconds,
                loudness_lufs: sound.loudness_lufs,
                seed: sound.seed,
            }),
            Err(error) => {
                // Without a clear refusal the file stays: the engine may link to it.
                if matches!(error, GenError::Refused(_)) {
                    discard(&file).await;
                }
                for (_, file) in left {
                    discard(&file).await;
                }
                return Err(error);
            }
        }
    }
    Ok(items)
}

/// The line the engine keeps with the file.
fn facts(request: &SoundRequest, sound: &MadeSound) -> String {
    let SoundLicence { id, url, home_use_only } = &sound.licence;
    let address = url.as_ref().map(|url| format!(" ({url})")).unwrap_or_default();
    let terms = if *home_use_only { " For home use only." } else { "" };
    let line = format!("Licence: {id}{address}.{terms} Generated with {}, revision {}.", request.model, sound.revision);
    line.chars().take(FACTS_CHARS).collect()
}

/// A sound in the project's media to propose on the timeline.
#[derive(Clone, Copy)]
pub(crate) struct Placing<'a> {
    pub(crate) project: &'a str,
    pub(crate) mix: Option<&'a str>,
    pub(crate) sound: SoundKind,
    pub(crate) media_id: &'a str,
}

/// A proposed sound.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
pub struct PlacedSound {
    /// The change to review.
    pub change_id: String,
    /// The clip it adds.
    pub clip_id: String,
}

/// Propose the sound at `spot`, no longer than `longest`, on the timeline as it is now.
pub(crate) async fn place(
    engine: &HttpEngine,
    on: Placing<'_>,
    spot: &Spot,
    duration: Option<f64>,
    longest: Option<f64>,
) -> Result<PlacedSound, GenError> {
    let duration = duration.filter(|d| *d > 0.0);
    let duration = duration.ok_or_else(|| GenError::Invalid("That file has no length to place.".into()))?;
    let length = longest.map_or(duration, |longest| longest.min(duration));
    let head = engine.header(on.project, on.mix).await?.head;
    let timeline = engine.whole_timeline(on.project, &head).await?;
    let (ops, at): (Value, f64) = match spot {
        Spot::At(at) => (place_sound(&timeline, on.media_id, *at, length, on.sound.track()).into(), *at),
        Spot::Gap(gap) => {
            let now: TimelineView =
                serde_json::from_value(timeline).map_err(|_| GenError::Engine("The timeline is unreadable.".into()))?;
            gap.free_on(&now, "audio")?;
            let clip_id = format!("clip_{}", Uuid::new_v4().simple());
            (gap_ops(gap, &clip_id, on.media_id, Some(length)), gap.start)
        }
    };
    let clip_id = ops.as_array().and_then(|ops| ops.last()).and_then(|op| op["clip"]["id"].as_str());
    let clip_id = clip_id.unwrap_or_default().to_string();
    let description = format!("Add {} at {at:.1} s", on.sound.noun());
    let change_id = engine.propose(on.project, on.mix, ops, &description).await?;
    Ok(PlacedSound { change_id, clip_id })
}

/// A sound of the project's media to put on the timeline.
#[derive(Debug, Clone, PartialEq, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct PlaceSound {
    /// The media file.
    pub media_id: String,
    /// Which track it goes on: "Music" or "Effects".
    pub sound: SoundKind,
    /// From this time, seconds.
    #[serde(default)]
    pub at: Option<f64>,
    /// Or into this gap of an audio track.
    #[serde(default)]
    pub gap: Option<Gap>,
    /// Cut it to this length; the whole file when absent.
    #[serde(default)]
    pub seconds: Option<f64>,
    /// The mix; the one open in the editor when absent.
    #[serde(default)]
    pub branch: Option<String>,
}

impl PlaceSound {
    /// Propose it as a change to review.
    ///
    /// # Errors
    /// [`GenError::Invalid`] for a wrong request or a gap that is taken, [`GenError::NotReady`] while the engine still
    /// reads the file, else what the engine answers.
    pub async fn propose(self, engine: &HttpEngine, project: &str) -> Result<PlacedSound, GenError> {
        safe_id(project, "project")?;
        safe_id(&self.media_id, "media")?;
        check_mix(self.branch.as_deref())?;
        if self.seconds.is_some_and(|s| !(s > 0.0 && s <= DAY)) {
            return invalid("The length must be a positive number of seconds.");
        }
        let spot = match (self.at, self.gap) {
            (Some(at), None) if is_time(at) => Spot::At(at),
            (Some(_), None) => return invalid("That time is outside the video."),
            (None, Some(gap)) => {
                gap.validate()?;
                Spot::Gap(gap)
            }
            _ => return invalid("Give a time or a gap, one of them."),
        };
        let media = engine.media(project, &self.media_id).await?;
        if media.status.as_deref() == Some("ingesting") {
            return Err(GenError::NotReady("The editor is still reading this file; try again in a moment.".into()));
        }
        let on = Placing { project, mix: self.branch.as_deref(), sound: self.sound, media_id: &self.media_id };
        place(engine, on, &spot, media.duration, self.seconds).await
    }
}

#[cfg(test)]
mod tests;
