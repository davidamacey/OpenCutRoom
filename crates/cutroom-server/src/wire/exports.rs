//! Exports (`cutroom_engine::exports`): the film and the Final Cut handoff as jobs, the settings they read, and the
//! library ingest of a finished film.

use std::path::Path;
use std::time::Duration;

use cutroom_core::{Job, JobContext, JobFailure, JobKind, Settings};
use cutroom_engine::exports::{
    ExportError, ExportRequest, ExportsState, FilmInputs, FilmLibrary, FilmResult, HandoffInputs, JobControl, PathMap,
    Quality, RENDER_CEILING, REPORT_LIMIT, run_film, run_handoff,
};
use serde_json::{Value, json};

use crate::state::AppState;

/// The job kind of a film export (the tool server looks for running ones under this name).
pub const FILM_KIND: &str = cutroom_tools::FILM_JOB_KIND;
/// The job kind of a Final Cut handoff.
pub const HANDOFF_KIND: &str = "fcp_handoff";

/// The film lane's time after the render's ceiling, to fetch the file.
const FILM_FETCH: Duration = Duration::from_secs(30 * 60);
/// The film lane's whole time: the render, the file and its report.
const FILM_TIMEOUT: Duration = RENDER_CEILING.saturating_add(FILM_FETCH).saturating_add(REPORT_LIMIT);

/// One film and one handoff at a time. A film's render is watched for stalls, so its lane only sits above the render's
/// ceiling; a handoff may take two hours.
pub fn register(jobs: &cutroom_core::Jobs) {
    jobs.register(JobKind { name: FILM_KIND, concurrency: 1, timeout: FILM_TIMEOUT });
    jobs.register(JobKind { name: HANDOFF_KIND, concurrency: 1, timeout: Duration::from_secs(2 * 60 * 60) });
}

/// A job's progress and cancel, as the export jobs ask for them.
struct Control<'a>(&'a JobContext);

impl JobControl for Control<'_> {
    fn progress(&self, fraction: f64) {
        self.0.progress.set(fraction, None);
    }

    fn cancelled(&self) -> bool {
        self.0.cancel.is_cancelled()
    }

    fn published(&self, result: &FilmResult) {
        match serde_json::to_value(result) {
            Ok(result) => self.0.partial.set(result),
            Err(error) => tracing::warn!(%error, "could not keep a written film as the job's result"),
        }
    }
}

/// `OpenProcessor`'s bulk ingest, when the settings give an address, a key, a library and the films folder as
/// `OpenProcessor` sees it; otherwise the film is left for the library's own scan (review D4).
struct OpLibrary(Settings);

impl FilmLibrary for OpLibrary {
    async fn ingest_film(&self, _film: &Path, idempotency_key: &str) -> Result<Option<String>, String> {
        let settings = &self.0;
        let (Some(url), Some(key), Some(project), Some(folder)) = (
            settings.openprocessor_url.as_deref(),
            settings.openprocessor_key.as_ref(),
            settings.op_project.as_deref(),
            settings.op_films_dir.as_deref(),
        ) else {
            return Ok(None);
        };
        // Films are written straight into the films folder, so the folder to ingest is the films folder itself.
        cutroom_suite::ingest::ingest_folder(url, key.expose(), project, folder, idempotency_key)
            .await
            .map(|run| Some(run.run_id))
            .map_err(|e| e.to_string())
    }
}

#[expect(clippy::needless_pass_by_value, reason = "the shape `map_err` takes")]
fn failure(error: ExportError) -> JobFailure {
    JobFailure::new(error.to_string())
}

async fn film(state: AppState, request: ExportRequest, ctx: JobContext) -> Result<Value, JobFailure> {
    let ExportRequest::Film { project_id, version, mix, quality, ingest } = request else {
        return Err(JobFailure::new("not a film export"));
    };
    let settings = state.settings.get();
    let inputs = FilmInputs {
        project_id,
        version,
        quality,
        mix,
        ingest,
        job_id: ctx.id.to_string(),
        films_dir: settings.films_dir(&state.config),
        media_roots: state.config.media_roots.clone(),
        configured_films_dir: Some(state.config.films_dir.clone()),
    };
    let result =
        run_film(&state.engine_client, &OpLibrary(settings), &inputs, &Control(&ctx)).await.map_err(failure)?;
    serde_json::to_value(result).map_err(JobFailure::from)
}

async fn handoff(state: AppState, request: ExportRequest, ctx: JobContext) -> Result<Value, JobFailure> {
    let ExportRequest::Handoff { project_id, version, branch, processed_audio } = request else {
        return Err(JobFailure::new("not a handoff"));
    };
    let settings = state.settings.get();
    let path_map = PathMap::new(
        settings.fcp_path_from.as_deref().unwrap_or_default(),
        settings.fcp_path_to.as_deref().unwrap_or_default(),
    )
    .map_err(failure)?;
    let inputs = HandoffInputs {
        project_id,
        version,
        branch,
        processed_audio,
        exports_dir: state.config.exports_dir.clone(),
        media_roots: state.config.media_roots.clone(),
        films_dir: settings.films_dir(&state.config),
        path_map,
    };
    let result = run_handoff(&state.engine_client, &inputs, &Control(&ctx)).await.map_err(failure)?;
    serde_json::to_value(result).map_err(JobFailure::from)
}

/// Queues an export as a job.
///
/// # Errors
/// [`ExportError::Busy`] when the queue is full; [`ExportError::Invalid`] for anything else the runner refuses.
pub async fn start(state: &AppState, request: ExportRequest) -> Result<Job, ExportError> {
    let (kind, project, input) = match &request {
        ExportRequest::Film { project_id, version, mix, quality, ingest } => {
            let input = json!({ "version": version, "mix": mix, "quality": quality, "ingest": ingest });
            (FILM_KIND, project_id.clone(), input)
        }
        ExportRequest::Handoff { project_id, version, branch, processed_audio } => {
            let input = json!({ "version": version, "branch": branch, "processed_audio": processed_audio });
            (HANDOFF_KIND, project_id.clone(), input)
        }
    };
    let worker = state.clone();
    let queued = match request {
        film_request @ ExportRequest::Film { .. } => {
            state.jobs.submit(kind, Some(project), input, move |ctx| film(worker, film_request, ctx)).await
        }
        handoff_request @ ExportRequest::Handoff { .. } => {
            state.jobs.submit(kind, Some(project), input, move |ctx| handoff(worker, handoff_request, ctx)).await
        }
    };
    queued.map_err(|error| match error {
        cutroom_core::Error::Busy(_) => ExportError::Busy,
        other => ExportError::Invalid(other.to_string()),
    })
}

/// Queues a film export of `version` (the tool server's "export the film").
///
/// # Errors
/// As [`start`].
pub async fn start_film(state: &AppState, project: &str, version: &str, quality: Quality) -> Result<Job, ExportError> {
    let request = ExportRequest::Film {
        project_id: project.to_owned(),
        version: version.to_owned(),
        mix: None,
        quality,
        ingest: false,
    };
    start(state, request).await
}

impl ExportsState for AppState {
    type Job = Job;

    async fn start_export(&self, request: ExportRequest) -> Result<Job, ExportError> {
        start(self, request).await
    }
}

#[cfg(test)]
mod tests;
