//! Bounded reading of Hearth's answers and the one-sentence errors made from them.

use std::{error::Error as _, path::Path};

use reqwest::{Response, StatusCode, header::RETRY_AFTER};
use tokio::{fs, io::AsyncWriteExt as _};

use crate::error::GenError;

/// A request that did not get an answer. The reqwest error names the URL, so it is not repeated.
pub(super) fn transport(error: &reqwest::Error) -> GenError {
    tracing::warn!(cause = ?error.source(), "Hearth request failed");
    if error.is_timeout() {
        GenError::TimedOut("Hearth took too long to answer.".into())
    } else {
        GenError::Upstream("Hearth did not answer.".into())
    }
}

/// Turn a failed status into the matching error; a successful response passes through.
pub(super) async fn checked(response: Response) -> Result<Response, GenError> {
    let status = response.status();
    if status.is_success() {
        return Ok(response);
    }
    let retry_after_s =
        response.headers().get(RETRY_AFTER).and_then(|v| v.to_str().ok()).and_then(|v| v.parse().ok()).unwrap_or(60);
    let detail = bounded(response, 16 * 1024).await.ok().and_then(|body| detail(&body));
    let said = |fallback: &str| detail.map_or_else(|| fallback.to_string(), |d| format!("Hearth said: {d}."));
    Err(match status {
        StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN => GenError::Unauthorized,
        StatusCode::TOO_MANY_REQUESTS => GenError::Busy { retry_after_s },
        StatusCode::NOT_FOUND => GenError::NotFound(said("Hearth no longer has this; it may have restarted.")),
        status if status.is_client_error() => GenError::Invalid(said("Hearth refused the request.")),
        _ => GenError::Upstream(said("Hearth failed to do this.")),
    })
}

/// The message of `{"detail": "..."}`, `{"error": {"message": "..."}}` or the sound service's `{"message": "..."}`, on
/// one line and shortened.
pub(super) fn detail(body: &[u8]) -> Option<String> {
    let value: serde_json::Value = serde_json::from_slice(body).ok()?;
    let text = value["detail"]
        .as_str()
        .or_else(|| value["error"]["message"].as_str())
        .or_else(|| value["message"].as_str())?;
    Some(one_line(text))
}

/// Server text made safe to quote: one line, no control characters, no trailing stop, at most 200 characters.
pub(super) fn one_line(text: &str) -> String {
    whole_line(text).chars().take(200).collect::<String>().trim_end_matches(['.', ' ']).to_string()
}

/// Server text on one line without control characters, at its full length.
pub(super) fn whole_line(text: &str) -> String {
    let words = text.split(|c: char| c.is_whitespace() || c.is_control()).filter(|w| !w.is_empty());
    words.collect::<Vec<_>>().join(" ")
}

/// The whole body, refused past `max` bytes.
pub(super) async fn bounded(mut response: Response, max: usize) -> Result<Vec<u8>, GenError> {
    let mut body = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(|e| transport(&e))? {
        if body.len() + chunk.len() > max {
            return Err(too_large());
        }
        body.extend_from_slice(&chunk);
    }
    Ok(body)
}

fn too_large() -> GenError {
    GenError::Upstream("Hearth sent more data than expected.".into())
}

/// Stream the body to `target` through a `.part` file, so a half file never has the final name.
pub(super) async fn save(response: Response, target: &Path, max: u64) -> Result<(), GenError> {
    let part = target.with_extension("part");
    let written = write(response, &part, max).await;
    match written {
        Ok(()) => Ok(fs::rename(&part, target).await?),
        Err(error) => {
            if let Err(cause) = fs::remove_file(&part).await {
                tracing::debug!(%cause, "no partial file to remove");
            }
            Err(error)
        }
    }
}

async fn write(mut response: Response, part: &Path, max: u64) -> Result<(), GenError> {
    let mut file = fs::File::create(part).await?;
    let mut length = 0u64;
    while let Some(chunk) = response.chunk().await.map_err(|e| transport(&e))? {
        length += chunk.len() as u64;
        if length > max {
            return Err(too_large());
        }
        file.write_all(&chunk).await?;
    }
    if length == 0 {
        return Err(GenError::Upstream("Hearth sent an empty file.".into()));
    }
    file.flush().await?;
    Ok(())
}
