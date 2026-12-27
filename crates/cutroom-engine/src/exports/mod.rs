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
mod scarlet;

pub use engine::{
    CutInfo, CutSource, ExportEngine, HandoffBundle, HandoffFile, Render, RenderSpec, RenderState, Shape,
};
pub use film::{
    FilmInputs, FilmLibrary, FilmResult, IngestState, Quality, RENDER_CEILING, REPORT_LIMIT, check_films_dir, run_film,
};
pub use handoff::{HandoffInputs, HandoffResult, run_handoff};
pub use http::{ExportRequest, ExportsState, router};
pub use pathmap::PathMap;

use std::path::{Component, Path, PathBuf};

use cutroom_core::paths::resolved;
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
    /// The render's progress stood still for the whole stall window, which this holds.
    #[error("the render made no progress for {} minutes", .0.as_secs() / 60)]
    Stalled(std::time::Duration),
    /// The render ran past the absolute ceiling.
    #[error("the render did not finish within {} hours", RENDER_CEILING.as_secs() / 3600)]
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

/// Where an output folder must not be.
struct Keep<'a> {
    /// The read-only media folders.
    media_roots: &'a [PathBuf],
    /// The one folder allowed inside a media folder (but never a media folder itself).
    exempt: Option<&'a Path>,
    /// Another folder it must stay out of, with its name for the message.
    outside: Option<(&'a Path, &'a str)>,
}

/// Refuses an output folder that is not a full path, is among the originals, or is inside `keep.outside`. Links are
/// resolved on both sides first. `what` names the folder.
async fn check_output_dir(dir: &Path, keep: Keep<'_>, what: &str) -> Result<(), ExportError> {
    // `..` would get past the comparison with the media folders.
    if !dir.is_absolute() || dir.components().any(|c| c == Component::ParentDir) {
        return Err(ExportError::NotConfigured(format!("set the {what} folder to a full path first")));
    }
    let real = resolved(dir).await;
    let exempt = match keep.exempt {
        Some(exempt) => Some(resolved(exempt).await),
        None => None,
    };
    for root in keep.media_roots {
        let root = resolved(root).await;
        let inside = real.starts_with(&root);
        let allowed = real != root && exempt.as_ref().is_some_and(|e| *e == real);
        if inside && !allowed {
            return Err(ExportError::NotConfigured(format!(
                "the {what} folder is inside a media folder; exports never go among the originals"
            )));
        }
    }
    if let Some((other, name)) = keep.outside
        && real.starts_with(resolved(other).await)
    {
        return Err(ExportError::NotConfigured(format!("the {what} folder must not be inside the {name} folder")));
    }
    Ok(())
}

/// What a running job reports to, and asks whether to stop.
pub trait JobControl: Send + Sync {
    /// The finished fraction, 0 to 1.
    fn progress(&self, fraction: f64);
    /// True once the editor has asked to cancel.
    fn cancelled(&self) -> bool;
    /// The film is written; kept as the job's result should it end without one.
    fn published(&self, _result: &FilmResult) {}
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
