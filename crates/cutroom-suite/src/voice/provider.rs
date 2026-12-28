//! The provider of sound tools and narration, and the one cutroom uses: the audio engine for clean and separate,
//! `OpenSpeakers` for voices and narration (the engine has no text to speech).

use std::future::Future;
use std::path::Path;

use serde::{Deserialize, Serialize};
use tokio_util::sync::CancellationToken;

use super::{EngineAudio, OpenSpeakers, VoiceConfig, VoiceError, VoiceLicence};
pub use crate::audio::{Progress, Separation};

/// A voice of one model.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct Voice {
    /// The model that speaks it.
    pub model: String,
    /// The model's name.
    pub model_name: String,
    /// The voice id to send back.
    pub id: String,
    /// The voice's name.
    pub name: String,
    /// BCP-47 code, when known.
    pub language: Option<String>,
    /// Cloned and saved by the owner, not built into the model.
    pub saved: bool,
    /// Longest text the model speaks in one request.
    pub max_chars: usize,
    /// The terms of its model; none when `OpenSpeakers` does not say.
    pub licence: Option<VoiceLicence>,
}

/// Words to speak.
#[derive(Debug, Clone, PartialEq)]
pub struct Speech {
    /// The model.
    pub model: String,
    /// The voice.
    pub voice: String,
    /// The words.
    pub text: String,
    /// BCP-47 code.
    pub language: Option<String>,
    /// 0.5 to 2.
    pub speed: Option<f32>,
}

/// Whether one tool can run, and why not.
#[derive(Debug, Clone, PartialEq, Serialize, utoipa::ToSchema)]
// Generation has a `Capability` too; one name per schema.
#[schema(as = VoiceCapability)]
pub struct Capability {
    /// It can run now.
    pub ready: bool,
    /// Why it cannot, as a sentence for the user.
    pub reason: Option<String>,
}

impl Capability {
    /// Ready.
    #[must_use]
    pub fn yes() -> Self {
        Self { ready: true, reason: None }
    }

    /// Not ready, for this reason.
    #[must_use]
    pub fn no(reason: impl Into<String>) -> Self {
        Self { ready: false, reason: Some(reason.into()) }
    }
}

/// What can run now.
#[derive(Debug, Clone, PartialEq, Serialize, utoipa::ToSchema)]
pub struct Capabilities {
    /// Remove noise.
    pub clean: Capability,
    /// Pull one sound out by describing it.
    pub separate: Capability,
    /// List voices and speak.
    pub narrate: Capability,
}

/// Sound tools and narration.
pub trait AudioProvider: Send + Sync {
    /// What can run now.
    fn capabilities(&self) -> impl Future<Output = Capabilities> + Send;

    /// Writes `input` without its noise to `out` (WAV). `strength` 0 to 1; `None` is all of it.
    fn clean(
        &self,
        input: &Path,
        strength: Option<f32>,
        out: &Path,
        progress: Progress<'_>,
        cancel: &CancellationToken,
    ) -> impl Future<Output = Result<(), VoiceError>> + Send;

    /// Writes the sound `what` describes to `sound`, and the rest to `rest` when given (both WAV). Returns the seed
    /// that ran.
    fn separate(
        &self,
        input: &Path,
        what: &Separation<'_>,
        sound: &Path,
        rest: Option<&Path>,
        progress: Progress<'_>,
        cancel: &CancellationToken,
    ) -> impl Future<Output = Result<u64, VoiceError>> + Send;

    /// Every voice that can speak now, sorted by model and voice id.
    fn voices(&self) -> impl Future<Output = Result<Vec<Voice>, VoiceError>> + Send;

    /// The terms of a voice model; none when it does not say.
    fn licence(&self, model: &str) -> impl Future<Output = Result<Option<VoiceLicence>, VoiceError>> + Send;

    /// Writes `speech` to `out` (WAV).
    fn narrate(
        &self,
        speech: &Speech,
        out: &Path,
        progress: Progress<'_>,
        cancel: &CancellationToken,
    ) -> impl Future<Output = Result<(), VoiceError>> + Send;
}

/// The audio engine plus `OpenSpeakers`, built from the settings.
#[derive(Debug)]
pub struct SuiteAudio {
    engine: Option<EngineAudio>,
    speakers: Option<OpenSpeakers>,
}

const ENGINE: &str = "The audio engine";
const SPEAKERS: &str = "OpenSpeakers";

impl SuiteAudio {
    /// The services the settings name.
    ///
    /// # Errors
    /// [`VoiceError`] when a configured address is not usable.
    pub fn new(config: &VoiceConfig) -> Result<Self, VoiceError> {
        Ok(Self {
            engine: config.audio_engine.clone().map(EngineAudio::new).transpose()?,
            speakers: config.speakers.clone().map(OpenSpeakers::new).transpose()?,
        })
    }

    fn engine(&self) -> Result<&EngineAudio, VoiceError> {
        self.engine.as_ref().ok_or(VoiceError::NotConfigured(ENGINE))
    }

    fn speakers(&self) -> Result<&OpenSpeakers, VoiceError> {
        self.speakers.as_ref().ok_or(VoiceError::NotConfigured(SPEAKERS))
    }
}

impl AudioProvider for SuiteAudio {
    async fn capabilities(&self) -> Capabilities {
        let (clean, separate) = match self.engine() {
            Err(e) => (Capability::no(e.to_string()), Capability::no(e.to_string())),
            Ok(engine) => engine.capabilities().await,
        };
        let narrate = match self.speakers() {
            Err(e) => Capability::no(e.to_string()),
            Ok(speakers) => match speakers.voices().await {
                Err(e) => Capability::no(e.to_string()),
                Ok(voices) if voices.is_empty() => Capability::no("OpenSpeakers has no voice ready."),
                Ok(_) => Capability::yes(),
            },
        };
        Capabilities { clean, separate, narrate }
    }

    async fn clean(
        &self,
        input: &Path,
        strength: Option<f32>,
        out: &Path,
        progress: Progress<'_>,
        cancel: &CancellationToken,
    ) -> Result<(), VoiceError> {
        self.engine()?.denoise(input, strength, out, progress, cancel).await
    }

    async fn separate(
        &self,
        input: &Path,
        what: &Separation<'_>,
        sound: &Path,
        rest: Option<&Path>,
        progress: Progress<'_>,
        cancel: &CancellationToken,
    ) -> Result<u64, VoiceError> {
        self.engine()?.separate(input, what, sound, rest, progress, cancel).await
    }

    async fn voices(&self) -> Result<Vec<Voice>, VoiceError> {
        self.speakers()?.voices().await
    }

    async fn licence(&self, model: &str) -> Result<Option<VoiceLicence>, VoiceError> {
        self.speakers()?.licence(model).await
    }

    async fn narrate(
        &self,
        speech: &Speech,
        out: &Path,
        progress: Progress<'_>,
        cancel: &CancellationToken,
    ) -> Result<(), VoiceError> {
        self.speakers()?.synthesize(speech, out, progress, cancel).await
    }
}
