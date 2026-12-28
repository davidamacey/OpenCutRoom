//! What can go wrong with the audio engine, in words for the user, and how its answers map to that.

use std::collections::HashMap;
use std::time::Duration;

use tonic::{Code, Status};
use tonic_types::{ErrorDetails, StatusExt};

use super::proto::{ErrorAction, ErrorReason, JobError};
use crate::voice::VoiceError;

/// The name errors use for the engine.
pub(super) const SERVICE: &str = "The audio engine";
/// The longest message kept from the engine.
const MESSAGE_CHARS: usize = 300;
/// The longest name kept of a value this app does not know.
const NAME_CHARS: usize = 64;
/// `ErrorInfo.domain` of the engine's own errors.
const DOMAIN: &str = "ot-engine.v1";
/// The key of the [`ErrorAction`] in `ErrorInfo.metadata`.
const ACTION: &str = "action";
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

    /// The meaning of a call or a job that ended with `status`. The contract keeps the engine's own text for logs, so a
    /// reason this app knows is told in its own words.
    pub(super) fn from_status(status: &Status) -> Self {
        tracing::debug!(code = ?status.code(), message = status.message(), "the audio engine refused");
        let details = Details::of(status);
        match (&details.reason, &details.action) {
            (Some(Named::Unknown(name)), _) => return Self::failed(&format!("it gave an unknown reason: {name}.")),
            (_, Some(Named::Unknown(name))) => return Self::failed(&format!("it named an unknown action: {name}.")),
            (Some(Named::Known(reason)), _) => {
                if let Some(meaning) = Self::from_reason(*reason) {
                    return meaning;
                }
            }
            (None, _) => {}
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

    /// The reasons this app's calls can meet; `None` for one that its code and message tell well enough.
    fn from_reason(reason: ErrorReason) -> Option<Self> {
        let missing = |why| Some(Self::Missing(format!("The audio engine cannot do this: {why}.")));
        let said = match reason {
            ErrorReason::ExceedsVramBudget => return missing("its model does not fit on the graphics card"),
            ErrorReason::LicenceNotAccepted => return missing("the licence of its model is not accepted yet"),
            ErrorReason::ModelNotInstalled => return missing("its model is not installed"),
            ErrorReason::DeviceMemoryRefused => {
                "the graphics card had no memory left for this work. Stop other work on the card, or try later."
            }
            ErrorReason::GpuFault | ErrorReason::DeviceFault => "the graphics card failed during this work.",
            ErrorReason::NotReady => "it is still starting. Try again soon.",
            ErrorReason::Draining => "it is shutting down. Try again when it is back.",
            ErrorReason::ScratchFull => "its disk is full. Make room there, or try later.",
            ErrorReason::DeadlineOver => "the work took too long.",
            ErrorReason::Internal => "it failed. Its log says why.",
            ErrorReason::MediaUnreadable | ErrorReason::DecodeFailed => "it could not read the sound of this file.",
            ErrorReason::DecodeLimit => "this file takes too much work to read. Try a shorter part.",
            ErrorReason::FormatUnsupported => "it cannot read this file's format.",
            ErrorReason::MediaProtected => "the file is protected against copying.",
            ErrorReason::NoAudioTrack => "the file has no sound.",
            ErrorReason::SourceMissing => "it did not find the file in the shared folder.",
            ErrorReason::DurationLimit | ErrorReason::SpanSearchLimit => {
                "the recording is too long for this. Try a shorter part."
            }
            ErrorReason::AudioTooShort => "the recording is too short for this.",
            ErrorReason::PromptTooLong => "the description of the sound is too long.",
            _ => return None,
        };
        Some(Self::failed(said))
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

/// A value of the contract by its name, also one this app does not know.
#[derive(Debug, PartialEq, Eq)]
enum Named<T> {
    Known(T),
    Unknown(String),
}

impl<T> Named<T> {
    fn read(name: &str, known: fn(&str) -> Option<T>) -> Self {
        known(name).map_or_else(|| Self::Unknown(crate::net::remote_text(name, NAME_CHARS)), Self::Known)
    }
}

/// What a refusal says of itself in `google.rpc.ErrorInfo`.
#[derive(Debug, Default)]
struct Details {
    /// `None` when the status is not the engine's own: the connection made it.
    reason: Option<Named<ErrorReason>>,
    /// `None` also for an engine before contract 1.23.
    action: Option<Named<ErrorAction>>,
}

impl Details {
    fn of(status: &Status) -> Self {
        let Some(info) = status.get_details_error_info().filter(|info| info.domain == DOMAIN) else {
            return Self::default();
        };
        let action = info.metadata.get(ACTION).map(|name| Named::read(name, ErrorAction::from_str_name));
        Self {
            reason: Some(Named::read(&info.reason, ErrorReason::from_str_name)),
            action: action.filter(|action| *action != Named::Known(ErrorAction::Unspecified)),
        }
    }
}

/// Whether the engine itself ended the call, as against a lost connection.
pub(super) fn is_answer(status: &Status) -> bool {
    Details::of(status).reason.is_some()
}

/// What to do after a refusal.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Next {
    /// Ask again after this time. It passes, so no try is spent.
    Wait(Duration),
    /// Ask again after this time, and count it: nothing says that it passes.
    Count(Duration),
    /// The same request gets the same answer.
    Stop,
}

/// What to do after the refusal `status`: what the engine says, or for one before contract 1.23 what its code and
/// reason mean. A reason or an action this app does not know is final.
pub(super) fn next_step(status: &Status) -> Next {
    let details = Details::of(status);
    let named = status.get_details_retry_info().and_then(|info| info.retry_delay);
    let wait = named.filter(|wait| !wait.is_zero()).unwrap_or(RETRY_WAIT);
    let reason = match details.reason {
        Some(Named::Unknown(_)) => return Next::Stop,
        Some(Named::Known(reason)) => Some(reason),
        None => None,
    };
    match details.action {
        Some(Named::Known(ErrorAction::Wait)) => Next::Wait(wait),
        Some(Named::Known(ErrorAction::CountedRetry)) => Next::Count(wait),
        Some(_) => Next::Stop,
        None => match (status.code(), reason) {
            // It has had its whole wait for memory.
            (_, Some(ErrorReason::RoomWaitOver)) => Next::Stop,
            (_, Some(ErrorReason::DeviceMemoryRefused)) => Next::Count(wait),
            (Code::ResourceExhausted | Code::Unavailable, _) => Next::Wait(wait),
            _ => Next::Stop,
        },
    }
}

/// A job's own error event as the status a call would have ended with.
pub(super) fn job_status(error: &JobError) -> Status {
    let reason = ErrorReason::try_from(error.reason)
        .map_or_else(|_| error.reason.to_string(), |reason| reason.as_str_name().to_owned());
    let action = match ErrorAction::try_from(error.action) {
        // An engine before contract 1.23 says only whether another try may do. It is counted: the job may have begun.
        Ok(ErrorAction::Unspecified) if error.retryable => ErrorAction::CountedRetry.as_str_name().to_owned(),
        Ok(ErrorAction::Unspecified) => ErrorAction::Final.as_str_name().to_owned(),
        Ok(action) => action.as_str_name().to_owned(),
        Err(_) => error.action.to_string(),
    };
    let mut details = ErrorDetails::with_error_info(reason, DOMAIN, HashMap::from([(ACTION.to_owned(), action)]));
    details.set_retry_info(Some(Duration::from_millis(error.retry_after_ms)));
    Status::with_error_details(Code::from_i32(error.code), error.message.clone(), details)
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
