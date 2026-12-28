//! What goes wrong with masks, and how it looks on cutroom's API (`{"error":{"code","message"}}`).

use axum::Json;
use axum::http::{HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};

/// Why there is no mask.
#[derive(Debug, thiserror::Error)]
pub enum MaskError {
    /// No mask service has an address in the settings.
    #[error("AI masks are off: no mask service is set up. Add its address in Settings.")]
    NotConfigured,
    /// There is a service, but it cannot do this, or not now.
    #[error("{0}")]
    Unavailable(String),
    /// The request to cutroom is not acceptable.
    #[error("{0}")]
    BadRequest(String),
    /// The service has enough to do.
    #[error("The mask service is busy. Try again in {retry_after_s} seconds.")]
    Busy {
        /// When to ask again.
        retry_after_s: u32,
    },
    /// The connection to the service failed or timed out.
    #[error("The mask service did not answer.")]
    Transport(#[source] Box<dyn std::error::Error + Send + Sync>),
    /// The service's answer does not hold to the contract; this says how.
    #[error("The mask service sent an answer that could not be used: {0}.")]
    BadAnswer(String),
    /// The video, or the project's file, is not there.
    #[error("{0}")]
    NotFound(String),
    /// The editing engine did not do what was asked of it.
    #[error("{0}")]
    Engine(String),
    /// `ffmpeg` or `ffprobe` could not do its part.
    #[error("{0}")]
    Video(String),
    /// A file could not be read or written.
    #[error("A file could not be read or written.")]
    Io(#[from] std::io::Error),
    /// The job was stopped.
    #[error("Cancelled.")]
    Cancelled,
    /// Something of cutroom's own went wrong.
    #[error("{0}")]
    Internal(String),
    /// The job queue is full.
    #[error("Busy: {0}. Try again shortly.")]
    QueueFull(String),
    /// Following stopped before the end of the range.
    #[error("The subject was followed only up to {:.2} seconds into the file: {reason}", seconds(*at_us))]
    CutShort {
        /// The time of the first frame that is missing.
        at_us: u64,
        /// Why, in a sentence.
        reason: String,
    },
}

#[expect(clippy::cast_precision_loss, reason = "a time in a file is far below 2^52 microseconds")]
fn seconds(us: u64) -> f64 {
    us as f64 / 1e6
}

impl MaskError {
    /// The HTTP status and error code cutroom answers with.
    #[must_use]
    pub fn status_and_code(&self) -> (StatusCode, &'static str) {
        match self {
            Self::NotConfigured => (StatusCode::CONFLICT, "masks_not_configured"),
            Self::Unavailable(_) => (StatusCode::CONFLICT, "masks_unavailable"),
            Self::BadRequest(_) => (StatusCode::BAD_REQUEST, "bad_request"),
            Self::Busy { .. } | Self::QueueFull(_) => (StatusCode::TOO_MANY_REQUESTS, "busy"),
            Self::Transport(_) => (StatusCode::BAD_GATEWAY, "masks_unreachable"),
            Self::BadAnswer(_) | Self::CutShort { .. } => (StatusCode::BAD_GATEWAY, "masks_bad_answer"),
            Self::NotFound(_) => (StatusCode::NOT_FOUND, "not_found"),
            Self::Engine(_) => (StatusCode::BAD_GATEWAY, "upstream"),
            Self::Video(_) => (StatusCode::INTERNAL_SERVER_ERROR, "video"),
            Self::Io(_) => (StatusCode::INTERNAL_SERVER_ERROR, "io"),
            Self::Internal(_) => (StatusCode::INTERNAL_SERVER_ERROR, "internal"),
            Self::Cancelled => (StatusCode::CONFLICT, "cancelled"),
        }
    }
}

impl IntoResponse for MaskError {
    fn into_response(self) -> Response {
        if matches!(self, Self::QueueFull(_)) {
            return crate::error::busy_response(&self.to_string());
        }
        let (status, code) = self.status_and_code();
        if status.is_server_error() {
            tracing::warn!(error = ?self, "mask request failed");
        }
        let body = serde_json::json!({ "error": { "code": code, "message": self.to_string() } });
        let mut response = (status, Json(body)).into_response();
        if let Self::Busy { retry_after_s } = self {
            response.headers_mut().insert(header::RETRY_AFTER, HeaderValue::from(retry_after_s));
        }
        response
    }
}
