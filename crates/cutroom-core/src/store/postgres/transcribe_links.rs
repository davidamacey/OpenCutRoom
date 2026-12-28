//! `transcribe_links` in `PostgreSQL`.

use super::Db;
use crate::Result;

const UPSERT: &str = "INSERT INTO transcribe_links (project, media_id, file_uuid, created_at) \
     VALUES ($1, $2, $3, $4) ON CONFLICT (project, media_id) \
     DO UPDATE SET file_uuid = excluded.file_uuid, created_at = excluded.created_at";
const FIND: &str = "SELECT file_uuid FROM transcribe_links WHERE project = $1 AND media_id = $2";
const DELETE: &str = "DELETE FROM transcribe_links WHERE project = $1 AND media_id = $2";

impl Db {
    pub(in crate::store) async fn link_transcribe_file(
        &self,
        project: String,
        media_id: String,
        file_uuid: String,
        now: i64,
    ) -> Result<()> {
        self.execute(UPSERT, &[&project, &media_id, &file_uuid, &now]).await?;
        Ok(())
    }

    pub(in crate::store) async fn transcribe_file(&self, project: String, media_id: String) -> Result<Option<String>> {
        let found = self.row(FIND, &[&project, &media_id]).await?;
        found.map(|row| Ok(row.try_get(0)?)).transpose()
    }

    pub(in crate::store) async fn unlink_transcribe_file(&self, project: String, media_id: String) -> Result<bool> {
        Ok(self.execute(DELETE, &[&project, &media_id]).await? > 0)
    }
}

#[cfg(all(test, feature = "postgres-tests"))]
mod tests {
    use super::*;
    use crate::store::postgres::tests::plan;

    #[tokio::test]
    async fn link_queries_use_the_unique_index() {
        plan(UPSERT).await.conflicts_on("transcribe_links_project_media_id_key");
        for sql in [FIND, DELETE] {
            plan(sql).await.uses(&["transcribe_links_project_media_id_key"]);
        }
    }
}
