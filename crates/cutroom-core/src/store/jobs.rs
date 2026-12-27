//! The `jobs` table. The runner in [`crate::jobs`] is the only writer.

use rusqlite::{OptionalExtension, Row, params};
use serde::Serialize;
use uuid::Uuid;

use super::Store;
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

    fn parse(text: &str) -> rusqlite::Result<Self> {
        Ok(match text {
            "queued" => Self::Queued,
            "running" => Self::Running,
            "succeeded" => Self::Succeeded,
            "failed" => Self::Failed,
            "cancelled" => Self::Cancelled,
            other => {
                return Err(rusqlite::Error::FromSqlConversionFailure(
                    3,
                    rusqlite::types::Type::Text,
                    format!("unknown job state {other}").into(),
                ));
            }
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
const UNREADABLE_RESULT: &str = "The stored result of this job could not be read.";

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

/// A `SELECT` of the columns [`job_from_row`] reads, followed by `$tail`.
macro_rules! select_jobs {
    ($tail:literal) => {
        concat!(
            "SELECT public_id, kind, project, state, progress, message, result, error, created_at, updated_at, id \
             FROM jobs ",
            $tail
        )
    };
}
pub(crate) const LIST_ALL: &str = select_jobs!("WHERE id < ?1 ORDER BY id DESC LIMIT ?2");
pub(crate) const LIST_PROJECT: &str = select_jobs!("WHERE project = ?3 AND id < ?1 ORDER BY id DESC LIMIT ?2");
pub(crate) const BY_KEY: &str = select_jobs!("WHERE id = ?1");
pub(crate) const RECENT_OF_KIND: &str = select_jobs!("WHERE kind = ?1 ORDER BY id DESC LIMIT ?2");
pub(crate) const RECENT_OF_KIND_IN_PROJECT: &str =
    select_jobs!("WHERE project = ?3 AND kind = ?1 ORDER BY id DESC LIMIT ?2");
/// The columns of `select_jobs!`, then `input`.
pub(crate) const RECENT_WITH_INPUT: &str = "SELECT public_id, kind, project, state, progress, message, result, error, created_at, updated_at, id, input \
     FROM jobs WHERE kind = ?1 ORDER BY id DESC LIMIT ?2";
// The state list is the partial index's own, so that the planner can use it.
pub(crate) const UNFINISHED_IN_PROJECT: &str =
    select_jobs!("WHERE project = ?1 AND state IN ('queued', 'running') ORDER BY id DESC LIMIT ?2");
pub(crate) const KEY_OF: &str = "SELECT id FROM jobs WHERE public_id = ?1";
pub(crate) const FAIL_UNFINISHED: &str =
    "UPDATE jobs SET state = 'failed', error = ?1, updated_at = ?2 WHERE state IN ('queued', 'running')";
pub(crate) const PRUNE: &str =
    "DELETE FROM jobs WHERE state IN ('succeeded', 'failed', 'cancelled') AND updated_at < ?1";
pub(crate) const SET_RUNNING: &str =
    "UPDATE jobs SET state = 'running', updated_at = ?2 WHERE id = ?1 AND state = 'queued'";
pub(crate) const SET_PROGRESS: &str = "UPDATE jobs SET progress = ?2, message = coalesce(?3, message), \
     result = coalesce(?5, result), updated_at = ?4 WHERE id = ?1 AND state = 'running'";
pub(crate) const FINISH: &str = "UPDATE jobs SET state = ?2, result = ?3, error = ?4, \
     progress = coalesce(?5, progress), updated_at = ?6 WHERE id = ?1 AND state IN ('queued', 'running')";

fn job_from_row(row: &Row<'_>) -> rusqlite::Result<Job> {
    let id: String = row.get(0)?;
    let result: Option<String> = row.get(6)?;
    let mut job = Job {
        id: Uuid::parse_str(&id)
            .map_err(|e| rusqlite::Error::FromSqlConversionFailure(0, rusqlite::types::Type::Text, Box::new(e)))?,
        kind: row.get(1)?,
        project: row.get(2)?,
        state: JobState::parse(&row.get::<_, String>(3)?)?,
        progress: row.get(4)?,
        message: row.get(5)?,
        result: None,
        error: row.get(7)?,
        created_at: row.get(8)?,
        updated_at: row.get(9)?,
    };
    match result.map(|r| serde_json::from_str(&r)).transpose() {
        Ok(result) => job.result = result,
        // One bad row fails that job only, never the list it is in.
        Err(error) => {
            tracing::error!(job = %job.id, %error, "a stored job result could not be read");
            job.state = JobState::Failed;
            job.error = Some(UNREADABLE_RESULT.to_owned());
        }
    }
    Ok(job)
}

/// A row of `select_jobs!` with its integer key, to order rows of several reads.
fn keyed_job_from_row(row: &Row<'_>) -> rusqlite::Result<(i64, Job)> {
    Ok((row.get(10)?, job_from_row(row)?))
}

fn job_by_key(conn: &rusqlite::Connection, key: i64) -> Result<Job> {
    Ok(conn.query_row(BY_KEY, [key], job_from_row)?)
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
    /// Adds a queued job and returns its internal key and its wire form. In the same transaction it removes finished
    /// jobs older than [`JOB_RETENTION_MS`]; a take made by one of them stays, without its job.
    ///
    /// # Errors
    /// [`Error::Db`] on a failed insert.
    pub async fn insert_job(
        &self,
        kind: String,
        project: Option<String>,
        input: serde_json::Value,
    ) -> Result<(i64, Job)> {
        let input = serde_json::to_string(&input)?;
        self.run(move |c| {
            let now = now_ms();
            let tx = c.transaction()?;
            tx.execute(PRUNE, [now - JOB_RETENTION_MS])?;
            tx.execute(
                "INSERT INTO jobs (public_id, kind, project, state, input, created_at, updated_at) \
                 VALUES (?1, ?2, ?3, 'queued', ?4, ?5, ?5)",
                params![Uuid::new_v4().to_string(), kind, project, input, now],
            )?;
            let key = tx.last_insert_rowid();
            let job = job_by_key(&tx, key)?;
            tx.commit()?;
            Ok((key, job))
        })
        .await
    }

    /// A job by public id, with its internal key.
    ///
    /// # Errors
    /// [`Error::NotFound`] when no job has that id.
    pub async fn job(&self, id: Uuid) -> Result<(i64, Job)> {
        self.run(move |c| {
            let key: i64 =
                c.query_row(KEY_OF, [id.to_string()], |r| r.get(0)).optional()?.ok_or(Error::NotFound("job"))?;
            Ok((key, job_by_key(c, key)?))
        })
        .await
    }

    /// Marks a queued job running. False when it is no longer queued (it was cancelled), so it must not run.
    ///
    /// # Errors
    /// [`Error::Db`].
    pub async fn set_job_running(&self, key: i64) -> Result<bool> {
        self.run(move |c| Ok(c.execute(SET_RUNNING, params![key, now_ms()])? > 0)).await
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
        self.run(move |c| {
            c.execute(SET_PROGRESS, params![key, progress, message, now_ms(), finished])?;
            Ok(())
        })
        .await
    }

    /// Records how a job ended and returns it, or `None` when it had already ended: the first end stands.
    ///
    /// # Errors
    /// [`Error::Db`].
    pub async fn finish_job(&self, key: i64, outcome: JobOutcome) -> Result<Option<Job>> {
        let result = outcome.result.map(|v| serde_json::to_string(&v)).transpose()?;
        self.run(move |c| {
            let progress = if outcome.state == JobState::Succeeded { Some(1.0) } else { None };
            let changed =
                c.execute(FINISH, params![key, outcome.state.as_str(), result, outcome.error, progress, now_ms()])?;
            if changed == 0 { Ok(None) } else { job_by_key(c, key).map(Some) }
        })
        .await
    }

    /// Marks every queued or running job failed (they cannot survive a restart). Returns how many.
    ///
    /// # Errors
    /// [`Error::Db`].
    pub async fn fail_unfinished_jobs(&self, reason: &str) -> Result<usize> {
        let reason = reason.to_owned();
        self.run(move |c| Ok(c.execute(FAIL_UNFINISHED, params![reason, now_ms()])?)).await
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
        self.run(move |c| {
            Ok(c.prepare_cached(RECENT_WITH_INPUT)?
                .query_map(params![kind, limit], |row| {
                    let input: String = row.get(11)?;
                    Ok((job_from_row(row)?, serde_json::from_str(&input).unwrap_or_default()))
                })?
                .collect::<rusqlite::Result<Vec<_>>>()?)
        })
        .await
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
        self.run(move |c| {
            let mut found: Vec<(i64, Job)> = Vec::new();
            for kind in kinds {
                let rows = match &project {
                    Some(project) => c
                        .prepare_cached(RECENT_OF_KIND_IN_PROJECT)?
                        .query_map(params![kind, limit, project], keyed_job_from_row)?
                        .collect::<rusqlite::Result<Vec<_>>>()?,
                    None => c
                        .prepare_cached(RECENT_OF_KIND)?
                        .query_map(params![kind, limit], keyed_job_from_row)?
                        .collect::<rusqlite::Result<Vec<_>>>()?,
                };
                found.extend(rows);
            }
            found.sort_unstable_by_key(|(key, _)| std::cmp::Reverse(*key));
            found.truncate(usize::try_from(limit).unwrap_or(usize::MAX));
            Ok(found.into_iter().map(|(_, job)| job).collect())
        })
        .await
    }

    /// A project's newest `limit` queued or running jobs, however many finished ones are newer.
    ///
    /// # Errors
    /// [`Error::Db`].
    pub async fn unfinished_jobs(&self, project: String, limit: u32) -> Result<Vec<Job>> {
        self.run(move |c| {
            let jobs = c
                .prepare_cached(UNFINISHED_IN_PROJECT)?
                .query_map(params![project, limit], job_from_row)?
                .collect::<rusqlite::Result<Vec<_>>>()?;
            Ok(jobs)
        })
        .await
    }

    /// Lists jobs newest first, by keyset.
    ///
    /// # Errors
    /// [`Error::Invalid`] for a cursor that names no job, [`Error::Db`].
    pub async fn list_jobs(&self, filter: JobFilter, page: PageRequest) -> Result<Page<Job>> {
        let request = page.clone();
        let rows = self
            .run(move |c| {
                let before = match &page.cursor {
                    Some(cursor) => c
                        .query_row(KEY_OF, [cursor], |r| r.get::<_, i64>(0))
                        .optional()?
                        .ok_or_else(|| Error::Invalid("unknown cursor".into()))?,
                    None => i64::MAX,
                };
                let rows = match &filter.project {
                    Some(project) => c
                        .prepare_cached(LIST_PROJECT)?
                        .query_map(params![before, page.fetch(), project], job_from_row)?
                        .collect::<rusqlite::Result<Vec<_>>>()?,
                    None => c
                        .prepare_cached(LIST_ALL)?
                        .query_map(params![before, page.fetch()], job_from_row)?
                        .collect::<rusqlite::Result<Vec<_>>>()?,
                };
                Ok(rows)
            })
            .await?;
        Ok(Page::from_rows(rows, &request, |j| j.id.to_string()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::takes::NewTake;
    use crate::store::{query_plan, test_support};

    fn plan_uses(sql: &str, needle: &str) {
        let plan = query_plan(&test_support::connection(), sql);
        assert!(plan.iter().any(|l| l.contains(needle)), "{sql}\n{plan:?}");
        assert!(!plan.iter().any(|l| l.starts_with("SCAN jobs")), "{plan:?}");
    }

    #[test]
    fn every_job_query_uses_its_index() {
        plan_uses(LIST_ALL, "USING INTEGER PRIMARY KEY");
        plan_uses(LIST_PROJECT, "USING INDEX jobs_project_id");
        plan_uses(KEY_OF, "INDEX sqlite_autoindex_jobs_1");
        plan_uses(FAIL_UNFINISHED, "USING INDEX jobs_unfinished");
        for sql in [BY_KEY, SET_RUNNING, SET_PROGRESS, FINISH] {
            plan_uses(sql, "USING INTEGER PRIMARY KEY");
        }
    }

    #[test]
    fn jobs_of_a_kind_are_read_from_their_index_without_sorting() {
        for (sql, index) in [
            (RECENT_OF_KIND, "jobs_kind_id"),
            (RECENT_OF_KIND_IN_PROJECT, "jobs_project_kind_id"),
            (RECENT_WITH_INPUT, "jobs_kind_id"),
        ] {
            plan_uses(sql, index);
            let plan = query_plan(&test_support::connection(), sql);
            assert!(!plan.iter().any(|l| l.contains("TEMP B-TREE")), "{sql}: {plan:?}");
        }
    }

    #[test]
    fn a_projects_unfinished_jobs_are_read_from_their_index_without_sorting() {
        plan_uses(UNFINISHED_IN_PROJECT, "USING INDEX jobs_unfinished_project");
        let plan = query_plan(&test_support::connection(), UNFINISHED_IN_PROJECT);
        assert!(!plan.iter().any(|l| l.contains("TEMP B-TREE")), "{plan:?}");
    }

    #[tokio::test]
    async fn unfinished_jobs_are_one_projects_queued_and_running_ones_newest_first() {
        let (store, _dir) = test_support::store().await;
        let add = |project: &str| store.insert_job("k".into(), Some(project.into()), serde_json::Value::Null);
        let (_, queued) = add("p").await.unwrap();
        let (running_key, running) = add("p").await.unwrap();
        store.set_job_running(running_key).await.unwrap();
        for state in [JobState::Succeeded, JobState::Failed, JobState::Cancelled] {
            let (key, _) = add("p").await.unwrap();
            store.finish_job(key, JobOutcome { state, result: None, error: None }).await.unwrap();
        }
        add("q").await.unwrap();
        let of = |jobs: Vec<Job>| jobs.into_iter().map(|j| j.id).collect::<Vec<_>>();
        assert_eq!(of(store.unfinished_jobs("p".into(), 10).await.unwrap()), [running.id, queued.id]);
        assert_eq!(of(store.unfinished_jobs("p".into(), 1).await.unwrap()), [running.id]);
    }

    #[tokio::test]
    async fn recent_jobs_of_several_kinds_are_newest_first() {
        let (store, _dir) = test_support::store().await;
        let mut ids = Vec::new();
        for (kind, project) in [("a", "p"), ("b", "p"), ("other", "p"), ("a", "q"), ("b", "p")] {
            let (_, job) = store.insert_job(kind.into(), Some(project.into()), serde_json::Value::Null).await.unwrap();
            ids.push(job.id);
        }
        let of = |jobs: Vec<Job>| jobs.into_iter().map(|j| j.id).collect::<Vec<_>>();
        let all = store.recent_jobs_of_kinds(&["a", "b"], None, 10).await.unwrap();
        assert_eq!(of(all), [ids[4], ids[3], ids[1], ids[0]]);
        let in_p = store.recent_jobs_of_kinds(&["a", "b"], Some("p".into()), 2).await.unwrap();
        assert_eq!(of(in_p), [ids[4], ids[1]]);
    }

    #[tokio::test]
    async fn pages_by_keyset_and_filters_by_project() {
        let (store, _dir) = test_support::store().await;
        for i in 0..5 {
            let project = if i % 2 == 0 { Some("p1".to_owned()) } else { None };
            store.insert_job("k".into(), project, serde_json::json!({ "i": i })).await.unwrap();
        }
        let first = store.list_jobs(JobFilter::default(), PageRequest::new(None, Some(2)).unwrap()).await.unwrap();
        assert_eq!(first.items.len(), 2);
        let second =
            store.list_jobs(JobFilter::default(), PageRequest::new(first.next_cursor, Some(2)).unwrap()).await.unwrap();
        assert_eq!(second.items.len(), 2);
        assert!(second.items[0].created_at <= first.items[1].created_at);
        assert_ne!(second.items[0].id, first.items[1].id);
        let p1 = store.list_jobs(JobFilter { project: Some("p1".into()) }, PageRequest::first()).await.unwrap();
        assert_eq!(p1.items.len(), 3);
        assert!(p1.next_cursor.is_none());
    }

    /// A result that no longer parses must not pass for "succeeded with nothing".
    #[tokio::test]
    async fn an_unreadable_result_shows_as_a_failed_job() {
        let (store, _dir) = test_support::store().await;
        let (key, job) = store.insert_job("k".into(), Some("p".into()), serde_json::Value::Null).await.unwrap();
        let done =
            JobOutcome { state: JobState::Succeeded, result: Some(serde_json::json!({"file": "a"})), error: None };
        store.finish_job(key, done).await.unwrap();
        store
            .run(move |c| {
                c.execute("UPDATE jobs SET result = '{\"file\":' WHERE id = ?1", [key])?;
                Ok(())
            })
            .await
            .unwrap();

        let (_, read) = store.job(job.id).await.unwrap();
        let listed = store.list_jobs(JobFilter::default(), PageRequest::first()).await.unwrap().items;
        for job in [&read, &listed[0]] {
            assert_eq!(job.state, JobState::Failed);
            assert_eq!(job.result, None);
            assert_eq!(job.error.as_deref(), Some(UNREADABLE_RESULT));
        }
    }

    #[test]
    fn old_finished_jobs_are_found_by_their_index() {
        plan_uses(PRUNE, "jobs_finished_updated");
    }

    #[tokio::test]
    async fn a_new_job_removes_only_finished_jobs_past_retention() {
        let (store, _dir) = test_support::store().await;
        let add = || store.insert_job("k".into(), Some("p".into()), serde_json::Value::Null);
        let done = |key| store.finish_job(key, JobOutcome { state: JobState::Succeeded, result: None, error: None });
        let (old_key, old) = add().await.unwrap();
        done(old_key).await.unwrap();
        let (recent_key, recent) = add().await.unwrap();
        done(recent_key).await.unwrap();
        let (queued_key, queued) = add().await.unwrap();
        let take = store
            .insert_take(NewTake {
                project: "p".into(),
                clip: None,
                media_id: "m".into(),
                job: Some(old.id),
                provider: "hearth".into(),
                model: None,
                prompt: "a boat".into(),
            })
            .await
            .unwrap();
        let past = now_ms() - JOB_RETENTION_MS - 1;
        store
            .run(move |c| {
                c.execute("UPDATE jobs SET updated_at = ?1 WHERE id IN (?2, ?3)", params![past, old_key, queued_key])?;
                Ok(())
            })
            .await
            .unwrap();
        add().await.unwrap();
        assert!(matches!(store.job(old.id).await, Err(Error::NotFound(_))));
        assert_eq!(store.job(recent.id).await.unwrap().1.state, JobState::Succeeded);
        assert_eq!(store.job(queued.id).await.unwrap().1.state, JobState::Queued);
        assert_eq!(store.take(take.id).await.unwrap().job, None);
    }

    #[tokio::test]
    async fn the_first_end_of_a_job_stands() {
        let (store, _dir) = test_support::store().await;
        let succeeded = JobOutcome { state: JobState::Succeeded, result: Some(1.into()), error: None };
        let cancelled = JobOutcome { state: JobState::Cancelled, result: None, error: None };
        for (first, second) in [(&succeeded, &cancelled), (&cancelled, &succeeded)] {
            let (key, job) = store.insert_job("k".into(), None, serde_json::Value::Null).await.unwrap();
            assert!(store.finish_job(key, first.clone()).await.unwrap().is_some());
            assert_eq!(store.finish_job(key, second.clone()).await.unwrap(), None);
            assert!(!store.set_job_running(key).await.unwrap(), "an ended job started");
            let job = store.job(job.id).await.unwrap().1;
            assert_eq!((job.state, &job.result), (first.state, &first.result));
        }
    }

    #[tokio::test]
    async fn restart_fails_unfinished_jobs() {
        let (store, _dir) = test_support::store().await;
        let (key, _) = store.insert_job("k".into(), None, serde_json::Value::Null).await.unwrap();
        store.set_job_running(key).await.unwrap();
        let (done, _) = store.insert_job("k".into(), None, serde_json::Value::Null).await.unwrap();
        store
            .finish_job(done, JobOutcome { state: JobState::Succeeded, result: Some(1.into()), error: None })
            .await
            .unwrap();
        assert_eq!(store.fail_unfinished_jobs("restarted").await.unwrap(), 1);
        let page = store.list_jobs(JobFilter::default(), PageRequest::first()).await.unwrap();
        let failed = page.items.iter().find(|j| j.state == JobState::Failed).unwrap();
        assert_eq!(failed.error.as_deref(), Some("restarted"));
        assert_eq!(page.items.iter().filter(|j| j.state == JobState::Succeeded).count(), 1);
    }
}
