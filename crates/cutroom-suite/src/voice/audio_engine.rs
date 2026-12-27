//! The audio engine's clean and separate calls: gRPC over the engine's internal network, with its internal secret.
//! The engine reads audio only from its scratch root, so the input goes through a folder both sides mount.
//!
//! Contract: the audio engine plan's `core-01` / `core-15` lanes, not yet merged (UNVERIFIED). `/healthz`, which
//! says whether the engine offers the calls, is in the merged engine.
//! tonic client: <https://docs.rs/tonic/0.14.11/tonic/client/struct.Grpc.html>.

use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::time::Duration;

use sha2::{Digest, Sha256};
use tokio::io::AsyncWriteExt;
use tokio_util::sync::CancellationToken;
use tonic::client::Grpc;
use tonic::metadata::MetadataValue;
use tonic::transport::{Channel, Endpoint};
use tonic::{Request, Status, Streaming};
use tonic_prost::ProstCodec;

use super::proto::{
    DenoiseRequest, DenoiseResponse, FORMAT_WAV, Location, PART_RESIDUAL, PART_TARGET, PRIORITY_INTERACTIVE,
    SeparateRequest, SeparateResponse, Source,
};
use super::provider::{Capability, Progress};
use super::{Secret, VoiceError, http};

const SERVICE: &str = "The audio engine";
const DENOISE: &str = "/ot_engine.v1.MediaService/Denoise";
const SEPARATE: &str = "/ot_engine.v1.MediaService/Separate";
const FEATURE_DENOISE: &str = "media.denoise";
const FEATURE_SEPARATE: &str = "media.separate";
/// The engine's `server.max_message_bytes`.
const MAX_MESSAGE: usize = 16 * 1024 * 1024;
const GRPC_PORT: u16 = 8711;
/// Longest wait for the next message: a model may have to load first.
const IDLE: Duration = Duration::from_secs(600);
const DEADLINE: Duration = Duration::from_secs(3600);
/// The largest file taken from the engine (a WAV of a few hours).
const MAX_FILE: u64 = 4 * 1024 * 1024 * 1024;

/// How to reach the audio engine: the same engine that transcribes, so the same address and secret.
#[derive(Debug, Clone)]
pub struct AudioEngineConfig {
    /// Its HTTP address, as for transcription.
    pub http_url: String,
    /// Its gRPC address; the HTTP address's host on port 8711 when absent.
    pub grpc_url: Option<String>,
    /// The internal secret.
    pub secret: Option<Secret>,
    /// The folder shared with the engine, as cutroom sees it.
    pub share_dir: PathBuf,
    /// The same folder as the engine sees it, under its scratch root.
    pub engine_share_dir: String,
}

impl AudioEngineConfig {
    /// The gRPC address.
    ///
    /// # Errors
    /// [`VoiceError::NotConfigured`] when the addresses are not URLs.
    pub fn grpc(&self) -> Result<String, VoiceError> {
        if let Some(url) = &self.grpc_url {
            return http::base_url(SERVICE, url);
        }
        let mut url = reqwest::Url::parse(&http::base_url(SERVICE, &self.http_url)?)
            .map_err(|_| VoiceError::NotConfigured(SERVICE))?;
        url.set_port(Some(GRPC_PORT)).map_err(|()| VoiceError::NotConfigured(SERVICE))?;
        url.set_path("");
        Ok(url.as_str().trim_end_matches('/').to_owned())
    }
}

/// The client.
#[derive(Debug)]
pub struct EngineAudio {
    config: AudioEngineConfig,
    http: reqwest::Client,
    http_url: String,
    grpc_url: String,
}

#[derive(serde::Deserialize)]
struct Health {
    #[serde(default)]
    features: Vec<String>,
}

/// One file being received, checked against the size and hash of its last chunk.
struct Incoming {
    file: tokio::fs::File,
    hash: Sha256,
    written: u64,
    done: bool,
}

impl Incoming {
    async fn create(path: &Path) -> Result<Self, VoiceError> {
        Ok(Self { file: tokio::fs::File::create(path).await?, hash: Sha256::new(), written: 0, done: false })
    }

    async fn take(&mut self, data: &[u8], last: bool, bytes: u64, sha256: &str) -> Result<(), VoiceError> {
        self.written += data.len() as u64;
        if self.done || self.written > MAX_FILE {
            return Err(VoiceError::upstream(SERVICE, "it sent more data than announced."));
        }
        self.hash.update(data);
        self.file.write_all(data).await?;
        if last {
            self.file.flush().await?;
            let hash = self.hash.clone().finalize().iter().fold(String::with_capacity(64), |mut hex, byte| {
                // Writing to a String cannot fail.
                let _ = write!(hex, "{byte:02x}");
                hex
            });
            if bytes != self.written || !sha256.eq_ignore_ascii_case(&hash) {
                return Err(VoiceError::upstream(SERVICE, "the file arrived damaged."));
            }
            self.done = true;
        }
        Ok(())
    }

    fn finished(&self) -> Result<(), VoiceError> {
        if self.done { Ok(()) } else { Err(VoiceError::upstream(SERVICE, "it stopped before the file was complete.")) }
    }
}

fn refused(status: &Status) -> VoiceError {
    match status.code() {
        tonic::Code::Unauthenticated => VoiceError::upstream(SERVICE, "it refused the key."),
        tonic::Code::Unimplemented | tonic::Code::FailedPrecondition => {
            let said = crate::net::remote_text(status.message(), super::error::MESSAGE_CHARS);
            VoiceError::Unavailable(format!("The audio engine cannot do this: {said}"))
        }
        tonic::Code::ResourceExhausted => VoiceError::Unavailable("The audio engine is busy. Try again soon.".into()),
        _ => VoiceError::upstream(SERVICE, status.message()),
    }
}

/// The next message of a stream, or a cancel or silence.
async fn next<T>(stream: &mut Streaming<T>, cancel: &CancellationToken) -> Result<Option<T>, VoiceError> {
    tokio::select! {
        // Dropping the stream cancels the call, which stops the run in the engine.
        () = cancel.cancelled() => Err(VoiceError::Cancelled),
        message = tokio::time::timeout(IDLE, stream.message()) => message
            .map_err(|e| VoiceError::transport(SERVICE, e))?
            .map_err(|status| refused(&status)),
    }
}

impl EngineAudio {
    /// A client for the configured engine.
    ///
    /// # Errors
    /// [`VoiceError::NotConfigured`] when an address is not usable.
    pub fn new(config: AudioEngineConfig) -> Result<Self, VoiceError> {
        let http_url = http::base_url(SERVICE, &config.http_url)?;
        let grpc_url = config.grpc()?;
        Ok(Self { config, http: http::client(SERVICE, &http_url)?, http_url, grpc_url })
    }

    async fn features(&self) -> Result<Vec<String>, VoiceError> {
        let request = self.http.get(format!("{}/healthz", self.http_url)).timeout(http::REQUEST);
        Ok(http::json::<Health>(SERVICE, request).await?.features)
    }

    /// Whether clean and separate can run, from the features the engine advertises.
    pub async fn capabilities(&self) -> (Capability, Capability) {
        match self.features().await {
            Err(e) => (Capability::no(e.to_string()), Capability::no(e.to_string())),
            Ok(features) => {
                let offers = |feature: &str, missing: &str| {
                    if features.iter().any(|f| f == feature) { Capability::yes() } else { Capability::no(missing) }
                };
                (
                    offers(FEATURE_DENOISE, "This audio engine does not offer noise removal yet."),
                    offers(FEATURE_SEPARATE, "This audio engine does not offer sound separation yet."),
                )
            }
        }
    }

    async fn require(&self, feature: &str) -> Result<(), VoiceError> {
        if self.features().await?.iter().any(|f| f == feature) {
            Ok(())
        } else {
            Err(VoiceError::Unavailable(format!("This audio engine does not offer {feature} yet.")))
        }
    }

    /// Copies the input into the shared folder. The copy is removed when the returned file is dropped.
    async fn share(&self, input: &Path) -> Result<(tempfile::NamedTempFile, Source), VoiceError> {
        tokio::fs::create_dir_all(&self.config.share_dir).await?;
        let shared = tempfile::Builder::new().suffix(".wav").tempfile_in(&self.config.share_dir)?;
        tokio::fs::copy(input, shared.path()).await?;
        // The engine runs as another user and only reads.
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            tokio::fs::set_permissions(shared.path(), std::fs::Permissions::from_mode(0o644)).await?;
        }
        let name = shared.path().file_name().and_then(|n| n.to_str()).unwrap_or_default();
        let path = format!("{}/{name}", self.config.engine_share_dir.trim_end_matches('/'));
        Ok((shared, Source { location: Some(Location::ScratchPath(path)) }))
    }

    async fn call<Q, A>(&self, path: &'static str, message: Q) -> Result<Streaming<A>, VoiceError>
    where
        Q: prost::Message + Send + Sync + 'static,
        A: prost::Message + Default + Send + Sync + 'static,
    {
        let channel: Channel = Endpoint::from_shared(self.grpc_url.clone())
            .map_err(|_| VoiceError::NotConfigured(SERVICE))?
            .connect_timeout(http::CONNECT)
            .connect()
            .await
            .map_err(|e| VoiceError::transport(SERVICE, e))?;
        let mut grpc = Grpc::new(channel).max_decoding_message_size(MAX_MESSAGE);
        grpc.ready().await.map_err(|e| VoiceError::transport(SERVICE, e))?;
        let mut request = Request::new(message);
        request.set_timeout(DEADLINE);
        if let Some(secret) = &self.config.secret {
            let mut value = MetadataValue::try_from(format!("Bearer {}", secret.expose()))
                .map_err(|_| VoiceError::upstream(SERVICE, "the key cannot be sent as it is."))?;
            value.set_sensitive(true);
            request.metadata_mut().insert("authorization", value);
        }
        let path = path.parse().map_err(|_| VoiceError::Internal("Bad engine route.".into()))?;
        grpc.server_streaming(request, path, ProstCodec::<Q, A>::default())
            .await
            .map(tonic::Response::into_inner)
            .map_err(|status| refused(&status))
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
        self.require(FEATURE_DENOISE).await?;
        let (_shared, source) = self.share(input).await?;
        let message = DenoiseRequest {
            file_ref: uuid::Uuid::new_v4().to_string(),
            source: Some(source),
            audio_format: FORMAT_WAV,
            priority: PRIORITY_INTERACTIVE,
            required_features: vec![FEATURE_DENOISE.into()],
            strength,
        };
        let mut stream: Streaming<DenoiseResponse> = self.call(DENOISE, message).await?;
        let mut file = Incoming::create(out).await?;
        while let Some(part) = next(&mut stream, cancel).await? {
            match part.fraction {
                Some(fraction) => progress(fraction, "Removing noise"),
                None => file.take(&part.data, part.last, part.bytes, &part.sha256).await?,
            }
        }
        file.finished()
    }

    /// Separates the sound `prompt` describes from `input`.
    ///
    /// # Errors
    /// [`VoiceError`] when the engine cannot or does not answer.
    pub async fn separate(
        &self,
        input: &Path,
        prompt: &str,
        sound: &Path,
        rest: Option<&Path>,
        progress: Progress<'_>,
        cancel: &CancellationToken,
    ) -> Result<(), VoiceError> {
        self.require(FEATURE_SEPARATE).await?;
        let (_shared, source) = self.share(input).await?;
        let message = SeparateRequest {
            file_ref: uuid::Uuid::new_v4().to_string(),
            source: Some(source),
            prompt: prompt.to_owned(),
            residual: rest.is_some(),
            audio_format: FORMAT_WAV,
            priority: PRIORITY_INTERACTIVE,
            required_features: vec![FEATURE_SEPARATE.into()],
        };
        let mut stream: Streaming<SeparateResponse> = self.call(SEPARATE, message).await?;
        let mut target = Incoming::create(sound).await?;
        let mut residual = match rest {
            Some(path) => Some(Incoming::create(path).await?),
            None => None,
        };
        while let Some(part) = next(&mut stream, cancel).await? {
            if let Some(fraction) = part.fraction {
                progress(fraction, "Separating the sound");
                continue;
            }
            let file = match (part.part, residual.as_mut()) {
                (PART_TARGET, _) => &mut target,
                (PART_RESIDUAL, Some(residual)) => residual,
                _ => return Err(VoiceError::upstream(SERVICE, "it sent a file that was not asked for.")),
            };
            file.take(&part.data, part.last, part.bytes, &part.sha256).await?;
        }
        target.finished()?;
        residual.as_ref().map_or(Ok(()), Incoming::finished)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_the_engine_says_it_cannot_do_is_one_short_line() {
        let long = format!("no model\nloaded\u{1b} {}", "x".repeat(5000));
        for status in [Status::failed_precondition(long.clone()), Status::unimplemented(long)] {
            let text = refused(&status).to_string();
            assert!(text.starts_with("The audio engine cannot do this: no model loaded x"), "{text:?}");
            assert!(!text.chars().any(char::is_control) && text.chars().count() < 340, "{text:?}");
        }
    }
}
