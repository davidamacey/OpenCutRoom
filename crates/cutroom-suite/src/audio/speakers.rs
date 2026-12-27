//! Who speaks when, for a whole recording. Transcription reads a long recording in windows, and each window numbers
//! its speakers afresh, so the speakers always come from one call over the whole file.

use std::collections::HashMap;
use std::path::Path;
use std::time::Duration;

use reqwest::StatusCode;
use serde::{Deserialize, Serialize};
use tokio::time::Instant;
use tokio_util::sync::CancellationToken;

use super::abilities::Ability;
use super::client::{Engine, PATIENCE, pause};
use super::proto::{AsrFamily, AsrOptions, DiarizationOptions, SubmitRequest};
use super::{EngineConfig, EngineError, Progress};
use crate::voice::extract::{self, Heard, SPEECH_HZ};

/// The longest the engine may take over one recording: its own deadline for a job.
const TRANSCRIPTION: Duration = Duration::from_secs(6 * 3600);
/// The wait after a busy answer that names none.
const RETRY_WAIT: Duration = Duration::from_secs(5);

/// One speaker's turn, as Scarlet's `SpeakerTurn` has it.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Turn {
    /// Seconds.
    pub start: f64,
    /// Seconds.
    pub end: f64,
    /// The speaker, from 1.
    pub speaker: u32,
}

/// A recording to listen to.
#[derive(Clone, Copy, Debug)]
pub struct Recording<'a> {
    /// The `ffmpeg` program.
    pub ffmpeg: &'a Path,
    /// Its file.
    pub file: &'a Path,
    /// The sound of the file that is heard.
    pub heard: Heard,
    /// A folder for the sound on its way to an engine that shares none.
    pub work_dir: &'a Path,
}

/// Turns in time order, with the engine's labels numbered as they are first heard.
fn numbered(labelled: impl IntoIterator<Item = (f64, f64, String)>) -> Vec<Turn> {
    let mut labelled: Vec<_> =
        labelled.into_iter().filter(|(start, end, _)| start.is_finite() && end.is_finite() && end > start).collect();
    labelled.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut numbers = HashMap::new();
    let turn = |(start, end, label): (f64, f64, String)| {
        let next = u32::try_from(numbers.len()).unwrap_or(u32::MAX).saturating_add(1);
        Turn { start: start.max(0.0), end, speaker: *numbers.entry(label).or_insert(next) }
    };
    labelled.into_iter().map(turn).collect()
}

/// The turns of a whole recording.
///
/// # Errors
/// [`EngineError`] when the engine cannot say; Scarlet's own analysis can then.
pub async fn speakers(
    config: &EngineConfig,
    recording: Recording<'_>,
    progress: Progress<'_>,
    cancel: &CancellationToken,
) -> Result<Vec<Turn>, EngineError> {
    let engine = Engine::connect(config).await?;
    engine.require(Ability::Speakers)?;
    if engine.takes_files() {
        engine.speakers_by_job(recording, progress, cancel).await
    } else {
        speakers_over_http(&engine, recording, progress, cancel).await
    }
}

async fn cut(recording: Recording<'_>, out: &Path, cancel: &CancellationToken) -> Result<(), EngineError> {
    use crate::voice::VoiceError;
    match extract::speech(recording.ffmpeg, recording.file, out, recording.heard, cancel).await {
        Ok(()) => Ok(()),
        Err(VoiceError::Cancelled) => Err(EngineError::Cancelled),
        Err(VoiceError::Io(error)) => Err(EngineError::Io(error)),
        Err(VoiceError::Extract(message)) => Err(EngineError::Extract(message)),
        Err(other) => Err(EngineError::Extract(other.to_string())),
    }
}

impl Engine {
    async fn speakers_by_job(
        &self,
        recording: Recording<'_>,
        progress: Progress<'_>,
        cancel: &CancellationToken,
    ) -> Result<Vec<Turn>, EngineError> {
        let shared = self.share()?.file(SPEECH_HZ).await?;
        cut(recording, shared.path(), cancel).await?;
        // Recognition off, no words of our own: a job that only listens for speakers.
        let request = SubmitRequest {
            job_id: uuid::Uuid::new_v4().to_string(),
            file_ref: uuid::Uuid::new_v4().to_string(),
            source: Some(shared.source.clone()),
            asr: Some(AsrOptions { family: AsrFamily::External.into(), ..Default::default() }),
            diarization: Some(DiarizationOptions { enabled: true, ..Default::default() }),
            priority: self.priority(),
            required_features: vec![Ability::Speakers.feature().into()],
            ..Default::default()
        };
        let result = self.run_job(request, progress, cancel).await?;
        Ok(numbered(result.diarize_records.into_iter().map(|r| (r.start_s, r.end_s, r.speaker))))
    }
}

#[derive(Deserialize)]
struct Verbose {
    segments: Vec<Segment>,
}

#[derive(Deserialize)]
struct Segment {
    start: f64,
    end: f64,
    speaker: Option<String>,
}

fn busy_for(answer: &reqwest::Response) -> Option<Duration> {
    if !matches!(answer.status(), StatusCode::TOO_MANY_REQUESTS | StatusCode::SERVICE_UNAVAILABLE) {
        return None;
    }
    let named = answer.headers().get(reqwest::header::RETRY_AFTER).and_then(|value| value.to_str().ok()?.parse().ok());
    Some(named.map_or(RETRY_WAIT, Duration::from_secs))
}

/// The same from one `diarize=true` transcription of the whole file, for an engine reached over HTTP alone. The engine
/// stops the work when the connection closes.
async fn speakers_over_http(
    engine: &Engine,
    recording: Recording<'_>,
    progress: Progress<'_>,
    cancel: &CancellationToken,
) -> Result<Vec<Turn>, EngineError> {
    tokio::fs::create_dir_all(recording.work_dir).await?;
    let wav = tempfile::Builder::new().suffix(".wav").tempfile_in(recording.work_dir)?.into_temp_path();
    cut(recording, &wav, cancel).await?;
    progress(0.1, "Listening for who speaks");
    let url = engine.config.http()?;
    let client = cutroom_core::net::client_builder(&url).connect_timeout(Duration::from_secs(5)).timeout(TRANSCRIPTION);
    let client = client.build().map_err(EngineError::unreachable)?;
    let secret = engine.config.secret().await?;
    let start = Instant::now();
    loop {
        let form = reqwest::multipart::Form::new()
            .part("file", reqwest::multipart::Part::file(&wav).await?.file_name("recording.wav"))
            .text("model", "whisper-1")
            .text("response_format", "verbose_json")
            .text("diarize", "true");
        let mut request = client.post(format!("{url}/v1/audio/transcriptions")).multipart(form);
        if let Some(secret) = &secret {
            request = request.bearer_auth(secret.expose());
        }
        let answer = tokio::select! {
            () = cancel.cancelled() => return Err(EngineError::Cancelled),
            answer = request.send() => answer.map_err(EngineError::unreachable)?,
        };
        match (answer.status(), busy_for(&answer)) {
            (_, Some(wait)) if start.elapsed() + wait <= PATIENCE => pause(wait, cancel).await?,
            (_, Some(_)) => return Err(EngineError::Busy),
            (StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN, None) => return Err(EngineError::KeyRefused),
            (status, None) if !status.is_success() => {
                return Err(EngineError::failed(&format!("it answered {}.", status.as_u16())));
            }
            _ => {
                let verbose: Verbose =
                    answer.json().await.map_err(|_| EngineError::failed("its answer could not be read."))?;
                let labelled = verbose.segments.into_iter().filter_map(|s| Some((s.start, s.end, s.speaker?)));
                return Ok(numbered(labelled));
            }
        }
    }
}
