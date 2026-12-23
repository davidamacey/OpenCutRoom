//! Sound and narration (`cutroom_suite::voice`): the audio engine and `OpenSpeakers` from the settings, jobs on the
//! job runner.

use std::path::PathBuf;
use std::time::Duration;

use cutroom_core::{JobFailure, JobKind};
use cutroom_suite::voice::{
    self, AudioEngineConfig, ProjectEngineAddress, SpeakersConfig, VoiceConfig, VoiceError, VoiceJob, VoiceState,
};
use serde_json::Value;

use crate::state::AppState;

/// One job of each kind at a time (they share the audio engine's GPU), each up to an hour.
pub fn register(jobs: &cutroom_core::Jobs) {
    for name in VoiceJob::KINDS {
        jobs.register(JobKind { name, concurrency: 1, timeout: Duration::from_secs(60 * 60) });
    }
}

/// What the voice routes and jobs use, from the settings in effect and the engine as it is now.
#[must_use]
pub fn config(state: &AppState) -> VoiceConfig {
    let settings = state.settings.get();
    let project_engine = state.engine.ready().and_then(|ready| {
        voice::Secret::new(ready.editor_token.expose())
            .map(|token| ProjectEngineAddress { base_url: ready.base_url(), token })
    });
    let audio_engine = match (&settings.transcribe_url, &settings.audio_share_dir, &settings.audio_engine_share_dir) {
        (Some(url), Some(share), Some(engine_share)) => Some(AudioEngineConfig {
            http_url: url.clone(),
            grpc_url: settings.audio_grpc_url.clone(),
            secret: settings.transcribe_key.as_ref().and_then(|k| voice::Secret::new(k.expose())),
            share_dir: PathBuf::from(share),
            engine_share_dir: engine_share.clone(),
        }),
        _ => None,
    };
    let speakers = settings.openspeakers_url.clone().map(|url| SpeakersConfig {
        url,
        key: settings.openspeakers_key.as_ref().and_then(|k| voice::Secret::new(k.expose())),
    });
    VoiceConfig {
        data_dir: state.config.data_dir.clone(),
        ffmpeg: state.config.ffmpeg.clone(),
        project_engine,
        audio_engine,
        speakers,
    }
}

async fn run(state: AppState, job: VoiceJob, ctx: cutroom_core::JobContext) -> Result<Value, JobFailure> {
    let progress = ctx.progress.clone();
    let report = move |fraction: f64, step: &str| progress.set(fraction, Some(step.to_owned()));
    voice::run_voice_job(&config(&state), &job, &ctx.cancel, &report).await.map_err(JobFailure::from)
}

impl VoiceState for AppState {
    fn voice_config(&self) -> impl Future<Output = Result<VoiceConfig, VoiceError>> + Send {
        std::future::ready(Ok(config(self)))
    }

    async fn submit_voice_job(&self, job: VoiceJob) -> Result<Value, VoiceError> {
        let input = serde_json::to_value(&job).map_err(|e| VoiceError::Internal(e.to_string()))?;
        let project = job.project().map(str::to_owned);
        let state = self.clone();
        let queued = self.jobs.submit(job.kind(), project, input, move |ctx| run(state, job, ctx)).await;
        match queued {
            Ok(job) => serde_json::to_value(job).map_err(|e| VoiceError::Internal(e.to_string())),
            Err(cutroom_core::Error::Busy(why)) => Err(VoiceError::Unavailable(format!("Busy: {why}."))),
            Err(other) => Err(VoiceError::Internal(other.to_string())),
        }
    }
}
