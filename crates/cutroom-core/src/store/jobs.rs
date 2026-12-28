//! The `jobs` table. The runner in [`crate::jobs`] is the only writer.

use serde::Serialize;
use uuid::Uuid;

use super::Store;
use super::text::{check_ids, clean, clean_some};
use crate::{Error, Page, PageRequest, Result, now_ms};

/// Where a job is in its life.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, utoipa::ToSchema)]
#[serde(rename_all = "lowercase")]
pub enum JobState {
    /// Waiting for a slot in its kind's lane.
    Queued,
    /// Its body is running.
    Running,
    /// Finished with a result.
    Succeeded,
    /// Finished with an error, or `cutroom` stopped before it finished.
    Failed,
    /// Stopped on request.
    Cancelled,
}

impl JobState {
    /// The stored name.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Queued => "queued",
            Self::Running => "running",
            Self::Succeeded => "succeeded",
            Self::Failed => "failed",
            Self::Cancelled => "cancelled",
        }
    }

    /// The state with this stored name.
    pub(super) fn parse(text: &str) -> Option<Self> {
        Some(match text {
            "queued" => Self::Queued,
            "running" => Self::Running,
            "succeeded" => Self::Succeeded,
            "failed" => Self::Failed,
            "cancelled" => Self::Cancelled,
            _ => return None,
        })
    }

    /// Whether the job has ended.
    #[must_use]
    pub fn is_finished(self) -> bool {
        matches!(self, Self::Succeeded | Self::Failed | Self::Cancelled)
    }
}

/// How long a finished job stays listed. Adding a job removes the older ones, which bounds the table.
pub const JOB_RETENTION_MS: i64 = 90 * 24 * 60 * 60 * 1000;

/// What a job whose stored result cannot be read says instead of succeeding.
pub(super) const UNREADABLE_RESULT: &str = "The stored result of this job could not be read.";

/// A job as the API shows it. Times are Unix milliseconds.
#[derive(Clone, Debug, PartialEq, Serialize, utoipa::ToSchema)]
pub struct Job {
    /// Public id.
    pub id: Uuid,
    /// What kind of work (for example `film_export`).
    pub kind: String,
    /// The engine project it belongs to, if any.
    pub project: Option<String>,
    /// Where it is in its life.
    pub state: JobState,
    /// 0 to 1.
    pub progress: f64,
    /// A short line about the current step.
    pub message: Option<String>,
    /// The body's answer once succeeded. For a job that failed or was cancelled: what it had finished, if it says.
    pub result: Option<serde_json::Value>,
    /// One sentence for the user once failed.
    pub error: Option<String>,
    /// When it was submitted.
    pub created_at: i64,
    /// When it last changed.
    pub updated_at: i64,
}

/// Which jobs to list.
#[derive(Clone, Debug, Default)]
pub struct JobFilter {
    /// Only this engine project's jobs.
    pub project: Option<String>,
}

/// A job with its integer key, which the runner uses and no answer shows.
pub(super) type KeyedJob = (i64, Job);

impl Job {
    /// The job with the JSON of its `result` column.
    pub(super) fn with_stored_result(mut self, result: Option<String>) -> Self {
        match result.map(|r| serde_json::from_str(&r)).transpose() {
            Ok(result) => self.result = result,
            // One bad row fails that job only, never the list it is in.
            Err(error) => {
                tracing::error!(job = %self.id, %error, "a stored job result could not be read");
                self.state = JobState::Failed;
                self.error = Some(UNREADABLE_RESULT.to_owned());
            }
        }
        self
    }
}

/// What [`Store::finish_job`] records.
#[derive(Clone, Debug)]
pub struct JobOutcome {
    /// Succeeded, failed or cancelled.
    pub state: JobState,
    /// The answer, or what a job that did not succeed had finished.
    pub result: Option<serde_json::Value>,
    /// The user-facing sentence (failed only).
    pub error: Option<String>,
}

impl Store {
    /// Adds a queued job under the public id `id` and returns its internal key and its wire form. In the same transaction it removes finished
    /// jobs older than [`JOB_RETENTION_MS`]; a take made by one of them stays, without its job.
    ///
    /// # Errors
    /// [`Error::Db`] on a failed insert. [`Error::Busy`] may also mean that it was added and only the answer was lost:
    /// see [`Store::discard_job`].
    pub async fn insert_job(
        &self,
        id: Uuid,
        kind: String,
        project: Option<String>,
        input: serde_json::Value,
    ) -> Result<(i64, Job)> {
        check_ids(project.iter().chain([&kind]))?;
        let input = serde_json::to_string(&input)?;
        let now = now_ms();
        on_backend!(self, db => db.insert_job(id, kind, project, input, now, now - JOB_RETENTION_MS))
    }

    /// Removes a job whose [`Store::insert_job`] failed, if it was added all the same. An insert the database is still
    /// at is waited for, so that afterwards the job is gone for good.
    ///
    /// # Errors
    /// [`Error::Db`].
    pub async fn discard_job(&self, id: Uuid) -> Result<()> {
        on_backend!(self, db => db.discard_job(id))
    }

    /// A job by public id, with its internal key.
    ///
    /// # Errors
    /// [`Error::NotFound`] when no job has that id.
    pub async fn job(&self, id: Uuid) -> Result<(i64, Job)> {
        on_backend!(self, db => db.job(id))?.ok_or(Error::NotFound("job"))
    }

    /// Marks a queued job running. False when it is no longer queued (it was cancelled), so it must not run.
    ///
    /// # Errors
    /// [`Error::Db`].
    pub async fn set_job_running(&self, key: i64) -> Result<bool> {
        on_backend!(self, db => db.set_job_running(key, now_ms()))
    }

    /// Records progress (clamped to 0–1) while the job runs, and what it has finished so far, which a restart would
    /// otherwise lose.
    ///
    /// # Errors
    /// [`Error::Db`].
    pub async fn set_job_progress(
        &self,
        key: i64,
        progress: f64,
        message: Option<String>,
        finished: Option<serde_json::Value>,
    ) -> Result<()> {
        let finished = finished.map(|v| serde_json::to_string(&v)).transpose()?;
        let progress = if progress.is_finite() { progress.clamp(0.0, 1.0) } else { 0.0 };
        on_backend!(self, db => db.set_job_progress(key, progress, clean_some(message), finished, now_ms()))
    }

    /// Records how a job ended and returns it, or `None` when it had already ended: the first end stands.
    ///
    /// # Errors
    /// [`Error::Db`].
    pub async fn finish_job(&self, key: i64, outcome: JobOutcome) -> Result<Option<Job>> {
        let JobOutcome { state, result, error } = outcome;
        let result = result.map(|v| serde_json::to_string(&v)).transpose()?;
        let progress = (state == JobState::Succeeded).then_some(1.0);
        on_backend!(self, db => db.finish_job(key, state, result, clean_some(error), progress, now_ms()))
    }

    /// Marks every queued or running job failed (they cannot survive a restart). Returns how many.
    ///
    /// # Errors
    /// [`Error::Db`].
    pub async fn fail_unfinished_jobs(&self, reason: &str) -> Result<usize> {
        on_backend!(self, db => db.fail_unfinished_jobs(clean(reason.to_owned()), now_ms()))
    }

    /// The newest `limit` jobs of `kind`, each with what it was submitted with, newest first. An input that cannot be
    /// read is `null`.
    ///
    /// # Errors
    /// [`Error::Db`].
    pub async fn recent_jobs_with_input(
        &self,
        kind: &'static str,
        limit: u32,
    ) -> Result<Vec<(Job, serde_json::Value)>> {
        let rows = on_backend!(self, db => db.recent_jobs_with_input(kind, limit))?;
        Ok(rows.into_iter().map(|(job, input)| (job, serde_json::from_str(&input).unwrap_or_default())).collect())
    }

    /// The newest `limit` jobs of any of `kinds`, newest first, in one project or in all. `kinds` is a short fixed
    /// list: each one is its own indexed read, so jobs of other kinds, however many are newer, are never walked.
    ///
    /// # Errors
    /// [`Error::Db`].
    pub async fn recent_jobs_of_kinds(
        &self,
        kinds: &'static [&'static str],
        project: Option<String>,
        limit: u32,
    ) -> Result<Vec<Job>> {
        check_ids(&project)?;
        let mut found = on_backend!(self, db => db.recent_jobs_of_kinds(kinds, project, limit))?;
        found.sort_unstable_by_key(|(key, _)| std::cmp::Reverse(*key));
        found.truncate(usize::try_from(limit).unwrap_or(usize::MAX));
        Ok(found.into_iter().map(|(_, job)| job).collect())
    }

    /// A project's newest `limit` queued or running jobs, however many finished ones are newer.
    ///
    /// # Errors
    /// [`Error::Db`].
    pub async fn unfinished_jobs(&self, project: String, limit: u32) -> Result<Vec<Job>> {
        check_ids([&project])?;
        on_backend!(self, db => db.unfinished_jobs(project, limit))
    }

    /// Lists jobs newest first, by keyset.
    ///
    /// # Errors
    /// [`Error::Invalid`] for a cursor that names no job, [`Error::Db`].
    pub async fn list_jobs(&self, filter: JobFilter, page: PageRequest) -> Result<Page<Job>> {
        check_ids(&filter.project)?;
        let after = page.after("unknown cursor")?;
        let rows = on_backend!(self, db => db.list_jobs(filter.project, after, page.fetch()))?
            .ok_or_else(|| Error::Invalid("unknown cursor".into()))?;
        Ok(Page::from_rows(rows, &page, |j| j.id.to_string()))
    }
}
