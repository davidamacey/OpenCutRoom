//! Sound and narration: clean or separate a clip's sound with the audio engine, and add narration with
//! `OpenSpeakers`.
//!
//! - [`AudioProvider`] is the seam: [`SuiteAudio`] serves clean and separate from the audio engine (gRPC) and
//!   voices and narration from `OpenSpeakers`, which the engine does not offer.
//! - [`run_voice_job`] is the body of every voice job; the server runs it on its job runner.
//! - [`router`] is the HTTP surface, generic over [`VoiceState`], which the server implements.

pub mod audio_engine;
pub mod edit;
pub mod error;
pub mod extract;
mod http;
pub mod jobs;
pub mod licence;
pub mod openspeakers;
pub mod project;
pub mod provider;
pub mod routes;
#[cfg(test)]
mod tests;

pub use audio_engine::EngineAudio;
pub use error::VoiceError;
pub use jobs::{Keep, VoiceJob, Words, preview_path, run_voice_job, run_with};
pub use licence::VoiceLicence;
pub use openspeakers::{OpenSpeakers, SpeakersConfig};
pub use project::ProjectEngine;
pub use provider::{AudioProvider, Capabilities, Capability, Separation, Speech, SuiteAudio, Voice};
pub use routes::{VoiceState, router};

use std::fmt;
use std::path::PathBuf;

use crate::audio::EngineConfig;

/// A key or token. Its `Debug` output is redacted.
#[derive(Clone, PartialEq, Eq)]
pub struct Secret(String);

impl Secret {
    /// Wraps a secret; an empty string is no secret.
    #[must_use]
    pub fn new(value: impl Into<String>) -> Option<Self> {
        let value = value.into();
        (!value.trim().is_empty()).then(|| Self(value.trim().to_owned()))
    }

    /// The value, for an `Authorization` header only.
    #[must_use]
    pub fn expose(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for Secret {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Secret(<redacted>)")
    }
}

/// What the voice routes and jobs need, read from the settings when they are used.
#[derive(Debug, Clone)]
pub struct VoiceConfig {
    /// cutroom's data folder; work files live under `voice/` in it.
    pub data_dir: PathBuf,
    /// The `ffmpeg` program.
    pub ffmpeg: PathBuf,
    /// Scarlet's editing engine; `None` while it is down.
    pub project_engine: Option<ProjectEngineAddress>,
    /// The audio engine (the same one that transcribes).
    pub audio_engine: Option<EngineConfig>,
    /// `OpenSpeakers`.
    pub speakers: Option<SpeakersConfig>,
}

/// Where Scarlet's editing engine listens.
#[derive(Debug, Clone)]
pub struct ProjectEngineAddress {
    /// `http://127.0.0.1:<port>`.
    pub base_url: String,
    /// The editor token.
    pub token: Secret,
}
