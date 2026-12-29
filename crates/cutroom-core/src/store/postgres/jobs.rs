//! `jobs` in `PostgreSQL`.

use std::error::Error as StdError;

use tokio_postgres::types::{FromSql, Type};
use uuid::Uuid;

use super::{Db, count};
use crate::Result;
use crate::postgres::{Row, execute, row, rows};
use crate::store::jobs::{Job, JobState, KeyedJob};

/// The columns [`keyed_job`] reads.
macro_rules! job_columns {
    () => {
        "public_id, kind, project, state, progress, message, result, error, created_at, updated_at, id"
    };
}
/// A `SELECT` of [`job_columns`], followed by `$tail`.
macro_rules! select_jobs {
    ($tail:literal) => {
        concat!("SELECT ", job_columns!(), " FROM jobs ", $tail)
    };
}
const INSERT: &str = concat!(
    "INSERT INTO jobs (public_id, kind, project, state, input, created_at, updated_at) \
     VALUES ($1, $2, $3, 'queued', $4, $5, $5) RETURNING ",
    job_columns!()
);
const LIST_ALL: &str = select_jobs!("WHERE id < $1 ORDER BY id DESC LIMIT $2");
const LIST_PROJECT: &str = select_jobs!("WHERE project = $3 AND id < $1 ORDER BY id DESC LIMIT $2");
const BY_PUBLIC_ID: &str = select_jobs!("WHERE public_id = $1");
const RECENT_OF_KIND: &str = select_jobs!("WHERE kind = $1 ORDER BY id DESC LIMIT $2");
const RECENT_OF_KIND_IN_PROJECT: &str = select_jobs!("WHERE project = $3 AND kind = $1 ORDER BY id DESC LIMIT $2");
/// [`job_columns`], then `input`.
const RECENT_WITH_INPUT: &str =
    concat!("SELECT ", job_columns!(), ", input FROM jobs WHERE kind = $1 ORDER BY id DESC LIMIT $2");
// The state lists are the partial indexes' own, so that the planner can use them.
const UNFINISHED_IN_PROJECT: &str =
    select_jobs!("WHERE project = $1 AND state IN ('queued', 'running') ORDER BY id DESC LIMIT $2");
const KEY_OF: &str = "SELECT id FROM jobs WHERE public_id = $1";
const FAIL_UNFINISHED: &str =
    "UPDATE jobs SET state = 'failed', error = $1, updated_at = $2 WHERE state IN ('queued', 'running')";
/// Takes a public id, or finds it taken. A transaction that is adding the same id is waited for by the unique index
/// (<https://www.postgresql.org/docs/18/index-unique-checks.html>); a `DELETE` alone would not see its row.
const TAKE_ID: &str = "INSERT INTO jobs (public_id, kind, state, input, created_at, updated_at) \
     VALUES ($1, '', 'cancelled', 'null', 0, 0) ON CONFLICT (public_id) DO NOTHING";
const DISCARD: &str = "DELETE FROM jobs WHERE public_id = $1";
/// The oldest hundred, which a start of a job each time keeps up with. A bounded piece is read from the index, however
/// many the planner expects to be old; rows another start is removing are left to it.
const PRUNE: &str = "DELETE FROM jobs WHERE id = ANY(ARRAY( \
         SELECT id FROM jobs WHERE state IN ('succeeded', 'failed', 'cancelled') AND updated_at < $1 \
         ORDER BY updated_at LIMIT 100 FOR UPDATE SKIP LOCKED))";
const SET_RUNNING: &str = "UPDATE jobs SET state = 'running', updated_at = $2 WHERE id = $1 AND state = 'queued'";
const SET_PROGRESS: &str = "UPDATE jobs SET progress = $2, message = coalesce($3, message), \
     result = coalesce($5, result), updated_at = $4 WHERE id = $1 AND state = 'running'";
const FINISH: &str = concat!(
    "UPDATE jobs SET state = $2, result = $3, error = $4, progress = coalesce($5, progress), updated_at = $6 \
     WHERE id = $1 AND state IN ('queued', 'running') RETURNING ",
    job_columns!()
);

impl<'a> FromSql<'a> for JobState {
    fn from_sql(ty: &Type, raw: &'a [u8]) -> std::result::Result<Self, Box<dyn StdError + Sync + Send>> {
        let text = <&str>::from_sql(ty, raw)?;
        Self::parse(text).ok_or_else(|| format!("unknown job state {text}").into())
    }

    fn accepts(ty: &Type) -> bool {
        <&str as FromSql>::accepts(ty)
    }
}

/// A row of [`job_columns`].
fn keyed_job(row: &Row) -> Result<KeyedJob> {
    let job = Job {
        id: row.try_get(0)?,
        kind: row.try_get(1)?,
        project: row.try_get(2)?,
        state: row.try_get(3)?,
        progress: row.try_get(4)?,
        message: row.try_get(5)?,
        result: None,
        error: row.try_get(7)?,
        created_at: row.try_get(8)?,
        updated_at: row.try_get(9)?,
    };
    Ok((row.try_get(10)?, job.with_stored_result(row.try_get(6)?)))
}

fn job(row: &Row) -> Result<Job> {
    Ok(keyed_job(row)?.1)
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
        let mut client = self.client().await?;
        let tx = client.transaction().await?;
        execute(&tx, PRUNE, &[&prune_before]).await?;
        let insert = tx.prepare_cached(INSERT).await?;
        let added = keyed_job(&tx.query_one(&insert, &[&id, &kind, &project, &input, &now]).await?)?;
        tx.commit().await?;
        Ok(added)
    }

    /// Removes a job, once no other transaction is still adding it.
    pub(in crate::store) async fn discard_job(&self, id: Uuid) -> Result<()> {
        let mut client = self.client().await?;
        let tx = client.transaction().await?;
        execute(&tx, TAKE_ID, &[&id]).await?;
        execute(&tx, DISCARD, &[&id]).await?;
        Ok(tx.commit().await?)
    }

    pub(in crate::store) async fn job(&self, id: Uuid) -> Result<Option<KeyedJob>> {
        self.row(BY_PUBLIC_ID, &[&id]).await?.as_ref().map(keyed_job).transpose()
    }

    pub(in crate::store) async fn set_job_running(&self, key: i64, now: i64) -> Result<bool> {
        Ok(self.execute(SET_RUNNING, &[&key, &now]).await? > 0)
    }

    pub(in crate::store) async fn set_job_progress(
        &self,
        key: i64,
        progress: f64,
        message: Option<String>,
        finished: Option<String>,
        now: i64,
    ) -> Result<()> {
        self.execute(SET_PROGRESS, &[&key, &progress, &message, &now, &finished]).await?;
        Ok(())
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
        let ended = self.row(FINISH, &[&key, &state.as_str(), &result, &error, &progress, &now]).await?;
        ended.as_ref().map(job).transpose()
    }

    pub(in crate::store) async fn fail_unfinished_jobs(&self, reason: String, now: i64) -> Result<usize> {
        Ok(count(self.execute(FAIL_UNFINISHED, &[&reason, &now]).await?))
    }

    /// Jobs of a kind, newest first, each with the JSON it was submitted with.
    pub(in crate::store) async fn recent_jobs_with_input(
        &self,
        kind: &'static str,
        limit: u32,
    ) -> Result<Vec<(Job, String)>> {
        let found = self.rows(RECENT_WITH_INPUT, &[&kind, &i64::from(limit)]).await?;
        found.iter().map(|row| Ok((job(row)?, row.try_get(11)?))).collect()
    }

    /// The newest `limit` jobs of each kind, one kind after the other.
    pub(in crate::store) async fn recent_jobs_of_kinds(
        &self,
        kinds: &'static [&'static str],
        project: Option<String>,
        limit: u32,
    ) -> Result<Vec<KeyedJob>> {
        let client = self.client().await?;
        let limit = i64::from(limit);
        let mut found = Vec::new();
        for kind in kinds {
            let of_kind = match &project {
                Some(project) => rows(&client, RECENT_OF_KIND_IN_PROJECT, &[kind, &limit, project]).await?,
                None => rows(&client, RECENT_OF_KIND, &[kind, &limit]).await?,
            };
            for row in &of_kind {
                found.push(keyed_job(row)?);
            }
        }
        Ok(found)
    }

    pub(in crate::store) async fn unfinished_jobs(&self, project: String, limit: u32) -> Result<Vec<Job>> {
        self.rows(UNFINISHED_IN_PROJECT, &[&project, &i64::from(limit)]).await?.iter().map(job).collect()
    }

    /// Up to `fetch` jobs older than the job `after`, newest first; `None` when no job has that id.
    pub(in crate::store) async fn list_jobs(
        &self,
        project: Option<String>,
        after: Option<Uuid>,
        fetch: i64,
    ) -> Result<Option<Vec<Job>>> {
        let client = self.client().await?;
        let before: i64 = match after {
            Some(id) => match row(&client, KEY_OF, &[&id]).await? {
                Some(found) => found.try_get(0)?,
                None => return Ok(None),
            },
            None => i64::MAX,
        };
        let page = match &project {
            Some(project) => rows(&client, LIST_PROJECT, &[&before, &fetch, project]).await?,
            None => rows(&client, LIST_ALL, &[&before, &fetch]).await?,
        };
        page.iter().map(job).collect::<Result<_>>().map(Some)
    }
}

#[cfg(all(test, feature = "postgres-tests"))]
mod tests {
    use super::*;
    use crate::postgres::testing::database;
    use crate::store::postgres::tests::plan;

    /// The server can still be at a commit when the client has lost its connection and asks on another one.
    #[tokio::test]
    async fn a_discard_waits_for_the_insert_it_is_about() {
        let db = Db::open(&database().await.unwrap()).await.unwrap();
        let id = Uuid::new_v4();
        let mut client = db.client().await.unwrap();
        let adding = client.transaction().await.unwrap();
        execute(&adding, INSERT, &[&id, &"k", &None::<String>, &"null", &1_i64]).await.unwrap();
        let discarding = tokio::spawn({
            let db = db.clone();
            async move { db.discard_job(id).await }
        });
        let waiting = async {
            let waits =
                "SELECT 1 FROM pg_stat_activity WHERE datname = current_database() AND wait_event_type = 'Lock'";
            while !discarding.is_finished() && db.row(waits, &[]).await.unwrap().is_none() {
                tokio::time::sleep(std::time::Duration::from_millis(20)).await;
            }
        };
        tokio::time::timeout(std::time::Duration::from_secs(4), waiting).await.unwrap();
        adding.commit().await.unwrap();
        discarding.await.unwrap().unwrap();
        assert_eq!(db.job(id).await.unwrap(), None);
    }

    #[tokio::test]
    async fn one_job_is_found_by_its_key() {
        for sql in [BY_PUBLIC_ID, KEY_OF, DISCARD] {
            plan(sql).await.uses(&["jobs_public_id_key"]);
        }
        plan(TAKE_ID).await.conflicts_on("jobs_public_id_key");
        for sql in [SET_RUNNING, SET_PROGRESS, FINISH] {
            plan(sql).await.uses(&["jobs_pkey"]);
        }
    }

    #[tokio::test]
    async fn every_job_list_is_read_from_its_index_without_sorting() {
        for (sql, index) in [
            (LIST_ALL, "jobs_pkey"),
            (LIST_PROJECT, "jobs_project_id"),
            (RECENT_OF_KIND, "jobs_kind_id"),
            (RECENT_OF_KIND_IN_PROJECT, "jobs_project_kind_id"),
            (RECENT_WITH_INPUT, "jobs_kind_id"),
            (UNFINISHED_IN_PROJECT, "jobs_unfinished_project"),
        ] {
            plan(sql).await.uses_unsorted(&[index]);
        }
    }

    #[tokio::test]
    async fn unfinished_and_old_jobs_are_found_by_their_index() {
        plan(FAIL_UNFINISHED).await.uses(&["jobs_unfinished_project"]);
        plan(PRUNE).await.uses_unsorted(&["jobs_finished_updated", "jobs_pkey"]);
    }
}
