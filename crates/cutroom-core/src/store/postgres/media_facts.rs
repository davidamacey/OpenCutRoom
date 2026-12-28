//! `media_facts` in `PostgreSQL`.

use super::Db;
use crate::Result;
use crate::postgres::Row;
use crate::store::media_facts::{RATING_MAX, StoredFacts};

const SET_MARKS: &str = "INSERT INTO media_facts (project, media_id, rating, keywords) \
     VALUES ($1, $2, $3, $4) ON CONFLICT (project, media_id) \
     DO UPDATE SET rating = excluded.rating, keywords = excluded.keywords";
const SET_MEASURED: &str = "INSERT INTO media_facts (project, media_id, measured) \
     VALUES ($1, $2, $3) ON CONFLICT (project, media_id) DO UPDATE SET measured = excluded.measured";
const OF_MEDIA: &str = "SELECT media_id, rating, keywords, measured FROM media_facts \
     WHERE project = $1 AND media_id = ANY($2)";

fn facts_from_row(row: &Row) -> Result<StoredFacts> {
    // The column's check keeps it between 0 and the highest rating.
    let rating = u8::try_from(row.try_get::<_, i16>(1)?).unwrap_or(RATING_MAX);
    Ok(StoredFacts { media_id: row.try_get(0)?, rating, keywords: row.try_get(2)?, measured: row.try_get(3)? })
}

impl Db {
    pub(in crate::store) async fn set_media_marks(
        &self,
        project: String,
        media_id: String,
        rating: u8,
        keywords: String,
    ) -> Result<()> {
        self.execute(SET_MARKS, &[&project, &media_id, &i16::from(rating), &keywords]).await?;
        Ok(())
    }

    pub(in crate::store) async fn set_media_measured(
        &self,
        project: String,
        media_id: String,
        measured: String,
    ) -> Result<()> {
        self.execute(SET_MEASURED, &[&project, &media_id, &measured]).await?;
        Ok(())
    }

    pub(in crate::store) async fn media_facts(&self, project: String, ids: &[String]) -> Result<Vec<StoredFacts>> {
        self.rows(OF_MEDIA, &[&project, &ids]).await?.iter().map(facts_from_row).collect()
    }
}

#[cfg(all(test, feature = "postgres-tests"))]
mod tests {
    use super::*;
    use crate::store::postgres::tests::plan;

    #[tokio::test]
    async fn media_queries_use_the_unique_index() {
        for sql in [SET_MARKS, SET_MEASURED] {
            plan(sql).await.conflicts_on("media_facts_project_media_id_key");
        }
        plan(OF_MEDIA).await.uses(&["media_facts_project_media_id_key"]);
    }
}
