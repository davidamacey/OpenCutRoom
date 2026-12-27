//! The voice module's error and how it looks on cutroom's API (`{"error":{"code","message"}}`).

use axum::Json;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};

/// What can go wrong with a sound or narration request.
#[derive(Debug, thiserror::Error)]
pub enum VoiceError {
    /// A service has no address in the settings.
    #[error("{0} is not set up. Add it in Settings.")]
    NotConfigured(&'static str),
    /// The service answers but cannot do this now.
    #[error("{0}")]
    Unavailable(String),
    /// The request to cutroom is not acceptable.
    #[error("{0}")]
    BadRequest(String),
    /// The clip, voice or file is not there.
    #[error("{0}")]
    NotFound(String),
    /// A service answered with an error.
    #[error("{service}: {message}")]
    Upstream {
        /// Which service.
        service: &'static str,
        /// Its message, shortened.
        message: String,
    },
    /// The connection to a service failed or timed out.
    #[error("{service} did not answer.")]
    Transport {
        /// Which service.
        service: &'static str,
        /// The cause, for the log.
        #[source]
        source: Box<dyn std::error::Error + Send + Sync>,
    },
    /// A file could not be read or written.
    #[error("A file could not be read or written.")]
    Io(#[from] std::io::Error),
    /// `ffmpeg` failed.
    #[error("The sound could not be read from the file: {0}")]
    Extract(String),
    /// The job was cancelled.
    #[error("Cancelled.")]
    Cancelled,
    /// The job queue is full.
    #[error("Busy: {0}. Try again shortly.")]
    Busy(String),
    /// The server could not queue or read a job.
    #[error("{0}")]
    Internal(String),
}

/// The longest message kept from a service's error answer.
pub(super) const MESSAGE_CHARS: usize = 300;

impl VoiceError {
    /// An error answered by `service`, cut to one short line.
    #[must_use]
    pub fn upstream(service: &'static str, message: &str) -> Self {
        Self::Upstream { service, message: crate::net::remote_text(message, MESSAGE_CHARS) }
    }

    /// A connection that failed.
    #[must_use]
    pub fn transport(service: &'static str, source: impl std::error::Error + Send + Sync + 'static) -> Self {
        Self::Transport { service, source: Box::new(source) }
    }

    /// The HTTP status and error code cutroom answers with.
    #[must_use]
    pub fn status_and_code(&self) -> (StatusCode, &'static str) {
        match self {
            Self::NotConfigured(_) => (StatusCode::CONFLICT, "not_configured"),
            Self::Unavailable(_) => (StatusCode::CONFLICT, "unavailable"),
            Self::BadRequest(_) => (StatusCode::BAD_REQUEST, "bad_request"),
            Self::NotFound(_) => (StatusCode::NOT_FOUND, "not_found"),
            Self::Upstream { .. } => (StatusCode::BAD_GATEWAY, "upstream"),
            Self::Transport { .. } => (StatusCode::BAD_GATEWAY, "unreachable"),
            Self::Io(_) => (StatusCode::INTERNAL_SERVER_ERROR, "io"),
            Self::Extract(_) => (StatusCode::INTERNAL_SERVER_ERROR, "extract"),
            Self::Cancelled => (StatusCode::CONFLICT, "cancelled"),
            Self::Busy(_) => (StatusCode::TOO_MANY_REQUESTS, "busy"),
            Self::Internal(_) => (StatusCode::INTERNAL_SERVER_ERROR, "internal"),
        }
    }
}

impl IntoResponse for VoiceError {
    fn into_response(self) -> Response {
        if matches!(self, Self::Busy(_)) {
            return crate::error::busy_response(&self.to_string());
        }
        let (status, code) = self.status_and_code();
        if status.is_server_error() {
            tracing::warn!(error = ?self, "voice request failed");
        }
        let body = serde_json::json!({ "error": { "code": code, "message": self.to_string() } });
        (status, Json(body)).into_response()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_services_message_is_one_short_line() {
        let message = format!("no\u{1b}[31m\r\nsuch\u{0}voice {}", "x".repeat(1000));
        let text = VoiceError::upstream("OpenSpeakers", &message).to_string();
        assert!(text.starts_with("OpenSpeakers: no [31m such voice xxx"), "{text:?}");
        assert!(!text.chars().any(char::is_control), "{text:?}");
        assert_eq!(text.chars().count(), "OpenSpeakers: ".len() + 300);
    }
}
