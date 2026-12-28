//! `takes` in `PostgreSQL`.

use uuid::Uuid;

use super::Db;
use crate::Result;
use crate::postgres::{Row, row, rows};
use crate::store::takes::{NewTake, Take};

/// A `SELECT` of the columns [`take_from_row`] reads, followed by `$tail`.
macro_rules! select_takes {
    ($tail:literal) => {
        concat!(
            "SELECT t.public_id, t.project, t.clip, t.media_id, j.public_id, t.provider, t.model, t.prompt, \
             t.used_at, t.created_at FROM takes t LEFT JOIN jobs j ON j.id = t.job_id ",
            $tail
        )
    };
}
const LIST_OF_CLIP: &str =
    select_takes!("WHERE t.project = $1 AND t.clip = $4 AND t.id < $2 ORDER BY t.id DESC LIMIT $3");
const LIST_LOOSE: &str =
    select_takes!("WHERE t.project = $1 AND t.clip IS NULL AND t.id < $2 ORDER BY t.id DESC LIMIT $3");
// A clip has few takes, so ordering them needs no index of its own beside the one that finds them.
const IN_USE: &str = "SELECT public_id FROM takes WHERE project = $1 AND clip = $2 \
     AND (media_id = $3 OR used_at IS NOT NULL) \
     ORDER BY media_id = $3 DESC, used_at DESC NULLS LAST, id DESC LIMIT 1";
const BY_KEY: &str = select_takes!("WHERE t.id = $1");
const BY_PUBLIC_ID: &str = select_takes!("WHERE t.public_id = $1");
const MARK_USED: &str = "UPDATE takes SET used_at = $2 WHERE public_id = $1";
const KEY_OF: &str = "SELECT id FROM takes WHERE public_id = $1";
/// The job stays until the take that names it is written: a new job may be removing old ones.
const JOB_OF: &str = "SELECT id FROM jobs WHERE public_id = $1 FOR KEY SHARE";
const INSERT: &str = "INSERT INTO takes (public_id, project, clip, media_id, job_id, provider, model, prompt, created_at) \
     VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9) RETURNING id";

fn take_from_row(row: &Row) -> Result<Take> {
    Ok(Take {
        id: row.try_get(0)?,
        project: row.try_get(1)?,
        clip: row.try_get(2)?,
        media_id: row.try_get(3)?,
        job: row.try_get(4)?,
        provider: row.try_get(5)?,
        model: row.try_get(6)?,
        prompt: row.try_get(7)?,
        used_at: row.try_get(8)?,
        created_at: row.try_get(9)?,
    })
}

impl Db {
    /// Records a take; `None` when its job does not exist.
    pub(in crate::store) async fn insert_take(&self, id: Uuid, take: NewTake, now: i64) -> Result<Option<Take>> {
        let mut client = self.client().await?;
        let tx = client.transaction().await?;
        let job_key: Option<i64> = match take.job {
            Some(job) => match row(&tx, JOB_OF, &[&job]).await? {
                Some(found) => Some(found.try_get(0)?),
                None => return Ok(None),
            },
            None => None,
        };
        let NewTake { project, clip, media_id, provider, model, prompt, .. } = take;
        let insert = tx.prepare_cached(INSERT).await?;
        let added = tx
            .query_one(&insert, &[&id, &project, &clip, &media_id, &job_key, &provider, &model, &prompt, &now])
            .await?;
        let made = row(&tx, BY_KEY, &[&added.try_get::<_, i64>(0)?]).await?;
        tx.commit().await?;
        made.as_ref().map(take_from_row).transpose()
    }

    pub(in crate::store) async fn take(&self, id: Uuid) -> Result<Option<Take>> {
        self.row(BY_PUBLIC_ID, &[&id]).await?.as_ref().map(take_from_row).transpose()
    }

    /// False when no take has that id.
    pub(in crate::store) async fn mark_take_used(&self, id: Uuid, now: i64) -> Result<bool> {
        Ok(self.execute(MARK_USED, &[&id, &now]).await? > 0)
    }

    pub(in crate::store) async fn take_in_use(
        &self,
        project: String,
        clip: String,
        shown: Option<String>,
    ) -> Result<Option<Uuid>> {
        let found = self.row(IN_USE, &[&project, &clip, &shown]).await?;
        found.map(|row| Ok(row.try_get(0)?)).transpose()
    }

    /// Up to `fetch` takes older than the take `after`, newest first; `None` when no take has that id.
    pub(in crate::store) async fn list_takes(
        &self,
        project: String,
        clip: Option<String>,
        after: Option<Uuid>,
        fetch: i64,
    ) -> Result<Option<Vec<Take>>> {
        let client = self.client().await?;
        let before: i64 = match after {
            Some(id) => match row(&client, KEY_OF, &[&id]).await? {
                Some(found) => found.try_get(0)?,
                None => return Ok(None),
            },
            None => i64::MAX,
        };
        let page = match &clip {
            Some(clip) => rows(&client, LIST_OF_CLIP, &[&project, &before, &fetch, clip]).await?,
            None => rows(&client, LIST_LOOSE, &[&project, &before, &fetch]).await?,
        };
        page.iter().map(take_from_row).collect::<Result<_>>().map(Some)
    }
}

#[cfg(all(test, feature = "postgres-tests"))]
mod tests {
    use super::*;
    use crate::store::postgres::tests::plan;

    #[tokio::test]
    async fn take_queries_use_their_index() {
        plan(LIST_OF_CLIP).await.uses_unsorted(&["takes_project_clip_id", "jobs_pkey"]);
        plan(LIST_LOOSE).await.uses_unsorted(&["takes_loose_project_id", "jobs_pkey"]);
        plan(IN_USE).await.uses(&["takes_project_clip_id"]);
        plan(BY_KEY).await.uses(&["takes_pkey", "jobs_pkey"]);
        plan(BY_PUBLIC_ID).await.uses(&["takes_public_id_key", "jobs_pkey"]);
        for sql in [MARK_USED, KEY_OF] {
            plan(sql).await.uses(&["takes_public_id_key"]);
        }
        plan(JOB_OF).await.uses(&["jobs_public_id_key"]);
    }
}
