//! What can go wrong reading cues, and how it looks on cutroom's API (`{"error":{"code","message"}}`).

use axum::Json;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};

/// An error of the cue routes or the `OpenTranscribe` backend client.
#[derive(Debug, thiserror::Error)]
pub enum CueError {
    /// The backend address is not an http(s) URL.
    #[error("The OpenTranscribe backend address is not a valid URL.")]
    BadBaseUrl,
    /// The request to cutroom is not acceptable.
    #[error("{0}")]
    BadRequest(String),
    /// The token was refused (401 or 403).
    #[error("OpenTranscribe refused the service token: it is wrong, expired, or lacks media:read.")]
    Refused,
    /// The linked file is not there, or the service account cannot read it.
    #[error("OpenTranscribe has no such file for this service account. Link another file.")]
    NoFile,
    /// This media has no linked file.
    #[error("This media has no linked OpenTranscribe file.")]
    NotLinked,
    /// The backend answered with another error status.
    #[error("OpenTranscribe answered {0}.")]
    Upstream(u16),
    /// The connection failed or timed out.
    #[error("OpenTranscribe did not answer.")]
    Transport(#[source] reqwest::Error),
    /// The answer was not the expected shape, or too large.
    #[error("OpenTranscribe sent an answer that could not be read.")]
    BadAnswer,
    /// The server could not read or write its own records.
    #[error("{0}")]
    Internal(String),
}

impl CueError {
    /// The HTTP status and error code cutroom answers with. A refused token is a 502 here, so the browser does not
    /// take it for its own session having ended.
    #[must_use]
    pub fn status_and_code(&self) -> (StatusCode, &'static str) {
        match self {
            Self::BadBaseUrl => (StatusCode::CONFLICT, "transcribe_bad_url"),
            Self::BadRequest(_) => (StatusCode::BAD_REQUEST, "bad_request"),
            Self::Refused => (StatusCode::BAD_GATEWAY, "transcribe_refused"),
            Self::NoFile => (StatusCode::NOT_FOUND, "transcribe_no_file"),
            Self::NotLinked => (StatusCode::NOT_FOUND, "not_linked"),
            Self::Upstream(_) | Self::BadAnswer => (StatusCode::BAD_GATEWAY, "transcribe_bad_answer"),
            Self::Transport(_) => (StatusCode::BAD_GATEWAY, "transcribe_unreachable"),
            Self::Internal(_) => (StatusCode::INTERNAL_SERVER_ERROR, "internal"),
        }
    }
}

impl IntoResponse for CueError {
    fn into_response(self) -> Response {
        let (status, code) = self.status_and_code();
        if status.is_server_error() {
            tracing::warn!(error = ?self, "cue request failed");
        }
        let body = serde_json::json!({ "error": { "code": code, "message": self.to_string() } });
        (status, Json(body)).into_response()
    }
}
