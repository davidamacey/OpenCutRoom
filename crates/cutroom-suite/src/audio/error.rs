//! What can go wrong with the audio engine, in words for the user, and how its answers map to that.

use std::collections::HashMap;
use std::time::Duration;

use tonic::{Code, Status};
use tonic_types::{ErrorDetails, StatusExt};

use super::proto::{ErrorReason, JobError};
use crate::voice::VoiceError;

/// The name errors use for the engine.
pub(super) const SERVICE: &str = "The audio engine";
/// The longest message kept from the engine.
const MESSAGE_CHARS: usize = 300;
/// The wait after a busy answer that names none.
const RETRY_WAIT: Duration = Duration::from_secs(2);

/// Why the engine did not do something.
#[derive(Debug, thiserror::Error)]
pub enum EngineError {
    /// There is no usable address in the settings.
    #[error("The audio engine is not set up. Add it in Settings.")]
    NotConfigured,
    /// The engine, or the setup here, cannot do this; the sentence says why.
    #[error("{0}")]
    Missing(String),
    /// It did not answer.
    #[error("The audio engine did not answer.")]
    Unreachable(#[source] Box<dyn std::error::Error + Send + Sync>),
    /// It refused the key.
    #[error("The audio engine refused the key.")]
    KeyRefused,
    /// It stayed busy for as long as this app waits.
    #[error("The audio engine is busy. Try again soon.")]
    Busy,
    /// It answered with an error, or with something unusable.
    #[error("The audio engine: {0}")]
    Failed(String),
    /// The caller stopped it.
    #[error("Cancelled.")]
    Cancelled,
    /// A file could not be read or written.
    #[error("A file could not be read or written.")]
    Io(#[from] std::io::Error),
    /// The sound could not be read from the recording.
    #[error("The sound could not be read from the file: {0}")]
    Extract(String),
}

impl EngineError {
    /// An error the engine answered with, cut to one short line.
    pub(super) fn failed(message: &str) -> Self {
        let said = crate::net::remote_text(message, MESSAGE_CHARS);
        Self::Failed(if said.is_empty() { "it gave no reason.".to_owned() } else { said })
    }

    pub(super) fn unreachable(source: impl std::error::Error + Send + Sync + 'static) -> Self {
        Self::Unreachable(Box::new(source))
    }

    /// The meaning of a call that ended with `status`.
    pub(super) fn from_status(status: &Status) -> Self {
        match reason(status) {
            Some(ErrorReason::DeviceMemoryRefused) => {
                return Self::failed(
                    "the graphics card had no memory left for this work. Stop other work on the card, or try later.",
                );
            }
            Some(ErrorReason::ExceedsVramBudget) => {
                return Self::Missing(
                    "The audio engine cannot do this: its model does not fit on the graphics card.".into(),
                );
            }
            // Any other, also one of a newer contract, is told by its code and message.
            _ => {}
        }
        match status.code() {
            Code::Unauthenticated | Code::PermissionDenied => Self::KeyRefused,
            Code::Unimplemented | Code::FailedPrecondition => {
                let said = crate::net::remote_text(status.message(), MESSAGE_CHARS);
                Self::Missing(format!("The audio engine cannot do this: {said}"))
            }
            Code::ResourceExhausted => Self::Busy,
            _ => Self::failed(status.message()),
        }
    }

    /// The meaning of a job's own error event.
    pub(super) fn from_job(error: &JobError) -> Self {
        let reason = error.reason().as_str_name();
        let details = ErrorDetails::with_error_info(reason, "ot-engine.v1", HashMap::new());
        Self::from_status(&Status::with_error_details(Code::from_i32(error.code), error.message.clone(), details))
    }
}

/// The meaning of `ffmpeg` not giving the sound of a recording.
pub(super) fn extract_error(error: VoiceError) -> EngineError {
    match error {
        VoiceError::Cancelled => EngineError::Cancelled,
        VoiceError::Io(error) => EngineError::Io(error),
        VoiceError::Extract(message) => EngineError::Extract(message),
        other => EngineError::Extract(other.to_string()),
    }
}

impl From<EngineError> for VoiceError {
    fn from(error: EngineError) -> Self {
        match error {
            EngineError::NotConfigured => Self::NotConfigured(SERVICE),
            EngineError::Missing(_) | EngineError::Busy => Self::Unavailable(error.to_string()),
            EngineError::Unreachable(source) => Self::Transport { service: SERVICE, source },
            EngineError::KeyRefused => Self::upstream(SERVICE, "it refused the key."),
            EngineError::Failed(message) => Self::Upstream { service: SERVICE, message },
            EngineError::Cancelled => Self::Cancelled,
            EngineError::Io(source) => Self::Io(source),
            EngineError::Extract(message) => Self::Extract(message),
        }
    }
}

/// The contract's reason of a refusal; `None` for one that names none, or one this app does not know.
fn reason(status: &Status) -> Option<ErrorReason> {
    ErrorReason::from_str_name(&status.get_details_error_info()?.reason)
}

/// Whether the card refused memory to work that had begun. Another try may do, so its callers count them.
pub(super) fn device_refused(status: &Status) -> bool {
    reason(status) == Some(ErrorReason::DeviceMemoryRefused)
}

/// How long to wait before the same call may work, when `status` says it may: the time the engine names, or a short
/// one. A job that has had its whole wait for memory gets the same answer again, so it is not asked again.
pub(super) fn retry_after(status: &Status) -> Option<Duration> {
    if !matches!(status.code(), Code::ResourceExhausted | Code::Unavailable) {
        return None;
    }
    if reason(status) == Some(ErrorReason::RoomWaitOver) {
        return None;
    }
    let named = status.get_details_retry_info().and_then(|info| info.retry_delay);
    Some(named.filter(|wait| !wait.is_zero()).unwrap_or(RETRY_WAIT))
}

/// The same for a job's own error event.
pub(super) fn job_retry_after(error: &JobError) -> Option<Duration> {
    let named = Duration::from_millis(error.retry_after_ms);
    error.retryable.then_some(if named.is_zero() { RETRY_WAIT } else { named })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_the_engine_says_it_cannot_do_is_one_short_line() {
        let long = format!("no model\nloaded\u{1b} {}", "x".repeat(5000));
        for status in [Status::failed_precondition(long.clone()), Status::unimplemented(long)] {
            let text = EngineError::from_status(&status).to_string();
            assert!(text.starts_with("The audio engine cannot do this: no model loaded x"), "{text:?}");
            assert!(!text.chars().any(char::is_control) && text.chars().count() < 340, "{text:?}");
        }
    }
}
