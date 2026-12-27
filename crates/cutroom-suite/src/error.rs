//! The crate's error type and how it looks on cutroom's API (`{"error":{"code","message"}}`).

use axum::Json;
use axum::http::{HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};

/// When to ask again after the job queue was full.
const BUSY_RETRY_AFTER_S: &str = "30";

/// The 429 answer of a full job queue, with `Retry-After`.
pub(crate) fn busy_response(message: &str) -> Response {
    let body = serde_json::json!({ "error": { "code": "busy", "message": message } });
    let retry_after = [(header::RETRY_AFTER, HeaderValue::from_static(BUSY_RETRY_AFTER_S))];
    (StatusCode::TOO_MANY_REQUESTS, retry_after, Json(body)).into_response()
}

/// What can go wrong talking to the suite or handling a suite request.
#[derive(Debug, thiserror::Error)]
pub enum SuiteError {
    /// No `OpenProcessor` URL is set.
    #[error("OpenProcessor is not set up. Add its address and key in Settings.")]
    NotConfigured,
    /// No write key is set, so nothing may be written to the library.
    #[error("Writing to the library needs its own key. Add the OpenProcessor write key in Settings.")]
    NoWriteKey,
    /// The library and cutroom do not share a folder to hand files over in.
    #[error("{0}")]
    NoSharedFolder(String),
    /// Only the editor's own press may do this.
    #[error("Only the editor can send things to the library, with its own button.")]
    EditorOnly,
    /// The configured address is not a URL.
    #[error("The OpenProcessor address is not a valid URL.")]
    BadBaseUrl,
    /// The request to cutroom is not acceptable.
    #[error("{0}")]
    BadRequest(String),
    /// The request names a kind of thing there is none of.
    #[error("{0}")]
    UnknownKind(String),
    /// There is no such thing in cutroom.
    #[error("{0}")]
    NotFound(String),
    /// `OpenProcessor` answered with an error status.
    #[error("OpenProcessor: {message}")]
    Upstream {
        /// HTTP status of the answer.
        status: u16,
        /// `detail.error` of the answer when it is shaped like a code, or a code made from the status.
        code: String,
        /// The sentence `OpenProcessor` sent, cut to one short line.
        message: String,
    },
    /// The connection to `OpenProcessor` failed or timed out.
    #[error("OpenProcessor did not answer.")]
    Transport(#[source] reqwest::Error),
    /// `OpenProcessor`'s answer was not the expected shape.
    #[error("OpenProcessor sent an answer that could not be read.")]
    Decode(#[source] serde_json::Error),
    /// The answer was larger than the limit for it.
    #[error("OpenProcessor sent more data than allowed.")]
    TooLarge,
    /// A downloaded file is shorter or longer than announced.
    #[error("The download was cut short.")]
    Truncated,
    /// Not enough free space for the next original.
    #[error("There is not enough free disk space to copy the files.")]
    DiskFull,
    /// Local file work failed.
    #[error("A file could not be written.")]
    Io(#[from] std::io::Error),
    /// The engine refused or did not answer.
    #[error("The editing engine: {0}")]
    Engine(String),
    /// The job queue is full.
    #[error("Busy: {0}. Try again shortly.")]
    Busy(String),
    /// The server could not queue or read a job or record.
    #[error("{0}")]
    Internal(String),
    /// The job was cancelled.
    #[error("Cancelled.")]
    Cancelled,
}

impl SuiteError {
    /// The HTTP status and error code cutroom answers with. An `OpenProcessor` 401 or 403 is a 502 here, so the
    /// browser does not take it for its own session having ended.
    #[must_use]
    pub fn status_and_code(&self) -> (StatusCode, &str) {
        match self {
            Self::NotConfigured => (StatusCode::CONFLICT, "op_not_configured"),
            Self::BadBaseUrl => (StatusCode::CONFLICT, "op_bad_url"),
            Self::NoWriteKey => (StatusCode::CONFLICT, "op_write_not_configured"),
            Self::NoSharedFolder(_) => (StatusCode::CONFLICT, "op_films_not_shared"),
            Self::EditorOnly => (StatusCode::FORBIDDEN, "editor_only"),
            Self::BadRequest(_) => (StatusCode::BAD_REQUEST, "bad_request"),
            Self::UnknownKind(_) => (StatusCode::UNPROCESSABLE_ENTITY, "unknown_kind"),
            Self::NotFound(_) => (StatusCode::NOT_FOUND, "not_found"),
            Self::Upstream { status, code, .. } => {
                let status = match status {
                    400 | 404 | 409 | 422 | 429 | 503 | 507 => {
                        StatusCode::from_u16(*status).unwrap_or(StatusCode::BAD_GATEWAY)
                    }
                    _ => StatusCode::BAD_GATEWAY,
                };
                (status, code)
            }
            Self::Transport(_) => (StatusCode::BAD_GATEWAY, "op_unreachable"),
            Self::Decode(_) | Self::TooLarge | Self::Truncated => (StatusCode::BAD_GATEWAY, "op_bad_answer"),
            Self::DiskFull => (StatusCode::INSUFFICIENT_STORAGE, "disk_full"),
            Self::Io(_) => (StatusCode::INTERNAL_SERVER_ERROR, "io"),
            Self::Engine(_) => (StatusCode::BAD_GATEWAY, "engine"),
            Self::Busy(_) => (StatusCode::TOO_MANY_REQUESTS, "busy"),
            Self::Internal(_) => (StatusCode::INTERNAL_SERVER_ERROR, "internal"),
            Self::Cancelled => (StatusCode::CONFLICT, "cancelled"),
        }
    }

    /// Whether every later item of a pull would fail the same way, so the pull stops.
    #[must_use]
    pub fn ends_a_pull(&self) -> bool {
        match self {
            Self::Upstream { status, .. } => matches!(status, 401 | 403),
            Self::Transport(_) | Self::DiskFull | Self::NotConfigured | Self::BadBaseUrl | Self::Cancelled => true,
            _ => false,
        }
    }
}

impl IntoResponse for SuiteError {
    fn into_response(self) -> Response {
        if matches!(self, Self::Busy(_)) {
            return busy_response(&self.to_string());
        }
        let (status, code) = self.status_and_code();
        if status.is_server_error() {
            tracing::warn!(error = ?self, "suite request failed");
        }
        let body = serde_json::json!({ "error": { "code": code, "message": self.to_string() } });
        (status, Json(body)).into_response()
    }
}
