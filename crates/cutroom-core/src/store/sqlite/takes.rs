//! `takes` in `SQLite`.

use rusqlite::{OptionalExtension, Row, params};
use uuid::Uuid;

use super::{Db, jobs, uuid_at};
use crate::Result;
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
const LIST: &str = select_takes!("WHERE t.project = ?1 AND t.clip IS ?2 AND t.id < ?3 ORDER BY t.id DESC LIMIT ?4");
// A clip has few takes, so ordering them needs no index of its own beside the one that finds them.
const IN_USE: &str = "SELECT public_id FROM takes WHERE project = ?1 AND clip = ?2 \
     AND (media_id = ?3 OR used_at IS NOT NULL) ORDER BY media_id = ?3 DESC, used_at DESC, id DESC LIMIT 1";
const BY_KEY: &str = select_takes!("WHERE t.id = ?1");
const BY_PUBLIC_ID: &str = select_takes!("WHERE t.public_id = ?1");
const MARK_USED: &str = "UPDATE takes SET used_at = ?2 WHERE public_id = ?1";
const KEY_OF: &str = "SELECT id FROM takes WHERE public_id = ?1";

fn take_from_row(row: &Row<'_>) -> rusqlite::Result<Take> {
    Ok(Take {
        id: uuid_at(0, &row.get::<_, String>(0)?)?,
        project: row.get(1)?,
        clip: row.get(2)?,
        media_id: row.get(3)?,
        job: row.get::<_, Option<String>>(4)?.map(|t| uuid_at(4, &t)).transpose()?,
        provider: row.get(5)?,
        model: row.get(6)?,
        prompt: row.get(7)?,
        used_at: row.get(8)?,
        created_at: row.get(9)?,
    })
}

impl Db {
    /// Records a take; `None` when its job does not exist.
    pub(in crate::store) async fn insert_take(&self, id: Uuid, take: NewTake, now: i64) -> Result<Option<Take>> {
        self.run(move |c| {
            let job_key: Option<i64> = match take.job {
                Some(job) => match c.query_row(jobs::KEY_OF, [job.to_string()], |r| r.get(0)).optional()? {
                    Some(key) => Some(key),
                    None => return Ok(None),
                },
                None => None,
            };
            c.execute(
                "INSERT INTO takes (public_id, project, clip, media_id, job_id, provider, model, prompt, created_at) \
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
                params![
                    id.to_string(),
                    take.project,
                    take.clip,
                    take.media_id,
                    job_key,
                    take.provider,
                    take.model,
                    take.prompt,
                    now
                ],
            )?;
            let key = c.last_insert_rowid();
            Ok(Some(c.query_row(BY_KEY, [key], take_from_row)?))
        })
        .await
    }

    pub(in crate::store) async fn take(&self, id: Uuid) -> Result<Option<Take>> {
        self.run(move |c| Ok(c.query_row(BY_PUBLIC_ID, [id.to_string()], take_from_row).optional()?)).await
    }

    /// False when no take has that id.
    pub(in crate::store) async fn mark_take_used(&self, id: Uuid, now: i64) -> Result<bool> {
        self.run(move |c| Ok(c.execute(MARK_USED, params![id.to_string(), now])? > 0)).await
    }

    pub(in crate::store) async fn take_in_use(
        &self,
        project: String,
        clip: String,
        shown: Option<String>,
    ) -> Result<Option<Uuid>> {
        self.run(move |c| {
            let id: Option<String> =
                c.prepare_cached(IN_USE)?.query_row(params![project, clip, shown], |r| r.get(0)).optional()?;
            Ok(id.map(|id| uuid_at(0, &id)).transpose()?)
        })
        .await
    }

    /// Up to `fetch` takes older than the take `after`, newest first; `None` when no take has that id.
    pub(in crate::store) async fn list_takes(
        &self,
        project: String,
        clip: Option<String>,
        after: Option<Uuid>,
        fetch: i64,
    ) -> Result<Option<Vec<Take>>> {
        self.run(move |c| {
            let before: Option<i64> = match after {
                Some(id) => c.query_row(KEY_OF, [id.to_string()], |r| r.get(0)).optional()?,
                None => Some(i64::MAX),
            };
            let Some(before) = before else { return Ok(None) };
            let rows = c
                .prepare_cached(LIST)?
                .query_map(params![project, clip, before, fetch], take_from_row)?
                .collect::<rusqlite::Result<Vec<_>>>()?;
            Ok(Some(rows))
        })
        .await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::sqlite::{connection, query_plan};

    #[test]
    fn take_queries_use_their_index() {
        let conn = connection();
        for sql in [LIST, IN_USE] {
            let plan = query_plan(&conn, sql);
            assert!(plan.iter().any(|l| l.contains("takes_project_clip_id (project=? AND clip=?")), "{plan:?}");
            assert!(!plan.iter().any(|l| l.starts_with("SCAN")), "{plan:?}");
        }
        assert!(query_plan(&conn, KEY_OF).iter().any(|l| l.contains("sqlite_autoindex_takes_1")));
        for (sql, index) in [
            (BY_KEY, "USING INTEGER PRIMARY KEY"),
            (BY_PUBLIC_ID, "sqlite_autoindex_takes_1"),
            (MARK_USED, "sqlite_autoindex_takes_1"),
        ] {
            let plan = query_plan(&conn, sql);
            assert!(plan.iter().any(|l| l.contains(index)), "{sql}: {plan:?}");
            assert!(!plan.iter().any(|l| l.starts_with("SCAN")), "{sql}: {plan:?}");
        }
    }
}
