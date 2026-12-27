//! Bounded HTTP helpers shared by the voice clients: no redirects, size limits on every body.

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

/// A client for the server at `address` ([`cutroom_core::net`]).
pub(super) fn client(service: &'static str, address: &str) -> Result<Client, VoiceError> {
    cutroom_core::net::client_builder(address)
        .connect_timeout(CONNECT)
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
    if let (Some(size), Some(folder)) = (response.content_length(), dest.parent())
        && !crate::net::has_room(folder, size).await?
    {
        return Err(VoiceError::Unavailable(crate::SuiteError::DiskFull.to_string()));
    }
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

#[cfg(test)]
mod tests {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    use super::*;

    #[tokio::test]
    async fn a_file_larger_than_the_free_space_is_not_started() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}/file", listener.local_addr().unwrap());
        tokio::spawn(async move {
            let (mut socket, _) = listener.accept().await.unwrap();
            let mut request = [0; 1024];
            let _ = socket.read(&mut request).await;
            // An exabyte: more than any disk has.
            let head = "HTTP/1.1 200 OK\r\ncontent-length: 1152921504606846976\r\nconnection: close\r\n\r\nabc";
            socket.write_all(head.as_bytes()).await.unwrap();
        });
        let dir = tempfile::tempdir().unwrap();
        let dest = dir.path().join("source");

        let request = client("the editor", &url).unwrap().get(url);
        let error = download("the editor", request, &dest, u64::MAX).await.unwrap_err();

        assert!(error.to_string().contains("free disk space"), "{error}");
        assert!(!dest.exists(), "nothing is written");
    }
}
