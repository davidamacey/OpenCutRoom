//! What a generation server can do, and the loop that waits for a video.

use std::{future::Future, path::Path, pin::Pin, time::Duration};

use serde::{Deserialize, Serialize};
use tokio::time::Instant;
use tokio_util::sync::CancellationToken;
use utoipa::ToSchema;

use crate::{
    error::GenError,
    library::{AddSound, ImportState, ImportedSound, LibrarySounds, SoundSearch},
    sound::{Licence, MadeSound, SoundLimits, SoundRequest},
};

/// A boxed future, so a provider can be used as `Arc<dyn GenerationProvider>`.
pub type BoxFuture<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

/// One thing a model (and its provider) can do.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum Capability {
    /// Video from words.
    T2v,
    /// Video from words and a first picture.
    I2v,
    /// A video that also ends on a given picture.
    LastFrame,
    /// A picture from words.
    Image,
    /// Editing a picture.
    ImageEdit,
    /// Music from words.
    Music,
    /// A sound effect or ambience from words.
    SoundEffect,
}

/// What kind of thing a model makes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum ModelKind {
    /// Makes pictures.
    Image,
    /// Makes video clips.
    Video,
    /// Makes music or sound effects.
    Sound,
}

/// A model the generation server lists, with the choices the page offers for it.
#[derive(Debug, Clone, PartialEq, Serialize, ToSchema)]
pub struct GenModel {
    /// The id sent back when generating.
    pub id: String,
    /// The name shown.
    pub name: String,
    /// Image, video or sound.
    pub kind: ModelKind,
    /// What it can do through this provider.
    pub capabilities: Vec<Capability>,
    /// False when the server says it cannot run it.
    pub available: bool,
    /// The server's state word (`stopped`, `ready`, ...).
    pub state: String,
    /// Why it is unavailable, if the server says.
    pub reason: Option<String>,
    /// One line about the model.
    pub summary: Option<String>,
    /// What it is good for.
    pub best_for: Option<String>,
    /// Sizes to offer, `WxH`; none for a sound model.
    pub sizes: Vec<String>,
    /// The size used when none is asked for; a sound has none.
    pub default_size: Option<String>,
    /// Clip length used when none is asked for (video only).
    pub default_seconds: Option<f64>,
    /// Longest clip it makes (video and sound).
    pub max_seconds: Option<f64>,
    /// What a sound model can be asked for, as its server says (sound only).
    pub limits: Option<SoundLimits>,
    /// The terms it is under; none when its server does not say.
    pub licence: Option<Licence>,
}

/// The models of a generation server at one moment.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Catalog {
    /// Image, video and sound models.
    pub models: Vec<GenModel>,
    /// The chat model that can rewrite prompts, when one is reachable.
    pub chat_model: Option<String>,
}

impl Catalog {
    /// The model to use: the requested one, else the first available one that has `need`.
    ///
    /// # Errors
    /// When the requested model is missing, unavailable or lacks `need`, or no model has it.
    pub fn choose(&self, requested: Option<&str>, need: Capability) -> Result<&GenModel, GenError> {
        let Some(id) = requested else {
            return self
                .models
                .iter()
                .find(|m| m.available && m.capabilities.contains(&need))
                .ok_or_else(|| self.none_for(need));
        };
        let model = self
            .models
            .iter()
            .find(|m| m.id == id)
            .ok_or_else(|| GenError::Invalid(format!("Hearth has no model called {id}.")))?;
        if !model.available {
            let why = model.reason.as_deref().unwrap_or("Hearth says so");
            return Err(GenError::Unavailable(format!("Hearth's {} is not available: {why}.", model.name)));
        }
        if !model.capabilities.contains(&need) {
            return Err(GenError::Invalid(format!("{} cannot do this.", model.name)));
        }
        Ok(model)
    }

    /// Why no model can do `need`: the reason of one that could, when the server gives one.
    pub(crate) fn none_for(&self, need: Capability) -> GenError {
        let mut able = self.models.iter().filter(|m| m.capabilities.contains(&need));
        GenError::Unavailable(match able.find_map(|m| m.reason.as_ref().map(|why| (m, why))) {
            Some((model, why)) => format!("Hearth's {} is not available: {why}.", model.name),
            None if matches!(need, Capability::Music | Capability::SoundEffect) => {
                "Hearth has no music or sound model. They come from OpenSoundRoom, set up in Hearth.".into()
            }
            None => "Hearth has no model for this right now.".into(),
        })
    }
}

/// A picture to make.
#[derive(Debug, Clone, PartialEq)]
pub struct ImageRequest {
    /// Model id.
    pub model: String,
    /// What to draw.
    pub prompt: String,
    /// `WxH`.
    pub size: String,
}

/// A picture or frame held in memory.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Picture {
    /// The file's bytes.
    pub bytes: Vec<u8>,
    /// Its MIME type.
    pub content_type: String,
}

impl Picture {
    /// The file extension for the content type, from the bytes when the type is unknown.
    #[must_use]
    pub fn extension(&self) -> &'static str {
        match self.content_type.as_str() {
            "image/jpeg" => "jpg",
            "image/webp" => "webp",
            _ => "png",
        }
    }
}

/// A video to make.
#[derive(Debug, Clone, PartialEq)]
pub struct VideoRequest {
    /// Model id.
    pub model: String,
    /// What happens in the clip.
    pub prompt: String,
    /// Clip length.
    pub seconds: f64,
    /// `WxH`.
    pub size: String,
    /// The first frame, for image-to-video.
    pub first_frame: Option<Picture>,
    /// The picture to end on; only for a model with [`Capability::LastFrame`].
    pub last_frame: Option<Picture>,
}

/// A picture shown to the chat model beside a request, with the words that say what it is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Shown {
    /// What the picture is.
    pub label: &'static str,
    /// The picture.
    pub picture: Picture,
}

/// Where a video job stands on the server.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VideoState {
    /// Waiting for the model.
    Queued,
    /// Being made.
    Running,
    /// Ready to download.
    Completed,
    /// The server gave up, with its reason.
    Failed(String),
}

/// How far a sound job is, as the server says.
#[derive(Debug, Clone, PartialEq)]
pub struct SoundProgress {
    /// 0 to 1.
    pub fraction: f64,
    /// The server's line about it, such as what it waits for.
    pub message: String,
}

/// One answer to "is it done?".
#[derive(Debug, Clone, PartialEq)]
pub enum Polled<S, T> {
    /// Not yet.
    Waiting(S),
    /// Yes, with what was made.
    Done(T),
    /// The server gave up, with its reason.
    Failed(String),
}

/// Where a sound job stands on the server.
pub type SoundState = Polled<SoundProgress, Vec<MadeSound>>;

/// A generation server.
pub trait GenerationProvider: Send + Sync {
    /// Everything this provider can ask its server for.
    fn capabilities(&self) -> &'static [Capability];
    /// The models on offer now.
    fn catalog(&self) -> BoxFuture<'_, Result<Catalog, GenError>>;
    /// Make one picture.
    fn image<'a>(&'a self, request: &'a ImageRequest) -> BoxFuture<'a, Result<Picture, GenError>>;
    /// Queue a video; returns the server's id for it.
    fn start_video<'a>(&'a self, request: &'a VideoRequest) -> BoxFuture<'a, Result<String, GenError>>;
    /// Where the video stands.
    fn video_state<'a>(&'a self, id: &'a str) -> BoxFuture<'a, Result<VideoState, GenError>>;
    /// Copy a finished video to `target` (no partial file is left there).
    fn save_video<'a>(&'a self, id: &'a str, target: &'a Path) -> BoxFuture<'a, Result<(), GenError>>;
    /// Queue music or a sound effect; returns the server's id for the job.
    fn start_sound<'a>(&'a self, request: &'a SoundRequest) -> BoxFuture<'a, Result<String, GenError>>;
    /// Where the sound job stands.
    fn sound_state<'a>(&'a self, id: &'a str) -> BoxFuture<'a, Result<SoundState, GenError>>;
    /// End the sound job on the server, also in the middle of its work.
    fn cancel_sound<'a>(&'a self, id: &'a str) -> BoxFuture<'a, Result<(), GenError>>;
    /// Copy one finished sound, named by [`MadeSound::id`], to `target` (no partial file is left there).
    fn save_sound<'a>(&'a self, id: &'a str, target: &'a Path) -> BoxFuture<'a, Result<(), GenError>>;
    /// Whether sounds can be searched for and added now; else the reason.
    fn library_ready(&self) -> BoxFuture<'_, Result<(), GenError>>;
    /// Search one library of free sounds and music. The words leave the house.
    fn search_sounds<'a>(&'a self, search: &'a SoundSearch) -> BoxFuture<'a, Result<LibrarySounds, GenError>>;
    /// Have the server fetch one library sound; returns its id for the job. [`Self::cancel_sound`] ends it and
    /// [`Self::save_sound`] copies the file.
    fn start_import<'a>(&'a self, sound: &'a AddSound) -> BoxFuture<'a, Result<String, GenError>>;
    /// Where that job stands.
    fn import_state<'a>(&'a self, id: &'a str) -> BoxFuture<'a, Result<ImportState, GenError>>;
    /// Ask the chat model for a better prompt. A model that takes no pictures is asked without them.
    fn rewrite<'a>(
        &'a self,
        model: &'a str,
        system: &'a str,
        user: &'a str,
        pictures: &'a [Shown],
    ) -> BoxFuture<'a, Result<String, GenError>>;
}

/// How long, how often and how patiently a job on the server is polled.
#[derive(Debug, Clone, Copy)]
pub struct PollPolicy {
    /// Time between polls.
    pub interval: Duration,
    /// The whole wait, queue included.
    pub deadline: Duration,
    /// Failed polls in a row before giving up.
    pub max_failures: u32,
}

impl Default for PollPolicy {
    /// Every 5 s for up to an hour: a Hearth video may wait behind four others.
    fn default() -> Self {
        Self { interval: Duration::from_secs(5), deadline: Duration::from_secs(60 * 60), max_failures: 6 }
    }
}

/// Poll until the video is complete. Cancelling only stops polling: Hearth has no cancel route for a video.
///
/// # Errors
/// As [`wait_for_sound`].
pub async fn wait_for_video(
    provider: &dyn GenerationProvider,
    id: &str,
    policy: PollPolicy,
    on_state: &(dyn Fn(&VideoState) + Send + Sync),
    cancel: &CancellationToken,
) -> Result<(), GenError> {
    let ask = || async {
        Ok(match provider.video_state(id).await? {
            VideoState::Completed => Polled::Done(()),
            VideoState::Failed(reason) => Polled::Failed(reason),
            state => Polled::Waiting(state),
        })
    };
    wait("video", ask, policy, on_state, cancel).await
}

/// Poll until the sounds are made. Cancelling only stops polling; the caller ends the job on the server.
///
/// # Errors
/// [`GenError::Cancelled`], [`GenError::TimedOut`], the server's failure, or the last poll error.
pub async fn wait_for_sound(
    provider: &dyn GenerationProvider,
    id: &str,
    policy: PollPolicy,
    on_state: &(dyn Fn(&SoundProgress) + Send + Sync),
    cancel: &CancellationToken,
) -> Result<Vec<MadeSound>, GenError> {
    wait("sound", || provider.sound_state(id), policy, on_state, cancel).await
}

/// Poll until a library sound is on the server, as [`wait_for_sound`] does.
///
/// # Errors
/// As [`wait_for_sound`].
pub(crate) async fn wait_for_import(
    provider: &dyn GenerationProvider,
    id: &str,
    policy: PollPolicy,
    on_state: &(dyn Fn(&SoundProgress) + Send + Sync),
    cancel: &CancellationToken,
) -> Result<ImportedSound, GenError> {
    wait("sound", || provider.import_state(id), policy, on_state, cancel).await
}

async fn wait<S, T, F: Future<Output = Result<Polled<S, T>, GenError>>>(
    what: &str,
    ask: impl Fn() -> F,
    policy: PollPolicy,
    on_state: &(dyn Fn(&S) + Send + Sync),
    cancel: &CancellationToken,
) -> Result<T, GenError> {
    let end = Instant::now() + policy.deadline;
    let mut failures = 0;
    loop {
        match abortable(cancel, ask()).await {
            Ok(Polled::Done(made)) => return Ok(made),
            Ok(Polled::Failed(reason)) => return Err(GenError::Upstream(reason)),
            Ok(Polled::Waiting(state)) => {
                failures = 0;
                on_state(&state);
            }
            // Only a server that may answer next time is asked again.
            Err(error @ (GenError::Upstream(_) | GenError::TimedOut(_))) => {
                failures += 1;
                if failures >= policy.max_failures {
                    return Err(error);
                }
                tracing::warn!(what, %error, "poll failed");
            }
            Err(error) => return Err(error),
        }
        if Instant::now() >= end {
            return Err(GenError::TimedOut(format!("Hearth did not finish the {what} in time.")));
        }
        abortable(cancel, async {
            tokio::time::sleep(policy.interval).await;
            Ok(())
        })
        .await?;
    }
}

/// Run `work`, dropping it as soon as `cancel` fires.
///
/// # Errors
/// [`GenError::Cancelled`], else what `work` returns.
pub(crate) async fn abortable<T>(
    cancel: &CancellationToken,
    work: impl Future<Output = Result<T, GenError>>,
) -> Result<T, GenError> {
    tokio::select! {
        biased;
        () = cancel.cancelled() => Err(GenError::Cancelled),
        done = work => done,
    }
}

#[cfg(test)]
mod tests;
