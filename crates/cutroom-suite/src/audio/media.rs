//! The engine's calls on one file: noise removal, separation and loudness.

use std::path::Path;

use tokio_util::sync::CancellationToken;
use tonic::{Request, Status, Streaming};

use super::abilities::Ability;
use super::client::{Engine, next, when_free};
use super::error::retry_after;
use super::files::Incoming;
use super::proto::{AudioExportFormat, AudioPart, DenoiseRequest, LoudnessRequest, SeparateRequest};
use super::{EngineError, Progress};

/// The longest a call on one file may run in the engine.
const DEADLINE: std::time::Duration = std::time::Duration::from_secs(3600);

/// How loud a file is (EBU R 128).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Loudness {
    /// Integrated loudness, LUFS; `None` for silence.
    pub integrated_lufs: Option<f64>,
    /// Highest true peak, dBTP; `None` for digital silence.
    pub true_peak_dbtp: Option<f64>,
}

fn timed<T>(message: T) -> Request<T> {
    let mut request = Request::new(message);
    request.set_timeout(DEADLINE);
    request
}

/// The next message of a file's stream. The call is not made again once it has begun, so a busy answer here ends it.
async fn part<T>(stream: &mut Streaming<T>, cancel: &CancellationToken) -> Result<Option<T>, EngineError> {
    let ended = |status: Status| {
        if retry_after(&status).is_some() { EngineError::Busy } else { EngineError::from_status(&status) }
    };
    next(stream, cancel).await?.map_err(ended)
}

impl Engine {
    /// Writes `input` without its noise to `out` (WAV). `strength` 0 to 1; `None` is all of it.
    ///
    /// # Errors
    /// [`EngineError`].
    pub async fn denoise(
        &self,
        input: &Path,
        strength: Option<f32>,
        out: &Path,
        progress: Progress<'_>,
        cancel: &CancellationToken,
    ) -> Result<(), EngineError> {
        self.require(Ability::Clean)?;
        let shared = self.share()?.copy(input, 0).await?;
        let message = DenoiseRequest {
            file_ref: uuid::Uuid::new_v4().to_string(),
            source: Some(shared.source.clone()),
            audio_format: AudioExportFormat::Wav.into(),
            priority: self.priority(),
            required_features: vec![Ability::Clean.feature().into()],
            strength,
            ..Default::default()
        };
        let media = self.media()?;
        let call = || {
            let (mut media, request) = (media.clone(), timed(message.clone()));
            async move { media.denoise(request).await }
        };
        let mut stream = when_free(cancel, call).await?;
        let mut file = Incoming::create(out).await?;
        while let Some(part) = part(&mut stream, cancel).await? {
            match part.fraction {
                Some(fraction) => progress(fraction, "Removing noise"),
                None => file.take(&part.data, part.last, part.bytes, &part.sha256).await?,
            }
        }
        file.finished()
    }

    /// Writes the sound `prompt` describes to `sound`, and what is left to `rest` when given (both WAV).
    ///
    /// # Errors
    /// [`EngineError`].
    pub async fn separate(
        &self,
        input: &Path,
        prompt: &str,
        sound: &Path,
        rest: Option<&Path>,
        progress: Progress<'_>,
        cancel: &CancellationToken,
    ) -> Result<(), EngineError> {
        self.require(Ability::Separate)?;
        let shared = self.share()?.copy(input, 0).await?;
        let message = SeparateRequest {
            file_ref: uuid::Uuid::new_v4().to_string(),
            source: Some(shared.source.clone()),
            prompt: prompt.to_owned(),
            residual: rest.is_some(),
            audio_format: AudioExportFormat::Wav.into(),
            priority: self.priority(),
            required_features: vec![Ability::Separate.feature().into()],
            ..Default::default()
        };
        let media = self.media()?;
        let call = || {
            let (mut media, request) = (media.clone(), timed(message.clone()));
            async move { media.separate(request).await }
        };
        let mut stream = when_free(cancel, call).await?;
        let mut target = Incoming::create(sound).await?;
        let mut residual = match rest {
            Some(path) => Some(Incoming::create(path).await?),
            None => None,
        };
        while let Some(part) = part(&mut stream, cancel).await? {
            if let Some(fraction) = part.fraction {
                progress(fraction, "Separating the sound");
                continue;
            }
            let file = match (part.part(), residual.as_mut()) {
                (AudioPart::Target, _) => &mut target,
                (AudioPart::Residual, Some(residual)) => residual,
                _ => return Err(EngineError::failed("it sent a file that was not asked for.")),
            };
            file.take(&part.data, part.last, part.bytes, &part.sha256).await?;
        }
        target.finished()?;
        residual.as_ref().map_or(Ok(()), Incoming::finished)
    }

    /// Measures the loudness of `input`.
    ///
    /// # Errors
    /// [`EngineError`].
    pub async fn loudness(&self, input: &Path, cancel: &CancellationToken) -> Result<Loudness, EngineError> {
        self.require(Ability::Loudness)?;
        let shared = self.share()?.copy(input, 0).await?;
        let message = LoudnessRequest {
            file_ref: uuid::Uuid::new_v4().to_string(),
            source: Some(shared.source.clone()),
            required_features: vec![Ability::Loudness.feature().into()],
            ..Default::default()
        };
        let media = self.media()?;
        let call = || {
            let (mut media, request) = (media.clone(), timed(message.clone()));
            async move { media.loudness(request).await }
        };
        let answer = when_free(cancel, call).await?;
        Ok(Loudness { integrated_lufs: answer.integrated_lufs, true_peak_dbtp: answer.true_peak_dbtp })
    }
}
