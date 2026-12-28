//! Noise removal and separation by the audio engine, as the voice jobs use them: the shared client ([`crate::audio`])
//! with this module's errors.

use std::path::Path;

use tokio_util::sync::CancellationToken;

use super::VoiceError;
use super::provider::{Capability, Progress};
use crate::audio::{Ability, Engine, EngineConfig, Separation};

/// The engine the settings name.
#[derive(Debug)]
pub struct EngineAudio(EngineConfig);

impl EngineAudio {
    /// A client for the configured engine.
    ///
    /// # Errors
    /// [`VoiceError::NotConfigured`] when an address is not usable.
    pub fn new(config: EngineConfig) -> Result<Self, VoiceError> {
        config.http()?;
        config.grpc()?;
        Ok(Self(config))
    }

    /// Whether clean and separate can run now.
    pub async fn capabilities(&self) -> (Capability, Capability) {
        match Engine::connect(&self.0).await {
            Err(e) => (Capability::no(e.to_string()), Capability::no(e.to_string())),
            Ok(engine) => {
                let of = |ability| engine.missing(ability).map_or_else(Capability::yes, Capability::no);
                (of(Ability::Clean), of(Ability::Separate))
            }
        }
    }

    /// Removes the noise of `input` into `out`.
    ///
    /// # Errors
    /// [`VoiceError`] when the engine cannot or does not answer.
    pub async fn denoise(
        &self,
        input: &Path,
        strength: Option<f32>,
        out: &Path,
        progress: Progress<'_>,
        cancel: &CancellationToken,
    ) -> Result<(), VoiceError> {
        Ok(Engine::connect(&self.0).await?.denoise(input, strength, out, progress, cancel).await?)
    }

    /// Separates the sound `what` describes from `input`; returns the seed that ran.
    ///
    /// # Errors
    /// [`VoiceError`] when the engine cannot or does not answer.
    pub async fn separate(
        &self,
        input: &Path,
        what: &Separation<'_>,
        sound: &Path,
        rest: Option<&Path>,
        progress: Progress<'_>,
        cancel: &CancellationToken,
    ) -> Result<u64, VoiceError> {
        Ok(Engine::connect(&self.0).await?.separate(input, what, sound, rest, progress, cancel).await?)
    }
}
