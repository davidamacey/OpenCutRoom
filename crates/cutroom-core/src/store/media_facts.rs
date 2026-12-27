//! The `media_facts` table: the editor's rating and keywords of a media item, and what was measured in a file the photo
//! library does not have. One row per media item of a project, made when there is something to keep.

use rusqlite::{Row, params};
use serde_json::Value;

use super::Store;
use crate::Result;

/// The highest rating. 0 is "not rated".
pub const RATING_MAX: u8 = 5;

/// What is kept about one media item.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MediaFacts {
    /// The engine media id.
    pub media_id: String,
    /// 1 to [`RATING_MAX`]; 0 when not rated.
    pub rating: u8,
    /// The editor's keywords.
    pub keywords: Vec<String>,
    /// What was measured in the file.
    pub measured: Option<Value>,
}

pub(crate) const SET_MARKS: &str = "INSERT INTO media_facts (project, media_id, rating, keywords) \
     VALUES (?1, ?2, ?3, ?4) ON CONFLICT (project, media_id) \
     DO UPDATE SET rating = excluded.rating, keywords = excluded.keywords";
pub(crate) const SET_MEASURED: &str = "INSERT INTO media_facts (project, media_id, measured) \
     VALUES (?1, ?2, ?3) ON CONFLICT (project, media_id) DO UPDATE SET measured = excluded.measured";
/// The media ids come as one JSON list, so a page is one statement however long it is.
pub(crate) const OF_MEDIA: &str = "SELECT media_id, rating, keywords, measured FROM media_facts \
     WHERE project = ?1 AND media_id IN (SELECT value FROM json_each(?2))";

fn raw_from_row(row: &Row<'_>) -> rusqlite::Result<(String, u8, String, Option<String>)> {
    Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?))
}

impl Store {
    /// Keeps the editor's rating (0 to [`RATING_MAX`]) and keywords of one media item, in place of the ones before.
    ///
    /// # Errors
    /// [`crate::Error::Db`], also for a rating out of range.
    pub async fn set_media_marks(
        &self,
        project: String,
        media_id: String,
        rating: u8,
        keywords: &[String],
    ) -> Result<()> {
        let keywords = serde_json::to_string(keywords)?;
        self.run(move |c| {
            c.prepare_cached(SET_MARKS)?.execute(params![project, media_id, rating, keywords])?;
            Ok(())
        })
        .await
    }

    /// Keeps what was measured in one media item.
    ///
    /// # Errors
    /// [`crate::Error::Db`].
    pub async fn set_media_measured(&self, project: String, media_id: String, measured: &Value) -> Result<()> {
        let measured = serde_json::to_string(measured)?;
        self.run(move |c| {
            c.prepare_cached(SET_MEASURED)?.execute(params![project, media_id, measured])?;
            Ok(())
        })
        .await
    }

    /// What is kept about these media items of a project; items with nothing kept are left out.
    ///
    /// # Errors
    /// [`crate::Error::Db`], [`crate::Error::Json`].
    pub async fn media_facts(&self, project: String, media_ids: &[String]) -> Result<Vec<MediaFacts>> {
        let ids = serde_json::to_string(media_ids)?;
        self.run(move |c| {
            let rows = c
                .prepare_cached(OF_MEDIA)?
                .query_map(params![project, ids], raw_from_row)?
                .collect::<rusqlite::Result<Vec<_>>>()?;
            rows.into_iter()
                .map(|(media_id, rating, keywords, measured)| {
                    let keywords = serde_json::from_str(&keywords)?;
                    let measured = measured.as_deref().map(serde_json::from_str).transpose()?;
                    Ok(MediaFacts { media_id, rating, keywords, measured })
                })
                .collect()
        })
        .await
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::store::{query_plan, test_support};

    #[test]
    fn media_queries_use_the_unique_index() {
        let conn = test_support::connection();
        for sql in [SET_MARKS, SET_MEASURED] {
            // Preparing an upsert fails unless a unique index backs its conflict target.
            assert!(!query_plan(&conn, sql).iter().any(|l| l.starts_with("SCAN")));
        }
        let plan = query_plan(&conn, OF_MEDIA);
        assert!(plan.iter().any(|l| l.contains("sqlite_autoindex_media_facts_1")), "{plan:?}");
        assert!(!plan.iter().any(|l| l.starts_with("SCAN media_facts")), "{plan:?}");
    }

    #[tokio::test]
    async fn marks_and_measurements_do_not_overwrite_each_other() {
        let (store, _dir) = test_support::store().await;
        let (p, m) = (|| "p".to_owned(), || "m1".to_owned());
        store.set_media_marks(p(), m(), 4, &["beach".into()]).await.unwrap();
        store.set_media_measured(p(), m(), &json!({"cuts": [2.0]})).await.unwrap();
        store.set_media_marks(p(), m(), 5, &[]).await.unwrap();
        let ids = [m(), "m2".to_owned()];
        let kept = MediaFacts { media_id: m(), rating: 5, keywords: vec![], measured: Some(json!({"cuts": [2.0]})) };
        assert_eq!(store.media_facts(p(), &ids).await.unwrap(), [kept]);
        assert_eq!(store.media_facts("q".into(), &ids).await.unwrap(), []);
        assert!(store.set_media_marks(p(), m(), RATING_MAX + 1, &[]).await.is_err());
    }
}
