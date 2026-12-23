//! The `transcribe_links` table: which `OpenTranscribe` file holds an engine media item's voice context, the source
//! of the editing cues. One link per media item in a project; the cues themselves are never stored here.

use rusqlite::{OptionalExtension, params};

use super::Store;
use crate::{Result, now_ms};

pub(crate) const UPSERT: &str = "INSERT INTO transcribe_links (project, media_id, file_uuid, created_at) \
     VALUES (?1, ?2, ?3, ?4) ON CONFLICT (project, media_id) \
     DO UPDATE SET file_uuid = excluded.file_uuid, created_at = excluded.created_at";
pub(crate) const FIND: &str = "SELECT file_uuid FROM transcribe_links WHERE project = ?1 AND media_id = ?2";
pub(crate) const DELETE: &str = "DELETE FROM transcribe_links WHERE project = ?1 AND media_id = ?2";

impl Store {
    /// Records (or re-points) the `OpenTranscribe` file of one media item.
    ///
    /// # Errors
    /// [`crate::Error::Db`].
    pub async fn link_transcribe_file(&self, project: String, media_id: String, file_uuid: String) -> Result<()> {
        self.run(move |c| {
            c.prepare_cached(UPSERT)?.execute(params![project, media_id, file_uuid, now_ms()])?;
            Ok(())
        })
        .await
    }

    /// The `OpenTranscribe` file of one media item, if it was linked.
    ///
    /// # Errors
    /// [`crate::Error::Db`].
    pub async fn transcribe_file(&self, project: String, media_id: String) -> Result<Option<String>> {
        self.run(move |c| Ok(c.prepare_cached(FIND)?.query_row(params![project, media_id], |r| r.get(0)).optional()?))
            .await
    }

    /// Forgets the link of one media item; true when there was one.
    ///
    /// # Errors
    /// [`crate::Error::Db`].
    pub async fn unlink_transcribe_file(&self, project: String, media_id: String) -> Result<bool> {
        self.run(move |c| Ok(c.prepare_cached(DELETE)?.execute(params![project, media_id])? > 0)).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::{query_plan, test_support};

    #[test]
    fn link_queries_use_the_unique_index() {
        let conn = test_support::connection();
        // Preparing an upsert fails unless a unique index backs its conflict target.
        assert!(!query_plan(&conn, UPSERT).iter().any(|l| l.starts_with("SCAN")));
        for sql in [FIND, DELETE] {
            let plan = query_plan(&conn, sql);
            assert!(plan.iter().any(|l| l.contains("sqlite_autoindex_transcribe_links_1")), "{plan:?}");
        }
    }

    #[tokio::test]
    async fn one_file_per_media_item() {
        let (store, _dir) = test_support::store().await;
        let p = || "p".to_owned();
        let m = || "m1".to_owned();
        assert_eq!(store.transcribe_file(p(), m()).await.unwrap(), None);
        store.link_transcribe_file(p(), m(), "f1".into()).await.unwrap();
        store.link_transcribe_file(p(), m(), "f2".into()).await.unwrap();
        assert_eq!(store.transcribe_file(p(), m()).await.unwrap().as_deref(), Some("f2"));
        assert_eq!(store.transcribe_file("q".into(), m()).await.unwrap(), None);
        assert!(store.unlink_transcribe_file(p(), m()).await.unwrap());
        assert!(!store.unlink_transcribe_file(p(), m()).await.unwrap());
        assert_eq!(store.transcribe_file(p(), m()).await.unwrap(), None);
    }
}
