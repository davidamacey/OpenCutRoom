//! The generation job: pick a model, make the file, put it in the data folder, import it into the project, and record
//! it as a take or propose it into a gap. The server's job system runs [`run`] and stores [`GenJob`] with the job.
//! Sound has its own steps, in [`crate::sound`].

use std::{
    path::{Path, PathBuf},
    sync::Arc,
    time::Duration,
};

use cutroom_core::id::mix_name;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tokio_util::sync::CancellationToken;
use utoipa::ToSchema;
use uuid::Uuid;

use crate::{
    engine::{HttpEngine, safe_id},
    error::GenError,
    gapfill::{ClipView, Gap, frame_at},
    library::{self, AddSound, AddedSound},
    prompt::rewrite_messages,
    provider::{
        Capability, GenModel, GenerationProvider, ImageRequest, Picture, PollPolicy, Shown, VideoRequest, VideoState,
        abortable, wait_for_video,
    },
    sound::{self, SoundParams, SoundResult},
    takes::{NewTake, ORIGINAL, TakesStore},
};

const IMAGE_KIND: &str = "gen_image";
const VIDEO_KIND: &str = "gen_video";
const SOUND_KIND: &str = "gen_sound";
/// Not `gen_`: nothing is generated, so it is not in the Generate page's queue.
const LIBRARY_KIND: &str = "library_sound";
/// The provider recorded with a generated take.
pub(crate) const PROVIDER: &str = "hearth";
const PROMPT_CHARS: usize = 4000;
pub(crate) const DAY: f64 = 86_400.0;
/// How far a clip's length may be from its gap's and still meet the next shot.
const LENGTH_SLACK: f64 = 0.05;
/// How long the engine may take to read an imported file.
const INGEST: Duration = Duration::from_secs(5 * 60);

/// Where the first frame of an image-to-video clip comes from.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct FromFrame {
    /// A source file; `time` is then seconds within it.
    pub media_id: Option<String>,
    /// A timeline version; the head when absent. Only without `media_id`.
    pub version: Option<String>,
    /// Seconds.
    pub time: f64,
}

/// What a person asked for. It is stored with the job, so a retry sends it again unchanged.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize, ToSchema)]
pub struct GenParams {
    /// What to make.
    pub prompt: String,
    /// `WxH`; the model's default when absent.
    pub size: Option<String>,
    /// Model id; the first that can when absent.
    pub model: Option<String>,
    /// Clip length (video only).
    pub seconds: Option<f64>,
    /// First frame (video only).
    pub from_frame: Option<FromFrame>,
    /// The picture to lead into (video only); used by a model that can end on it.
    pub to_frame: Option<FromFrame>,
    /// Have the chat model rewrite the prompt first.
    #[serde(default)]
    pub enhance: bool,
    /// Add the result as a take of this clip.
    pub clip_id: Option<String>,
    /// Lay the result into this gap, as a change to review.
    pub gap: Option<Gap>,
    /// The mix `clip_id`, `gap` and a frame of the cut belong to; the one open in the editor when absent.
    pub branch: Option<String>,
}

/// What to generate, with its request.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", content = "params", rename_all = "snake_case")]
pub enum GenWork {
    /// A picture.
    Image(GenParams),
    /// A video clip.
    Video(GenParams),
    /// Music or a sound effect.
    Sound(SoundParams),
    /// A sound of a free library, fetched rather than made.
    LibrarySound(AddSound),
}

/// One generation to run. It is the stored input of the job.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(from = "StoredJob")]
pub struct GenJob {
    /// The engine project.
    pub project_id: String,
    /// The kind and the request.
    #[serde(flatten)]
    pub work: GenWork,
}

/// A job's input as the store may hold it.
#[derive(Deserialize)]
#[serde(untagged)]
enum StoredJob {
    /// Written up to 0.1.1, when there were only pictures and video.
    Flagged { project_id: String, video: bool, params: GenParams },
    Kinds {
        project_id: String,
        #[serde(flatten)]
        work: GenWork,
    },
}

impl From<StoredJob> for GenJob {
    fn from(stored: StoredJob) -> Self {
        match stored {
            StoredJob::Flagged { project_id, video, params } => {
                Self { project_id, work: if video { GenWork::Video(params) } else { GenWork::Image(params) } }
            }
            StoredJob::Kinds { project_id, work } => Self { project_id, work },
        }
    }
}

/// A picture or video job.
#[derive(Clone, Copy)]
struct Visual<'a> {
    project_id: &'a str,
    video: bool,
    params: &'a GenParams,
}

impl GenJob {
    /// Every job kind of this crate, for the server to register a lane for.
    pub const KINDS: [&'static str; 4] = [IMAGE_KIND, VIDEO_KIND, SOUND_KIND, LIBRARY_KIND];

    /// The job kind.
    #[must_use]
    pub fn kind(&self) -> &'static str {
        match self.work {
            GenWork::Image(_) => IMAGE_KIND,
            GenWork::Video(_) => VIDEO_KIND,
            GenWork::Sound(_) => SOUND_KIND,
            GenWork::LibrarySound(_) => LIBRARY_KIND,
        }
    }

    /// Check everything that can be checked without a network call.
    ///
    /// # Errors
    /// [`GenError::Invalid`].
    pub fn validate(&self) -> Result<(), GenError> {
        safe_id(&self.project_id, "project")?;
        match &self.work {
            GenWork::Image(params) => Visual { project_id: &self.project_id, video: false, params }.validate(),
            GenWork::Video(params) => Visual { project_id: &self.project_id, video: true, params }.validate(),
            GenWork::Sound(params) => params.validate(),
            GenWork::LibrarySound(sound) => sound.validate(),
        }
    }
}

impl Visual<'_> {
    fn validate(&self) -> Result<(), GenError> {
        let invalid = |message: &str| Err(GenError::Invalid(message.to_string()));
        let p = self.params;
        let length = p.prompt.trim().chars().count();
        if length == 0 || length > PROMPT_CHARS {
            return invalid("Write a prompt of 1 to 4000 characters.");
        }
        if p.size.as_deref().is_some_and(|s| !is_size(s)) {
            return invalid("A size is written as width x height, such as 960x544.");
        }
        if p.seconds.is_some_and(|s| !(s.is_finite() && s > 0.0 && s <= 600.0)) {
            return invalid("The length must be a positive number of seconds.");
        }
        if !self.video && (p.seconds.is_some() || p.from_frame.is_some() || p.to_frame.is_some()) {
            return invalid("A picture has no length, first frame or last frame.");
        }
        if p.clip_id.is_some() && p.gap.is_some() {
            return invalid("Choose a clip to add a take to, or a gap to fill, not both.");
        }
        if p.branch.as_deref().is_some_and(|mix| !mix_name(mix)) {
            return invalid("That is not the name of a mix.");
        }
        if let Some(clip) = &p.clip_id {
            safe_id(clip, "clip")?;
        }
        for frame in p.from_frame.iter().chain(&p.to_frame) {
            if !(frame.time >= 0.0 && frame.time <= DAY) {
                return invalid("The frame time is outside the video.");
            }
            for (id, what) in [(&frame.media_id, "media"), (&frame.version, "version")] {
                if let Some(id) = id {
                    safe_id(id, what)?;
                }
            }
        }
        if let Some(gap) = &p.gap {
            gap.validate()?;
        }
        Ok(())
    }
}

/// `WxH` with sides of 32 to 8192 pixels.
fn is_size(size: &str) -> bool {
    size.split_once('x')
        .is_some_and(|(w, h)| [w, h].iter().all(|side| side.parse::<u32>().is_ok_and(|n| (32..=8192).contains(&n))))
}

/// Takes progress from 0 to 1 and a short line about the step.
pub type ProgressFn = Box<dyn Fn(f64, &str) + Send + Sync>;

/// The job system's side of a running job.
pub struct JobControl {
    /// The job's public id, recorded on its take.
    pub job_id: Option<Uuid>,
    /// Report progress.
    pub progress: ProgressFn,
    /// Fires when the person cancels. A sound is then ended on the server too; Hearth has no such route for the
    /// others, so their result is discarded.
    pub cancel: CancellationToken,
}

impl JobControl {
    pub(crate) fn step(&self, progress: f64, message: &str) -> Result<(), GenError> {
        if self.cancel.is_cancelled() {
            return Err(GenError::Cancelled);
        }
        (self.progress)(progress, message);
        Ok(())
    }
}

/// What a job works with.
pub struct JobDeps<T> {
    /// The generation server.
    pub provider: Arc<dyn GenerationProvider>,
    /// The engine.
    pub engine: HttpEngine,
    /// The takes repository.
    pub takes: T,
    /// cutroom's data folder; files go to `generated/<project>/` under it.
    pub data_dir: PathBuf,
    /// Video and sound polling.
    pub poll: PollPolicy,
}

/// The result of a picture or video job.
#[derive(Debug, Clone, PartialEq, Serialize, ToSchema)]
pub struct GenOutput {
    /// The imported file.
    pub media_id: String,
    /// The prompt used, after any rewrite.
    pub prompt: String,
    /// The model used.
    pub model: String,
    /// The clip the result belongs to, for a take or a filled gap.
    pub clip_id: Option<String>,
    /// The take added.
    pub take_id: Option<Uuid>,
    /// The change to review, when a gap was filled.
    pub change_id: Option<String>,
}

/// The result of a job, stored with it.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(untagged)]
pub enum GenResult {
    /// Of a picture or video.
    Visual(GenOutput),
    /// Of music or a sound effect.
    Sound(SoundResult),
    /// Of a sound from a free library.
    LibrarySound(AddedSound),
}

/// Where the result goes, checked against the timeline before anything is generated.
enum Placement {
    Library,
    Take { clip: ClipView },
    Gap { gap: Gap, context: String },
}

/// Run one job.
///
/// # Errors
/// The reason, in one sentence; [`GenError::Cancelled`] when it was cancelled.
pub async fn run<T: TakesStore>(job: &GenJob, deps: &JobDeps<T>, control: &JobControl) -> Result<GenResult, GenError> {
    job.validate()?;
    control.step(0.02, "Checking")?;
    let project_id = job.project_id.as_str();
    let (video, params) = match &job.work {
        GenWork::Image(params) => (false, params),
        GenWork::Video(params) => (true, params),
        GenWork::Sound(params) => return sound::run(project_id, params, deps, control).await.map(GenResult::Sound),
        GenWork::LibrarySound(sound) => {
            return library::run(project_id, sound, deps, control).await.map(GenResult::LibrarySound);
        }
    };
    run_visual(&Visual { project_id, video, params }, deps, control).await.map(GenResult::Visual)
}

async fn run_visual<T: TakesStore>(
    job: &Visual<'_>,
    deps: &JobDeps<T>,
    control: &JobControl,
) -> Result<GenOutput, GenError> {
    let mut params = job.params.clone();
    let placement = place(job, deps, &mut params).await?;
    // Kept for the rewrite: a model that starts from no picture drops `from_frame` below.
    let around = (params.from_frame.clone(), params.to_frame.clone());
    let catalog = deps.provider.catalog().await?;
    let mut need = match (job.video, params.from_frame.is_some()) {
        (false, _) => Capability::Image,
        (true, false) => Capability::T2v,
        (true, true) => Capability::I2v,
    };
    let model = match catalog.choose(params.model.as_deref(), need) {
        // The gap's start frame was our idea: a model that cannot start from a picture still fills it from words.
        Err(_) if job.params.from_frame.is_none() && need == Capability::I2v => {
            params.from_frame = None;
            need = Capability::T2v;
            catalog.choose(params.model.as_deref(), need)?
        }
        chosen => chosen?,
    };
    if !deps.provider.capabilities().contains(&need) {
        return Err(GenError::Unavailable("This generation server cannot do that.".into()));
    }
    let prompt = if params.enhance {
        let chat = catalog.chat_model.as_deref();
        let chat = chat.ok_or_else(|| GenError::Unavailable("No chat model can improve the prompt now.".into()))?;
        let context = match &placement {
            Placement::Gap { context, .. } => Some(context.as_str()),
            _ => None,
        };
        let (system, user) = rewrite_messages(job.video, &params.prompt, context);
        let ends = params.from_frame.is_some() && ends_on_it(deps, model, &params);
        let pictures = match &around {
            (before, Some(after)) if job.video && !ends => {
                let mix = params.branch.as_deref();
                neighbouring(&deps.engine, job.project_id, mix, before.as_ref(), after).await?
            }
            _ => Vec::new(),
        };
        abortable(&control.cancel, deps.provider.rewrite(chat, system, &user, &pictures)).await?
    } else {
        params.prompt.trim().to_string()
    };
    control.step(0.05, "Generating")?;

    let folder = folder(deps, job.project_id).await?;
    let file = make(job, deps, control, model, &params, &prompt, &folder).await?;
    if let Err(cancelled) = control.step(0.9, "Adding to the project") {
        discard(&file).await;
        return Err(cancelled);
    }

    let media_id = match import(&deps.engine, job.project_id, &file, &model.id, &prompt).await {
        Ok(media_id) => media_id,
        Err(refused @ GenError::Refused(_)) => {
            discard(&file).await;
            return Err(refused);
        }
        // Without a clear answer the file stays: the engine may link to it.
        Err(unsure) => return Err(unsure),
    };
    let mut output =
        GenOutput { media_id, prompt, model: model.id.clone(), clip_id: None, take_id: None, change_id: None };
    record(job, deps, control.job_id, placement, &mut output).await?;
    Ok(output)
}

/// Check the target and, for a gap, take the start frame and length from the timeline.
async fn place<T: TakesStore>(
    job: &Visual<'_>,
    deps: &JobDeps<T>,
    params: &mut GenParams,
) -> Result<Placement, GenError> {
    let project = job.project_id;
    let mix = params.branch.as_deref();
    if let Some(clip_id) = &params.clip_id {
        let head = deps.engine.header(project, mix).await?.head;
        let timeline = deps.engine.timeline(project, &head).await?;
        let clip = timeline.clip(clip_id).filter(|c| c.media_id.is_some());
        let clip = clip.ok_or_else(|| GenError::NotFound("That clip is not on the timeline.".into()))?;
        return Ok(Placement::Take { clip: clip.clone() });
    }
    let Some(gap) = params.gap.clone() else { return Ok(Placement::Library) };
    let header = deps.engine.header(project, mix).await?;
    // The version the first frame comes from, so both read one state of the cut.
    let timeline = deps.engine.timeline(project, &header.head).await?;
    let around = gap.neighbours(&timeline)?;
    if job.video {
        params.seconds.get_or_insert(gap.length());
        let cut = |time| FromFrame { media_id: None, version: Some(header.head.clone()), time };
        params.from_frame = params.from_frame.take().or_else(|| gap.start_frame_time(around, header.fps).map(cut));
        params.to_frame = params.to_frame.take().or_else(|| gap.end_frame_time(around).map(cut));
    }
    Ok(Placement::Gap { context: around.describe(), gap })
}

/// The frames on both sides of the clip, for a prompt writer whose video model cannot be given the second.
async fn neighbouring(
    engine: &HttpEngine,
    project: &str,
    mix: Option<&str>,
    before: Option<&FromFrame>,
    after: &FromFrame,
) -> Result<Vec<Shown>, GenError> {
    let mut shown = Vec::new();
    if let Some(before) = before {
        let picture = frame(engine, project, mix, before).await?;
        shown.push(Shown { label: "The last frame of the shot before the clip:", picture });
    }
    let picture = frame(engine, project, mix, after).await?;
    shown.push(Shown { label: "The first frame of the shot after it:", picture });
    Ok(shown)
}

/// The clip length to ask for, within what the model makes.
fn length(model: &GenModel, params: &GenParams) -> f64 {
    params.seconds.or(model.default_seconds).unwrap_or(5.0).min(model.max_seconds.unwrap_or(f64::MAX))
}

/// Whether the model can end on a picture and the clip will still end there: one shorter or longer than its gap is
/// placed short of the next shot, or cut before its last frame.
fn ends_on_it<T: TakesStore>(deps: &JobDeps<T>, model: &GenModel, params: &GenParams) -> bool {
    deps.provider.capabilities().contains(&Capability::LastFrame)
        && model.capabilities.contains(&Capability::LastFrame)
        && params.gap.as_ref().is_none_or(|gap| (length(model, params) - gap.length()).abs() <= LENGTH_SLACK)
}

/// A frame of a source file or of the edited video.
async fn frame(engine: &HttpEngine, project: &str, mix: Option<&str>, from: &FromFrame) -> Result<Picture, GenError> {
    if let Some(media) = &from.media_id {
        return engine.media_frame(project, media, from.time).await;
    }
    let header = engine.header(project, mix).await?;
    let version = from.version.as_deref().unwrap_or(&header.head);
    engine.timeline_frame(project, version, frame_at(from.time, header.fps)).await
}

/// Generate the file into `folder`. A failed or cancelled run leaves nothing behind.
async fn make<T: TakesStore>(
    job: &Visual<'_>,
    deps: &JobDeps<T>,
    control: &JobControl,
    model: &GenModel,
    params: &GenParams,
    prompt: &str,
    folder: &Path,
) -> Result<PathBuf, GenError> {
    let size = params.size.clone().or_else(|| model.default_size.clone()).unwrap_or_default();
    let name = Uuid::new_v4().simple().to_string();
    if !job.video {
        let request = ImageRequest { model: model.id.clone(), prompt: prompt.to_string(), size };
        let picture = abortable(&control.cancel, deps.provider.image(&request)).await?;
        let file = folder.join(format!("{name}.{}", picture.extension()));
        tokio::fs::write(&file, &picture.bytes).await?;
        return Ok(file);
    }
    let first_frame = match &params.from_frame {
        Some(from) => Some(frame(&deps.engine, job.project_id, params.branch.as_deref(), from).await?),
        None => None,
    };
    let seconds = length(model, params);
    let last_frame = match &params.to_frame {
        Some(to) if first_frame.is_some() && ends_on_it(deps, model, params) => {
            Some(frame(&deps.engine, job.project_id, params.branch.as_deref(), to).await?)
        }
        _ => None,
    };
    let request =
        VideoRequest { model: model.id.clone(), prompt: prompt.to_string(), seconds, size, first_frame, last_frame };
    let video = deps.provider.start_video(&request).await?;
    control.step(0.1, "Waiting for the video model")?;
    let on_state = |state: &VideoState| {
        let (progress, message) = match state {
            VideoState::Queued => (0.1, "Waiting for the video model"),
            _ => (0.3, "Making the video"),
        };
        (control.progress)(progress, message);
    };
    wait_for_video(deps.provider.as_ref(), &video, deps.poll, &on_state, &control.cancel).await?;
    let file = folder.join(format!("{name}.mp4"));
    if let Err(error) = abortable(&control.cancel, deps.provider.save_video(&video, &file)).await {
        // A download dropped half way leaves its partial file behind.
        discard(&file.with_extension("part")).await;
        return Err(error);
    }
    Ok(file)
}

/// `generated/<project>/` in the data folder, made when it is missing.
pub(crate) async fn folder<T>(deps: &JobDeps<T>, project: &str) -> Result<PathBuf, GenError> {
    let folder = deps.data_dir.join("generated").join(safe_id(project, "project")?);
    tokio::fs::create_dir_all(&folder).await?;
    Ok(folder)
}

pub(crate) async fn discard(file: &Path) {
    match tokio::fs::remove_file(file).await {
        Err(error) if error.kind() != std::io::ErrorKind::NotFound => {
            tracing::warn!(%error, "could not remove a discarded generation");
        }
        _ => {}
    }
}

/// A file name a person can recognise: the start of the prompt.
fn media_name(prompt: &str, file: &Path) -> String {
    let kept: String =
        prompt.chars().filter(|c| c.is_alphanumeric() || " -_".contains(*c)).take(48).collect::<String>();
    let words = kept.split_whitespace().collect::<Vec<_>>().join(" ");
    let extension = file.extension().and_then(|e| e.to_str()).unwrap_or("bin");
    format!("Generated {words}.{extension}")
}

pub(crate) async fn import(
    engine: &HttpEngine,
    project: &str,
    file: &Path,
    model: &str,
    prompt: &str,
) -> Result<String, GenError> {
    let path = std::path::absolute(file)?;
    let body = json!({ "path": path, "name": media_name(prompt, file), "importId": Uuid::new_v4().to_string(),
        "provenance": { "by": "agent", "name": "OpenCutRoom generate", "model": model, "prompt": prompt } });
    engine.import(project, &body).await
}

/// Wait until the engine has read the file, and return its length (`None` for a picture).
pub(crate) async fn ingested(engine: &HttpEngine, project: &str, media: &str) -> Result<Option<f64>, GenError> {
    let end = tokio::time::Instant::now() + INGEST;
    loop {
        let info = engine.media(project, media).await?;
        match info.status.as_deref() {
            Some("failed") => return Err(GenError::Engine("The engine could not read the generated file.".into())),
            Some("ingesting") if tokio::time::Instant::now() < end => {
                tokio::time::sleep(Duration::from_secs(1)).await;
            }
            Some("ingesting") => return Err(GenError::TimedOut("The engine did not finish reading the file.".into())),
            _ => return Ok(info.duration),
        }
    }
}

/// Record the result as a take, after proposing it into its gap when there is one.
async fn record<T: TakesStore>(
    job: &Visual<'_>,
    deps: &JobDeps<T>,
    job_id: Option<Uuid>,
    placement: Placement,
    output: &mut GenOutput,
) -> Result<(), GenError> {
    let project = job.project_id;
    let (clip_id, original) = match placement {
        Placement::Library => return Ok(()),
        Placement::Take { clip } => (clip.id, clip.media_id),
        Placement::Gap { gap, .. } => {
            let duration = ingested(&deps.engine, job.project_id, &output.media_id).await?;
            let clip_id = format!("clip_{}", Uuid::new_v4().simple());
            let ops = gap_ops(&gap, &clip_id, &output.media_id, duration);
            let description = format!("Fill the gap at {:.1} s with a generated clip", gap.start);
            output.change_id =
                Some(deps.engine.propose(project, job.params.branch.as_deref(), ops, &description).await?);
            (clip_id, None)
        }
    };
    keep_original(&deps.takes, project, &clip_id, original, job_id).await?;
    let take = NewTake {
        project: project.to_string(),
        clip: Some(clip_id.clone()),
        media_id: output.media_id.clone(),
        job: job_id,
        provider: PROVIDER.to_string(),
        model: Some(output.model.clone()),
        prompt: output.prompt.clone(),
    };
    output.take_id = Some(deps.takes.insert(take).await?.id);
    output.clip_id = Some(clip_id);
    Ok(())
}

/// Before a clip's first generated take, keep the file it shows so it can be chosen again.
pub(crate) async fn keep_original<T: TakesStore>(
    takes: &T,
    project: &str,
    clip_id: &str,
    original: Option<String>,
    job: Option<Uuid>,
) -> Result<(), GenError> {
    let Some(media_id) = original else { return Ok(()) };
    if !takes.list(project.to_string(), clip_id.to_string(), None, 1).await?.items.is_empty() {
        return Ok(());
    }
    let original = NewTake {
        project: project.to_string(),
        clip: Some(clip_id.to_string()),
        media_id,
        job,
        provider: ORIGINAL.to_string(),
        model: None,
        prompt: String::new(),
    };
    takes.insert(original).await.map(drop)
}

/// The op that puts a file into a gap: the whole gap, or the whole file when it is shorter.
pub(crate) fn gap_ops(gap: &Gap, clip_id: &str, media_id: &str, duration: Option<f64>) -> Value {
    let out = duration.filter(|d| *d > 0.0).map_or(gap.length(), |d| gap.length().min(d));
    json!([{ "op": "addClip", "trackId": gap.track_id, "clip": { "id": clip_id, "kind": "media", "mediaId": media_id,
        "timelineIn": gap.start, "sourceIn": 0, "sourceOut": out, "label": "Generated" } }])
}

#[cfg(test)]
mod tests;
