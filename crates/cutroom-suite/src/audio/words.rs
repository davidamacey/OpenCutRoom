//! Transcription as a job, for a named client: those have no HTTP route.

use std::path::Path;

use tokio_util::sync::CancellationToken;

use super::abilities::Ability;
use super::client::Engine;
use super::proto::{AsrFamily, AsrOptions, AsrTask, JobResult, OnUnsupported, SubmitRequest, Vad};
use super::{EngineError, Progress};
use crate::voice::extract::SPEECH_HZ;

/// The model name that means "the engine's own choice" on its HTTP route.
const DEFAULT_MODEL: &str = "whisper-1";
/// The languages whose word times the engine can measure again on the sound (its `word_align` models).
const ALIGNED: [&str; 1] = ["en"];

/// Speech to transcribe.
#[derive(Clone, Copy, Debug)]
pub struct Listening<'a> {
    /// The sound: 16 kHz mono WAV.
    pub wav: &'a Path,
    /// ISO 639-1 code; `None` lets the engine hear it.
    pub language: Option<&'a str>,
    /// Text the recogniser is primed with.
    pub prompt: Option<&'a str>,
    /// The engine's id of a model; `None` for its own choice.
    pub model: Option<&'a str>,
}

impl Engine {
    /// The words of `heard`, with times; measured again on the sound when the engine can.
    ///
    /// # Errors
    /// [`EngineError`].
    pub async fn words(
        &self,
        heard: Listening<'_>,
        progress: Progress<'_>,
        cancel: &CancellationToken,
    ) -> Result<JobResult, EngineError> {
        self.require(Ability::Words)?;
        let shared = self.share()?.copy(heard.wav, SPEECH_HZ).await?;
        let mut required_features = vec![Ability::Words.feature().to_owned()];
        let mut align_languages = Vec::new();
        if self.missing(Ability::WordTimes).is_none() {
            required_features.push(Ability::WordTimes.feature().to_owned());
            align_languages = ALIGNED.map(str::to_owned).to_vec();
        }
        let request = SubmitRequest {
            job_id: uuid::Uuid::new_v4().to_string(),
            file_ref: uuid::Uuid::new_v4().to_string(),
            source: Some(shared.source.clone()),
            asr: Some(AsrOptions {
                family: AsrFamily::Auto.into(),
                model: heard.model.filter(|model| *model != DEFAULT_MODEL).unwrap_or_default().to_owned(),
                on_unsupported: OnUnsupported::Reroute.into(),
                language: heard.language.unwrap_or_default().to_owned(),
                task: AsrTask::Transcribe.into(),
                vad: Some(Vad { enabled: true, ..Default::default() }),
                initial_prompt: heard.prompt.unwrap_or_default().to_owned(),
                word_timestamps: true,
                align_languages,
                ..Default::default()
            }),
            priority: self.priority(),
            required_features,
            ..Default::default()
        };
        self.run_job(request, progress, cancel).await
    }
}
