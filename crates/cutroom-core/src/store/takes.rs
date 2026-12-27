//! The `takes` table: generated alternatives for a clip (the gen lane's job bodies write them; the takes routes read).

use rusqlite::{OptionalExtension, Row, params};
use serde::Serialize;
use uuid::Uuid;

use super::Store;
use crate::{Error, Page, PageRequest, Result, now_ms};

/// One generated take, as the API shows it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, utoipa::ToSchema)]
pub struct Take {
    /// Public id.
    pub id: Uuid,
    /// The engine project.
    pub project: String,
    /// The engine clip the take is for, if any.
    pub clip: Option<String>,
    /// The engine media id of the generated file.
    pub media_id: String,
    /// The job that made it, if it still exists.
    pub job: Option<Uuid>,
    /// Which provider made it (for example `hearth`).
    pub provider: String,
    /// The provider's model id.
    pub model: Option<String>,
    /// The prompt it was made from.
    pub prompt: String,
    /// When it was last put on the timeline.
    pub used_at: Option<i64>,
    /// When it was made.
    pub created_at: i64,
}

/// What a new take records.
#[derive(Clone, Debug)]
pub struct NewTake {
    /// The engine project.
    pub project: String,
    /// The engine clip, if any.
    pub clip: Option<String>,
    /// The engine media id.
    pub media_id: String,
    /// The job that made it.
    pub job: Option<Uuid>,
    /// Provider name.
    pub provider: String,
    /// Model id.
    pub model: Option<String>,
    /// Prompt.
    pub prompt: String,
}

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
pub(crate) const LIST: &str =
    select_takes!("WHERE t.project = ?1 AND t.clip IS ?2 AND t.id < ?3 ORDER BY t.id DESC LIMIT ?4");
// A clip has few takes, so ordering them needs no index of its own beside the one that finds them.
pub(crate) const IN_USE: &str = "SELECT public_id FROM takes WHERE project = ?1 AND clip = ?2 \
     AND (media_id = ?3 OR used_at IS NOT NULL) ORDER BY media_id = ?3 DESC, used_at DESC, id DESC LIMIT 1";
pub(crate) const BY_KEY: &str = select_takes!("WHERE t.id = ?1");
pub(crate) const BY_PUBLIC_ID: &str = select_takes!("WHERE t.public_id = ?1");
pub(crate) const MARK_USED: &str = "UPDATE takes SET used_at = ?2 WHERE public_id = ?1";
pub(crate) const KEY_OF: &str = "SELECT id FROM takes WHERE public_id = ?1";

fn uuid_at(column: usize, text: &str) -> rusqlite::Result<Uuid> {
    Uuid::parse_str(text)
        .map_err(|e| rusqlite::Error::FromSqlConversionFailure(column, rusqlite::types::Type::Text, Box::new(e)))
}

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

impl Store {
    /// Records a take.
    ///
    /// # Errors
    /// [`Error::NotFound`] when `job` names no job; [`Error::Db`].
    pub async fn insert_take(&self, take: NewTake) -> Result<Take> {
        self.run(move |c| {
            let job_key: Option<i64> = match take.job {
                Some(job) => Some(
                    c.query_row(super::jobs::KEY_OF, [job.to_string()], |r| r.get(0))
                        .optional()?
                        .ok_or(Error::NotFound("job"))?,
                ),
                None => None,
            };
            c.execute(
                "INSERT INTO takes (public_id, project, clip, media_id, job_id, provider, model, prompt, created_at) \
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
                params![
                    Uuid::new_v4().to_string(),
                    take.project,
                    take.clip,
                    take.media_id,
                    job_key,
                    take.provider,
                    take.model,
                    take.prompt,
                    now_ms()
                ],
            )?;
            let key = c.last_insert_rowid();
            Ok(c.query_row(BY_KEY, [key], take_from_row)?)
        })
        .await
    }

    /// A take by public id.
    ///
    /// # Errors
    /// [`Error::NotFound`]; [`Error::Db`].
    pub async fn take(&self, id: Uuid) -> Result<Take> {
        self.run(move |c| {
            c.query_row(BY_PUBLIC_ID, [id.to_string()], take_from_row).optional()?.ok_or(Error::NotFound("take"))
        })
        .await
    }

    /// Records that a take was put on the timeline now.
    ///
    /// # Errors
    /// [`Error::NotFound`]; [`Error::Db`].
    pub async fn mark_take_used(&self, id: Uuid) -> Result<Take> {
        let changed = self.run(move |c| Ok(c.execute(MARK_USED, params![id.to_string(), now_ms()])?)).await?;
        if changed == 0 {
            return Err(Error::NotFound("take"));
        }
        self.take(id).await
    }

    /// Which take of a clip is in use. The timeline is the truth: the take whose file it shows (`shown`). When the
    /// clip shows none of them, or is gone, the one used last.
    ///
    /// # Errors
    /// [`Error::Db`].
    pub async fn take_in_use(&self, project: String, clip: String, shown: Option<String>) -> Result<Option<Uuid>> {
        self.run(move |c| {
            let id: Option<String> =
                c.prepare_cached(IN_USE)?.query_row(params![project, clip, shown], |r| r.get(0)).optional()?;
            Ok(id.map(|id| uuid_at(0, &id)).transpose()?)
        })
        .await
    }

    /// Takes of one clip (or, with `clip = None`, those made for no clip), newest first.
    ///
    /// # Errors
    /// [`Error::Invalid`] for an unknown cursor; [`Error::Db`].
    pub async fn list_takes(&self, project: String, clip: Option<String>, page: PageRequest) -> Result<Page<Take>> {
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
                Ok(c.prepare_cached(LIST)?
                    .query_map(params![project, clip, before, page.fetch()], take_from_row)?
                    .collect::<rusqlite::Result<Vec<_>>>()?)
            })
            .await?;
        Ok(Page::from_rows(rows, &request, |t| t.id.to_string()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::{query_plan, test_support};

    #[test]
    fn take_queries_use_their_index() {
        let conn = test_support::connection();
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

    /// Takes `a`, `b`, `c` of clip `c1`, and one of another clip that was used last of all.
    async fn three_takes() -> (Store, tempfile::TempDir, [Uuid; 3]) {
        let (store, dir) = test_support::store().await;
        let add = |clip: &str, media: &str| {
            store.insert_take(NewTake {
                project: "p".into(),
                clip: Some(clip.into()),
                media_id: media.into(),
                job: None,
                provider: "hearth".into(),
                model: None,
                prompt: String::new(),
            })
        };
        let ids =
            [add("c1", "a").await.unwrap().id, add("c1", "b").await.unwrap().id, add("c1", "c").await.unwrap().id];
        let other = add("c2", "z").await.unwrap().id;
        for (id, at) in [(ids[0], 8), (ids[1], 3), (other, 9)] {
            store.run(move |c| Ok(c.execute(MARK_USED, params![id.to_string(), at])?)).await.unwrap();
        }
        (store, dir, ids)
    }

    #[tokio::test]
    async fn the_file_on_the_timeline_is_the_chosen_take() {
        let (store, _dir, [_, b, c]) = three_takes().await;
        for (shown, take) in [("b", b), ("c", c)] {
            assert_eq!(store.take_in_use("p".into(), "c1".into(), Some(shown.into())).await.unwrap(), Some(take));
        }
    }

    #[tokio::test]
    async fn without_a_match_the_take_used_last_is_chosen() {
        let (store, _dir, [a, ..]) = three_takes().await;
        for shown in [Some("z".to_owned()), None] {
            assert_eq!(store.take_in_use("p".into(), "c1".into(), shown).await.unwrap(), Some(a));
        }
        assert_eq!(store.take_in_use("p".into(), "gone".into(), None).await.unwrap(), None);
    }

    #[tokio::test]
    async fn takes_list_per_clip_and_record_use() {
        let (store, _dir) = test_support::store().await;
        let (_, job) = store.insert_job("gen_video".into(), Some("p".into()), serde_json::Value::Null).await.unwrap();
        let new = |clip: Option<&str>, media: &str| NewTake {
            project: "p".into(),
            clip: clip.map(str::to_owned),
            media_id: media.into(),
            job: Some(job.id),
            provider: "hearth".into(),
            model: None,
            prompt: "a boat".into(),
        };
        store.insert_take(new(Some("c1"), "m1")).await.unwrap();
        let second = store.insert_take(new(Some("c1"), "m2")).await.unwrap();
        store.insert_take(new(None, "m3")).await.unwrap();
        let page = store.list_takes("p".into(), Some("c1".into()), PageRequest::first()).await.unwrap();
        assert_eq!(page.items.iter().map(|t| t.media_id.as_str()).collect::<Vec<_>>(), ["m2", "m1"]);
        assert_eq!(page.items[0].job, Some(job.id));
        let loose = store.list_takes("p".into(), None, PageRequest::first()).await.unwrap();
        assert_eq!(loose.items.len(), 1);
        assert!(store.mark_take_used(second.id).await.unwrap().used_at.is_some());
        assert!(matches!(store.mark_take_used(Uuid::new_v4()).await, Err(Error::NotFound(_))));
    }
}
