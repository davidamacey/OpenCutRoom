//! Bounded HTTP helpers shared by the voice clients: no redirects, no proxy, size limits on every body.

use std::path::Path;
use std::time::Duration;

use reqwest::{Client, RequestBuilder, Response};
use serde::de::DeserializeOwned;
use serde_json::Value;
use tokio::io::AsyncWriteExt;

use super::VoiceError;

/// How long connecting may take.
pub(super) const CONNECT: Duration = Duration::from_secs(5);
/// How long an ordinary request may take.
pub(super) const REQUEST: Duration = Duration::from_secs(30);
/// How long moving a whole audio or video file may take.
pub(super) const TRANSFER: Duration = Duration::from_secs(1800);
const MAX_JSON: usize = 32 * 1024 * 1024;

pub(super) fn client(service: &'static str) -> Result<Client, VoiceError> {
    Client::builder()
        .connect_timeout(CONNECT)
        .redirect(reqwest::redirect::Policy::none())
        .no_proxy()
        .build()
        .map_err(|e| VoiceError::transport(service, e))
}

/// The base URL without a trailing slash; only `http` and `https` are taken.
pub(super) fn base_url(service: &'static str, value: &str) -> Result<String, VoiceError> {
    let url = reqwest::Url::parse(value.trim()).map_err(|_| VoiceError::NotConfigured(service))?;
    if !matches!(url.scheme(), "http" | "https") || url.host_str().is_none() {
        return Err(VoiceError::NotConfigured(service));
    }
    Ok(url.as_str().trim_end_matches('/').to_owned())
}

/// The message of an error body: `{"error":{"message"}}`, `{"error":""}` or `{"detail":""}`.
pub(super) fn error_message(body: &[u8]) -> Option<String> {
    let value: Value = serde_json::from_slice(body).ok()?;
    [&value["error"]["message"], &value["error"], &value["detail"]]
        .into_iter()
        .find_map(|v| v.as_str())
        .map(str::to_owned)
}

pub(super) async fn send(service: &'static str, request: RequestBuilder) -> Result<Response, VoiceError> {
    let response = request.send().await.map_err(|e| VoiceError::transport(service, e))?;
    let status = response.status();
    if status.is_success() {
        return Ok(response);
    }
    let body = read(service, response, 64 * 1024).await.unwrap_or_default();
    let message = error_message(&body).unwrap_or_else(|| format!("it answered {}.", status.as_u16()));
    Err(VoiceError::upstream(service, &message))
}

pub(super) async fn read(service: &'static str, mut response: Response, max: usize) -> Result<Vec<u8>, VoiceError> {
    let mut body = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(|e| VoiceError::transport(service, e))? {
        if body.len() + chunk.len() > max {
            return Err(VoiceError::upstream(service, "the answer was too large."));
        }
        body.extend_from_slice(&chunk);
    }
    Ok(body)
}

pub(super) async fn json<T: DeserializeOwned>(service: &'static str, request: RequestBuilder) -> Result<T, VoiceError> {
    let response = send(service, request).await?;
    let body = read(service, response, MAX_JSON).await?;
    serde_json::from_slice(&body).map_err(|_| VoiceError::upstream(service, "the answer could not be read."))
}

/// Writes a successful answer's body to `dest`, at most `max` bytes.
pub(super) async fn download(
    service: &'static str,
    request: RequestBuilder,
    dest: &Path,
    max: u64,
) -> Result<(), VoiceError> {
    let mut response = send(service, request).await?;
    let mut file = tokio::fs::File::create(dest).await?;
    let mut written = 0u64;
    while let Some(chunk) = response.chunk().await.map_err(|e| VoiceError::transport(service, e))? {
        written += chunk.len() as u64;
        if written > max {
            return Err(VoiceError::upstream(service, "the file was too large."));
        }
        file.write_all(&chunk).await?;
    }
    file.flush().await?;
    Ok(())
}
