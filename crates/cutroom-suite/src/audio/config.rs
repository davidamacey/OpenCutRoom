//! How to reach the engine, and as whom.

use std::path::PathBuf;

use cutroom_core::{Secret, Settings};
use serde::{Deserialize, Serialize};

use super::EngineError;

/// The engine's gRPC port when no address is set for it.
const GRPC_PORT: u16 = 8711;

/// A folder that this app and the engine both mount: the engine reads sound only from its own scratch root.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Share {
    /// The folder as this app sees it.
    pub local: PathBuf,
    /// The same folder as the engine sees it, under its scratch root.
    pub engine: String,
}

/// How to reach the engine: the one address and key every audio feature uses.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EngineConfig {
    /// Its HTTP address.
    pub http_url: String,
    /// Its gRPC address; the HTTP address's host on port 8711 when absent.
    pub grpc_url: Option<String>,
    /// The name of this app as a client of a shared engine; `None` with the engine's own secret. The engine knows a
    /// client by its secret, lets it use gRPC only, and refuses work above its class.
    pub client: Option<String>,
    /// The secret.
    pub key: Option<Secret>,
    /// A file with the secret, read at each connection. It wins over `key`.
    pub secret_file: Option<PathBuf>,
    /// The shared folder.
    pub share: Option<Share>,
}

/// `value` as a base URL without a trailing slash.
fn base(value: &str) -> Result<reqwest::Url, EngineError> {
    let url = reqwest::Url::parse(value.trim()).map_err(|_| EngineError::NotConfigured)?;
    if matches!(url.scheme(), "http" | "https") && url.host_str().is_some() {
        Ok(url)
    } else {
        Err(EngineError::NotConfigured)
    }
}

impl EngineConfig {
    /// The engine the settings name; `None` without an address.
    #[must_use]
    pub fn from_settings(settings: &Settings) -> Option<Self> {
        let share = settings.audio_share_dir.as_ref().zip(settings.audio_engine_share_dir.clone());
        Some(Self {
            http_url: settings.transcribe_url.clone()?,
            grpc_url: settings.audio_grpc_url.clone(),
            client: settings.transcribe_client.clone(),
            key: settings.transcribe_key.clone(),
            secret_file: settings.transcribe_client_secret_file.as_ref().map(PathBuf::from),
            share: share.map(|(local, engine)| Share { local: PathBuf::from(local), engine }),
        })
    }

    /// The HTTP address without a trailing slash.
    ///
    /// # Errors
    /// [`EngineError::NotConfigured`] when it is not an HTTP URL.
    pub fn http(&self) -> Result<String, EngineError> {
        Ok(base(&self.http_url)?.as_str().trim_end_matches('/').to_owned())
    }

    /// The gRPC address.
    ///
    /// # Errors
    /// [`EngineError::NotConfigured`] when the addresses are not HTTP URLs.
    pub fn grpc(&self) -> Result<String, EngineError> {
        let mut url = base(self.grpc_url.as_deref().unwrap_or(&self.http_url))?;
        if self.grpc_url.is_none() {
            url.set_port(Some(GRPC_PORT)).map_err(|()| EngineError::NotConfigured)?;
            url.set_path("");
        }
        Ok(url.as_str().trim_end_matches('/').to_owned())
    }

    /// The secret to send, read from its file when there is one.
    pub(super) async fn secret(&self) -> Result<Option<Secret>, EngineError> {
        let Some(file) = self.secret_file.clone() else { return Ok(self.key.clone()) };
        let read = tokio::task::spawn_blocking(move || cutroom_core::config::read_secret_file(&file)).await;
        match read.map_err(std::io::Error::other).and_then(|content| content) {
            Ok(content) => Ok(Some(content).filter(|c| !c.is_empty()).map(Secret::new)),
            Err(error) => {
                tracing::warn!(%error, "the audio engine's secret file cannot be read");
                Err(EngineError::Missing("The file with the audio engine's secret cannot be read.".into()))
            }
        }
    }
}
