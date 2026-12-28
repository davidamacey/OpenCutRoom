//! `media_facts` in `SQLite`.

use rusqlite::params;

use super::{Db, id_list};
use crate::Result;
use crate::store::media_facts::StoredFacts;

const SET_MARKS: &str = "INSERT INTO media_facts (project, media_id, rating, keywords) \
     VALUES (?1, ?2, ?3, ?4) ON CONFLICT (project, media_id) \
     DO UPDATE SET rating = excluded.rating, keywords = excluded.keywords";
const SET_MEASURED: &str = "INSERT INTO media_facts (project, media_id, measured) \
     VALUES (?1, ?2, ?3) ON CONFLICT (project, media_id) DO UPDATE SET measured = excluded.measured";
const OF_MEDIA: &str = "SELECT media_id, rating, keywords, measured FROM media_facts \
     WHERE project = ?1 AND media_id IN (SELECT value FROM json_each(?2))";

impl Db {
    pub(in crate::store) async fn set_media_marks(
        &self,
        project: String,
        media_id: String,
        rating: u8,
        keywords: String,
    ) -> Result<()> {
        self.run(move |c| {
            c.prepare_cached(SET_MARKS)?.execute(params![project, media_id, rating, keywords])?;
            Ok(())
        })
        .await
    }

    pub(in crate::store) async fn set_media_measured(
        &self,
        project: String,
        media_id: String,
        measured: String,
    ) -> Result<()> {
        self.run(move |c| {
            c.prepare_cached(SET_MEASURED)?.execute(params![project, media_id, measured])?;
            Ok(())
        })
        .await
    }

    pub(in crate::store) async fn media_facts(&self, project: String, ids: &[String]) -> Result<Vec<StoredFacts>> {
        let ids = id_list(ids)?;
        self.run(move |c| {
            let rows = c
                .prepare_cached(OF_MEDIA)?
                .query_map(params![project, ids], |row| {
                    Ok(StoredFacts {
                        media_id: row.get(0)?,
                        rating: row.get(1)?,
                        keywords: row.get(2)?,
                        measured: row.get(3)?,
                    })
                })?
                .collect::<rusqlite::Result<Vec<_>>>()?;
            Ok(rows)
        })
        .await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::sqlite::{connection, query_plan};

    #[test]
    fn media_queries_use_the_unique_index() {
        let conn = connection();
        for sql in [SET_MARKS, SET_MEASURED] {
            // Preparing an upsert fails unless a unique index backs its conflict target.
            assert!(!query_plan(&conn, sql).iter().any(|l| l.starts_with("SCAN")));
        }
        let plan = query_plan(&conn, OF_MEDIA);
        assert!(plan.iter().any(|l| l.contains("sqlite_autoindex_media_facts_1")), "{plan:?}");
        assert!(!plan.iter().any(|l| l.starts_with("SCAN media_facts")), "{plan:?}");
    }
}
