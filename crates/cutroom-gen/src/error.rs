//! The crate's one error type. Every message is one sentence a person can read; none of them carries a key.

use axum::{
    Json,
    http::{StatusCode, header},
    response::{IntoResponse, Response},
};

/// Why a generation request, job or take action failed.
#[derive(Debug, thiserror::Error)]
pub enum GenError {
    /// The request is wrong.
    #[error("{0}")]
    Invalid(String),
    /// A clip, take or file the request names does not exist.
    #[error("{0}")]
    NotFound(String),
    /// No generation server is configured.
    #[error("Generation is not set up: add the Hearth address and key in Settings.")]
    NotConfigured,
    /// The generation server has no model that can do this now.
    #[error("{0}")]
    Unavailable(String),
    /// The engine has not finished reading a file yet.
    #[error("{0}")]
    NotReady(String),
    /// The generation server refused the key.
    #[error("Hearth refused the key; check it in Settings.")]
    Unauthorized,
    /// The generation server's queue is full.
    #[error("Hearth has too much waiting; try again in {retry_after_s} seconds.")]
    Busy {
        /// Seconds the server asked us to wait.
        retry_after_s: u64,
    },
    /// Free sounds cannot be searched or fetched as things are set up.
    #[error("{0}")]
    LibraryOff(String),
    /// A sound library takes no more searches for now.
    #[error(
        "The library takes no more searches for now; try again in {retry_after_s} seconds. An account of your own, \
         entered in OpenSoundRoom's settings, allows more."
    )]
    LibraryLimit {
        /// Seconds the library asked us to wait.
        retry_after_s: u64,
    },
    /// The generation server answered with a failure or something unreadable.
    #[error("{0}")]
    Upstream(String),
    /// The work took longer than its limit.
    #[error("{0}")]
    TimedOut(String),
    /// The engine failed or did not answer; it may still have done what was asked.
    #[error("{0}")]
    Engine(String),
    /// The engine refused the request, so it did nothing.
    #[error("{0}")]
    Refused(String),
    /// The server's store failed.
    #[error("The database failed: {0}")]
    Store(String),
    /// A file could not be written.
    #[error("Could not write the generated file: {0}")]
    Io(#[from] std::io::Error),
    /// The job was cancelled.
    #[error("Cancelled.")]
    Cancelled,
}

impl GenError {
    /// The stable code the API sends beside the message.
    #[must_use]
    pub fn code(&self) -> &'static str {
        match self {
            Self::Invalid(_) => "invalid_request",
            Self::NotFound(_) => "not_found",
            Self::NotConfigured => "generation_not_configured",
            Self::Unavailable(_) => "model_unavailable",
            Self::NotReady(_) => "not_ready",
            Self::Unauthorized => "generation_unauthorized",
            Self::Busy { .. } => "generation_busy",
            Self::LibraryOff(_) => "sound_library_off",
            Self::LibraryLimit { .. } => "sound_library_limit",
            Self::Upstream(_) => "generation_failed",
            Self::TimedOut(_) => "timed_out",
            Self::Engine(_) | Self::Refused(_) => "engine_failed",
            Self::Store(_) => "store_failed",
            Self::Io(_) => "io_failed",
            Self::Cancelled => "cancelled",
        }
    }

    /// The HTTP status of the error.
    #[must_use]
    pub fn status(&self) -> StatusCode {
        match self {
            Self::Invalid(_) => StatusCode::BAD_REQUEST,
            Self::NotFound(_) => StatusCode::NOT_FOUND,
            Self::NotConfigured | Self::Unavailable(_) | Self::NotReady(_) | Self::LibraryOff(_) | Self::Cancelled => {
                StatusCode::CONFLICT
            }
            Self::Busy { .. } | Self::LibraryLimit { .. } => StatusCode::TOO_MANY_REQUESTS,
            Self::Unauthorized | Self::Upstream(_) | Self::Engine(_) | Self::Refused(_) => StatusCode::BAD_GATEWAY,
            Self::TimedOut(_) => StatusCode::GATEWAY_TIMEOUT,
            Self::Store(_) | Self::Io(_) => StatusCode::INTERNAL_SERVER_ERROR,
        }
    }
}

impl IntoResponse for GenError {
    /// `{"error":{"code","message"}}`, the shape of every cutroom route.
    fn into_response(self) -> Response {
        let body = Json(serde_json::json!({ "error": { "code": self.code(), "message": self.to_string() } }));
        match self {
            Self::Busy { retry_after_s } | Self::LibraryLimit { retry_after_s } => {
                (self.status(), [(header::RETRY_AFTER, retry_after_s.to_string())], body).into_response()
            }
            _ => (self.status(), body).into_response(),
        }
    }
}
