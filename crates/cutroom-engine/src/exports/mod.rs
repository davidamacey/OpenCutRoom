//! The export jobs (plan §4.4): a finished film in the films folder, and the Final Cut handoff
//! folder. Each job is a plain `async fn` over an [`ExportEngine`] and a [`JobControl`]; the
//! server supplies both and queues the job (see [`ExportsState`]).

mod engine;
#[cfg(test)]
mod fake;
mod film;
mod handoff;
mod http;
mod names;
mod pathmap;

pub use engine::{CutInfo, CutSource, ExportEngine, HandoffBundle, HandoffFile, Render, RenderSpec, RenderState};
pub use film::{FilmInputs, FilmLibrary, FilmResult, IngestState, Quality, run_film};
pub use handoff::{HandoffInputs, HandoffResult, run_handoff};
pub use http::{ExportRequest, ExportsState, router};
pub use pathmap::PathMap;

use std::path::{Component, Path, PathBuf};
use std::time::Duration;

/// How often a running step looks for a cancel request.
const CANCEL_POLL: Duration = Duration::from_millis(250);

/// Why an export did not happen. The text is shown to the editor.
#[derive(Debug, thiserror::Error)]
pub enum ExportError {
    /// The request itself is wrong.
    #[error("{0}")]
    Invalid(String),
    /// A setting the export needs is missing or unusable.
    #[error("{0}")]
    NotConfigured(String),
    /// The engine refused a call or did not answer.
    #[error("the engine did not do it: {0}")]
    Engine(String),
    /// The engine's render ended without a file.
    #[error("the render failed: {0}")]
    Render(String),
    /// The render ran past the job's time limit.
    #[error("the render did not finish in time")]
    Timeout,
    /// The job queue is full.
    #[error("too many jobs are waiting; try again shortly")]
    Busy,
    /// The editor cancelled the job.
    #[error("cancelled")]
    Cancelled,
    /// A file operation failed.
    #[error("could not {what}: {source}")]
    Io {
        /// What was being done.
        what: &'static str,
        /// The system's reason.
        source: std::io::Error,
    },
}

impl ExportError {
    pub(crate) fn io(what: &'static str) -> impl FnOnce(std::io::Error) -> Self {
        move |source| Self::Io { what, source }
    }
}

/// Refuses an output folder that is not a full path or is among the originals. `what` names it.
fn check_output_dir(dir: &Path, media_roots: &[PathBuf], what: &str) -> Result<(), ExportError> {
    // `..` would get past the comparison with the media folders.
    if !dir.is_absolute() || dir.components().any(|c| c == Component::ParentDir) {
        return Err(ExportError::NotConfigured(format!("set the {what} folder to a full path first")));
    }
    if media_roots.iter().any(|root| dir.starts_with(root)) {
        return Err(ExportError::NotConfigured(format!(
            "the {what} folder is inside a media folder; exports never go among the originals"
        )));
    }
    Ok(())
}

/// What a running job reports to, and asks whether to stop.
pub trait JobControl: Send + Sync {
    /// The finished fraction, 0 to 1.
    fn progress(&self, fraction: f64);
    /// True once the editor has asked to cancel.
    fn cancelled(&self) -> bool;
}

/// Runs `step`, dropping it as soon as the job is cancelled.
async fn cancellable<T>(
    control: &dyn JobControl,
    step: impl Future<Output = Result<T, ExportError>> + Send,
) -> Result<T, ExportError> {
    tokio::pin!(step);
    loop {
        if control.cancelled() {
            return Err(ExportError::Cancelled);
        }
        tokio::select! {
            done = &mut step => return done,
            () = tokio::time::sleep(CANCEL_POLL) => {}
        }
    }
}
