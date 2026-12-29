//! Every way a tool call can fail, as `{"error":{"code","message"}}`. Open `WebUI` hands the body to the model, so each
//! message is one plain sentence a person could be told.

use axum::Json;
use axum::http::{StatusCode, header};
use axum::response::{IntoResponse, Response};

use crate::host::HostError;

/// Why a call did not happen.
#[derive(Debug, thiserror::Error)]
pub enum ToolError {
    /// No key, or one that is not ours.
    #[error("This needs a valid OpenCutRoom tool key.")]
    Unauthorized,
    /// A read key tried to start something.
    #[error("This key can only look. Starting work needs a key with the read+run scope.")]
    ReadOnly,
    /// The key called too often.
    #[error("Too many calls. Try again in {0} seconds.")]
    RateLimited(u64),
    /// The request's values are not acceptable.
    #[error("{0}")]
    Invalid(String),
    /// The named thing does not exist.
    #[error("OpenCutRoom has no {0}.")]
    NotFound(String),
    /// No assistant model is chosen, and none may be chosen for the owner.
    #[error("No AI model is chosen for this project. Open it in OpenCutRoom and pick one.")]
    NoModel,
    /// Enough requests are already waiting.
    #[error("Too many requests are already waiting on this project. Let some finish first.")]
    TooManyWaiting,
    /// The engine is starting or stopped.
    #[error("The video engine is not ready. Try again in a moment.")]
    EngineDown,
    /// The engine refused or did not answer.
    #[error("The video engine did not do it: {0}")]
    Engine(String),
    /// The server's job runner refused or failed.
    #[error("{0}")]
    Host(#[from] HostError),
    /// The key database is momentarily full or cannot be reached.
    #[error("OpenCutRoom is busy. Try again in a moment.")]
    Busy,
    /// The key database failed; the reason is logged, not answered.
    #[error("OpenCutRoom could not read its tool keys.")]
    Store,
}

impl ToolError {
    /// Logs `error` and answers [`ToolError::Store`].
    pub(crate) fn store(error: &dyn std::fmt::Display) -> Self {
        tracing::error!(%error, "tool key store failed");
        Self::Store
    }

    fn status_and_code(&self) -> (StatusCode, &'static str) {
        match self {
            Self::Unauthorized => (StatusCode::UNAUTHORIZED, "unauthorized"),
            Self::ReadOnly => (StatusCode::FORBIDDEN, "read_only_key"),
            Self::RateLimited(_) => (StatusCode::TOO_MANY_REQUESTS, "rate_limited"),
            Self::Invalid(_) => (StatusCode::BAD_REQUEST, "invalid_request"),
            Self::NotFound(_) => (StatusCode::NOT_FOUND, "not_found"),
            Self::NoModel => (StatusCode::CONFLICT, "no_model"),
            Self::TooManyWaiting => (StatusCode::TOO_MANY_REQUESTS, "too_many_waiting"),
            Self::EngineDown => (StatusCode::SERVICE_UNAVAILABLE, "engine_unavailable"),
            Self::Engine(_) => (StatusCode::BAD_GATEWAY, "engine_failed"),
            Self::Host(HostError::Busy(_)) | Self::Busy => (StatusCode::SERVICE_UNAVAILABLE, "busy"),
            Self::Host(HostError::Refused(_)) => (StatusCode::CONFLICT, "refused"),
            Self::Host(HostError::Failed(_)) => (StatusCode::INTERNAL_SERVER_ERROR, "failed"),
            Self::Store => (StatusCode::INTERNAL_SERVER_ERROR, "internal"),
        }
    }
}

impl From<rusqlite::Error> for ToolError {
    fn from(error: rusqlite::Error) -> Self {
        Self::store(&error)
    }
}

impl From<cutroom_core::Error> for ToolError {
    fn from(error: cutroom_core::Error) -> Self {
        if matches!(error, cutroom_core::Error::Busy(_)) { Self::Busy } else { Self::store(&error) }
    }
}

#[cfg(feature = "postgres")]
impl From<cutroom_core::postgres::DriverError> for ToolError {
    fn from(error: cutroom_core::postgres::DriverError) -> Self {
        cutroom_core::Error::from(error).into()
    }
}

impl IntoResponse for ToolError {
    fn into_response(self) -> Response {
        let (status, code) = self.status_and_code();
        let body = Json(serde_json::json!({"error": {"code": code, "message": self.to_string()}}));
        let retry = match &self {
            Self::RateLimited(seconds) => Some(*seconds),
            _ if status == StatusCode::SERVICE_UNAVAILABLE => Some(5),
            _ => None,
        };
        match retry {
            Some(seconds) => (status, [(header::RETRY_AFTER, seconds.to_string())], body).into_response(),
            None => (status, body).into_response(),
        }
    }
}
