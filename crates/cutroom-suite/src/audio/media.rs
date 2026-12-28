//! The engine's calls on one file: noise removal, separation and loudness.

use std::path::Path;

use serde::{Deserialize, Serialize};
use tokio_util::sync::CancellationToken;
use tonic::Request;

use super::abilities::Ability;
use super::client::{Engine, Patience, next, when_free};
use super::files::Incoming;
use super::proto::{AudioExportFormat, AudioPart, DenoiseRequest, DenoiseResponse, LoudnessRequest, SeparateRequest};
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

/// How much work the engine puts into a separation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(rename_all = "snake_case")]
#[schema(as = SeparatePreset)]
pub enum Preset {
    /// The quickest.
    Fast,
    /// The engine's default.
    Balanced,
    /// The most work.
    Best,
}

impl Preset {
    fn name(self) -> &'static str {
        match self {
            Self::Fast => "fast",
            Self::Balanced => "balanced",
            Self::Best => "best",
        }
    }
}

/// What to separate, and how.
#[derive(Debug, Clone, Copy)]
pub struct Separation<'a> {
    /// The sound to keep, in English.
    pub prompt: &'a str,
    /// The engine's default when `None`.
    pub preset: Option<Preset>,
    /// Repeats the run that reported it; the engine draws one when `None`.
    pub seed: Option<u64>,
}

fn timed<T>(message: T) -> Request<T> {
    let mut request = Request::new(message);
    request.set_timeout(DEADLINE);
    request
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
        // An engine before contract 1.23 takes the call and only then finds its card full, and any engine can lose the
        // card in the middle of the work, so the whole file is asked for again.
        let mut patience = Patience::new();
        'file: loop {
            let mut stream = patience.call(cancel, call).await?;
            let mut file = Incoming::create(out).await?;
            loop {
                match next(&mut stream, cancel).await? {
                    Ok(Some(DenoiseResponse { fraction: Some(fraction), .. })) => progress(fraction, "Removing noise"),
                    Ok(Some(part)) => file.take(&part.data, part.last, part.bytes, &part.sha256).await?,
                    Ok(None) => return file.finished(),
                    Err(status) => {
                        patience.wait(&status, cancel).await?;
                        continue 'file;
                    }
                }
            }
        }
    }

    /// Writes the sound `what` describes to `sound`, and what is left to `rest` when given (both WAV). Returns the
    /// seed that ran.
    ///
    /// # Errors
    /// [`EngineError`].
    pub async fn separate(
        &self,
        input: &Path,
        what: &Separation<'_>,
        sound: &Path,
        rest: Option<&Path>,
        progress: Progress<'_>,
        cancel: &CancellationToken,
    ) -> Result<u64, EngineError> {
        self.require(Ability::Separate)?;
        let shared = self.share()?.copy(input, 0).await?;
        let message = SeparateRequest {
            file_ref: uuid::Uuid::new_v4().to_string(),
            source: Some(shared.source.clone()),
            prompt: what.prompt.to_owned(),
            preset: what.preset.map(Preset::name).unwrap_or_default().to_owned(),
            seed: what.seed,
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
        let mut patience = Patience::new();
        'files: loop {
            let mut stream = patience.call(cancel, call).await?;
            let mut target = Incoming::create(sound).await?;
            let mut residual = match rest {
                Some(path) => Some(Incoming::create(path).await?),
                None => None,
            };
            let mut seed = 0;
            loop {
                let part = match next(&mut stream, cancel).await? {
                    Ok(Some(part)) => part,
                    Ok(None) => break,
                    Err(status) => {
                        patience.wait(&status, cancel).await?;
                        continue 'files;
                    }
                };
                if let Some(fraction) = part.fraction {
                    progress(fraction, "Separating the sound");
                    continue;
                }
                if part.last {
                    seed = part.seed;
                }
                let file = match (part.part(), residual.as_mut()) {
                    (AudioPart::Target, _) => &mut target,
                    (AudioPart::Residual, Some(residual)) => residual,
                    _ => return Err(EngineError::failed("it sent a file that was not asked for.")),
                };
                file.take(&part.data, part.last, part.bytes, &part.sha256).await?;
            }
            target.finished()?;
            residual.as_ref().map_or(Ok(()), Incoming::finished)?;
            return Ok(seed);
        }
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
