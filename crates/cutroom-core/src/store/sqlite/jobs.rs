//! `jobs` in `SQLite`.

use rusqlite::{OptionalExtension, Row, params};
use uuid::Uuid;

use super::{Db, uuid_at};
use crate::Result;
use crate::store::jobs::{Job, JobState, KeyedJob};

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
const LIST_ALL: &str = select_jobs!("WHERE id < ?1 ORDER BY id DESC LIMIT ?2");
const LIST_PROJECT: &str = select_jobs!("WHERE project = ?3 AND id < ?1 ORDER BY id DESC LIMIT ?2");
const BY_KEY: &str = select_jobs!("WHERE id = ?1");
const RECENT_OF_KIND: &str = select_jobs!("WHERE kind = ?1 ORDER BY id DESC LIMIT ?2");
const RECENT_OF_KIND_IN_PROJECT: &str = select_jobs!("WHERE project = ?3 AND kind = ?1 ORDER BY id DESC LIMIT ?2");
/// The columns of `select_jobs!`, then `input`.
const RECENT_WITH_INPUT: &str = "SELECT public_id, kind, project, state, progress, message, result, error, created_at, updated_at, id, input \
     FROM jobs WHERE kind = ?1 ORDER BY id DESC LIMIT ?2";
// The state list is the partial index's own, so that the planner can use it.
const UNFINISHED_IN_PROJECT: &str =
    select_jobs!("WHERE project = ?1 AND state IN ('queued', 'running') ORDER BY id DESC LIMIT ?2");
pub(super) const KEY_OF: &str = "SELECT id FROM jobs WHERE public_id = ?1";
const FAIL_UNFINISHED: &str =
    "UPDATE jobs SET state = 'failed', error = ?1, updated_at = ?2 WHERE state IN ('queued', 'running')";
const DISCARD: &str = "DELETE FROM jobs WHERE public_id = ?1";
const PRUNE: &str = "DELETE FROM jobs WHERE state IN ('succeeded', 'failed', 'cancelled') AND updated_at < ?1";
const SET_RUNNING: &str = "UPDATE jobs SET state = 'running', updated_at = ?2 WHERE id = ?1 AND state = 'queued'";
const SET_PROGRESS: &str = "UPDATE jobs SET progress = ?2, message = coalesce(?3, message), \
     result = coalesce(?5, result), updated_at = ?4 WHERE id = ?1 AND state = 'running'";
const FINISH: &str = "UPDATE jobs SET state = ?2, result = ?3, error = ?4, \
     progress = coalesce(?5, progress), updated_at = ?6 WHERE id = ?1 AND state IN ('queued', 'running')";

fn state_at(column: usize, text: &str) -> rusqlite::Result<JobState> {
    JobState::parse(text).ok_or_else(|| {
        let unknown = format!("unknown job state {text}").into();
        rusqlite::Error::FromSqlConversionFailure(column, rusqlite::types::Type::Text, unknown)
    })
}

fn job_from_row(row: &Row<'_>) -> rusqlite::Result<Job> {
    let job = Job {
        id: uuid_at(0, &row.get::<_, String>(0)?)?,
        kind: row.get(1)?,
        project: row.get(2)?,
        state: state_at(3, &row.get::<_, String>(3)?)?,
        progress: row.get(4)?,
        message: row.get(5)?,
        result: None,
        error: row.get(7)?,
        created_at: row.get(8)?,
        updated_at: row.get(9)?,
    };
    Ok(job.with_stored_result(row.get(6)?))
}

/// A row of `select_jobs!` with its integer key.
fn keyed_job_from_row(row: &Row<'_>) -> rusqlite::Result<KeyedJob> {
    Ok((row.get(10)?, job_from_row(row)?))
}

fn job_by_key(conn: &rusqlite::Connection, key: i64) -> Result<Job> {
    Ok(conn.query_row(BY_KEY, [key], job_from_row)?)
}

impl Db {
    /// Removes finished jobs last changed before `prune_before`, then adds a queued one, in one transaction.
    pub(in crate::store) async fn insert_job(
        &self,
        id: Uuid,
        kind: String,
        project: Option<String>,
        input: String,
        now: i64,
        prune_before: i64,
    ) -> Result<KeyedJob> {
        self.run(move |c| {
            let tx = c.transaction()?;
            tx.execute(PRUNE, [prune_before])?;
            tx.execute(
                "INSERT INTO jobs (public_id, kind, project, state, input, created_at, updated_at) \
                 VALUES (?1, ?2, ?3, 'queued', ?4, ?5, ?5)",
                params![id.to_string(), kind, project, input, now],
            )?;
            let key = tx.last_insert_rowid();
            let job = job_by_key(&tx, key)?;
            tx.commit()?;
            Ok((key, job))
        })
        .await
    }

    /// Removes a job. There is one writer at a time, so no insert can still be under way.
    pub(in crate::store) async fn discard_job(&self, id: Uuid) -> Result<()> {
        self.run(move |c| {
            c.execute(DISCARD, [id.to_string()])?;
            Ok(())
        })
        .await
    }

    pub(in crate::store) async fn job(&self, id: Uuid) -> Result<Option<KeyedJob>> {
        self.run(move |c| {
            let key: Option<i64> = c.query_row(KEY_OF, [id.to_string()], |r| r.get(0)).optional()?;
            key.map(|key| Ok((key, job_by_key(c, key)?))).transpose()
        })
        .await
    }

    pub(in crate::store) async fn set_job_running(&self, key: i64, now: i64) -> Result<bool> {
        self.run(move |c| Ok(c.execute(SET_RUNNING, params![key, now])? > 0)).await
    }

    pub(in crate::store) async fn set_job_progress(
        &self,
        key: i64,
        progress: f64,
        message: Option<String>,
        finished: Option<String>,
        now: i64,
    ) -> Result<()> {
        self.run(move |c| {
            c.execute(SET_PROGRESS, params![key, progress, message, now, finished])?;
            Ok(())
        })
        .await
    }

    /// Ends a job that has not ended; `None` when it had.
    pub(in crate::store) async fn finish_job(
        &self,
        key: i64,
        state: JobState,
        result: Option<String>,
        error: Option<String>,
        progress: Option<f64>,
        now: i64,
    ) -> Result<Option<Job>> {
        self.run(move |c| {
            let changed = c.execute(FINISH, params![key, state.as_str(), result, error, progress, now])?;
            if changed == 0 { Ok(None) } else { job_by_key(c, key).map(Some) }
        })
        .await
    }

    pub(in crate::store) async fn fail_unfinished_jobs(&self, reason: String, now: i64) -> Result<usize> {
        self.run(move |c| Ok(c.execute(FAIL_UNFINISHED, params![reason, now])?)).await
    }

    /// Jobs of a kind, newest first, each with the JSON it was submitted with.
    pub(in crate::store) async fn recent_jobs_with_input(
        &self,
        kind: &'static str,
        limit: u32,
    ) -> Result<Vec<(Job, String)>> {
        self.run(move |c| {
            Ok(c.prepare_cached(RECENT_WITH_INPUT)?
                .query_map(params![kind, limit], |row| Ok((job_from_row(row)?, row.get(11)?)))?
                .collect::<rusqlite::Result<Vec<_>>>()?)
        })
        .await
    }

    /// The newest `limit` jobs of each kind, one kind after the other.
    pub(in crate::store) async fn recent_jobs_of_kinds(
        &self,
        kinds: &'static [&'static str],
        project: Option<String>,
        limit: u32,
    ) -> Result<Vec<KeyedJob>> {
        self.run(move |c| {
            let mut found = Vec::new();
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
            Ok(found)
        })
        .await
    }

    pub(in crate::store) async fn unfinished_jobs(&self, project: String, limit: u32) -> Result<Vec<Job>> {
        self.run(move |c| {
            Ok(c.prepare_cached(UNFINISHED_IN_PROJECT)?
                .query_map(params![project, limit], job_from_row)?
                .collect::<rusqlite::Result<Vec<_>>>()?)
        })
        .await
    }

    /// Up to `fetch` jobs older than the job `after`, newest first; `None` when no job has that id.
    pub(in crate::store) async fn list_jobs(
        &self,
        project: Option<String>,
        after: Option<Uuid>,
        fetch: i64,
    ) -> Result<Option<Vec<Job>>> {
        self.run(move |c| {
            let before = match after {
                Some(id) => c.query_row(KEY_OF, [id.to_string()], |r| r.get(0)).optional()?,
                None => Some(i64::MAX),
            };
            let Some(before) = before else { return Ok(None) };
            let rows = match &project {
                Some(project) => c
                    .prepare_cached(LIST_PROJECT)?
                    .query_map(params![before, fetch, project], job_from_row)?
                    .collect::<rusqlite::Result<Vec<_>>>()?,
                None => c
                    .prepare_cached(LIST_ALL)?
                    .query_map(params![before, fetch], job_from_row)?
                    .collect::<rusqlite::Result<Vec<_>>>()?,
            };
            Ok(Some(rows))
        })
        .await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::sqlite::{connection, query_plan};

    fn plan_uses(sql: &str, needle: &str) {
        let plan = query_plan(&connection(), sql);
        assert!(plan.iter().any(|l| l.contains(needle)), "{sql}\n{plan:?}");
        assert!(!plan.iter().any(|l| l.starts_with("SCAN jobs")), "{plan:?}");
    }

    #[test]
    fn every_job_query_uses_its_index() {
        plan_uses(LIST_ALL, "USING INTEGER PRIMARY KEY");
        plan_uses(LIST_PROJECT, "USING INDEX jobs_project_id");
        plan_uses(KEY_OF, "INDEX sqlite_autoindex_jobs_1");
        plan_uses(DISCARD, "INDEX sqlite_autoindex_jobs_1");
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
            let plan = query_plan(&connection(), sql);
            assert!(!plan.iter().any(|l| l.contains("TEMP B-TREE")), "{sql}: {plan:?}");
        }
    }

    #[test]
    fn a_projects_unfinished_jobs_are_read_from_their_index_without_sorting() {
        plan_uses(UNFINISHED_IN_PROJECT, "USING INDEX jobs_unfinished_project");
        let plan = query_plan(&connection(), UNFINISHED_IN_PROJECT);
        assert!(!plan.iter().any(|l| l.contains("TEMP B-TREE")), "{plan:?}");
    }

    #[test]
    fn old_finished_jobs_are_found_by_their_index() {
        plan_uses(PRUNE, "jobs_finished_updated");
    }
}
