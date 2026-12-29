//! `transcribe_links` in `SQLite`.

use rusqlite::{OptionalExtension, params};

use super::Db;
use crate::Result;

const UPSERT: &str = "INSERT INTO transcribe_links (project, media_id, file_uuid, created_at) \
     VALUES (?1, ?2, ?3, ?4) ON CONFLICT (project, media_id) \
     DO UPDATE SET file_uuid = excluded.file_uuid, created_at = excluded.created_at";
const FIND: &str = "SELECT file_uuid FROM transcribe_links WHERE project = ?1 AND media_id = ?2";
const DELETE: &str = "DELETE FROM transcribe_links WHERE project = ?1 AND media_id = ?2";

impl Db {
    pub(in crate::store) async fn link_transcribe_file(
        &self,
        project: String,
        media_id: String,
        file_uuid: String,
        now: i64,
    ) -> Result<()> {
        self.run(move |c| {
            c.prepare_cached(UPSERT)?.execute(params![project, media_id, file_uuid, now])?;
            Ok(())
        })
        .await
    }

    pub(in crate::store) async fn transcribe_file(&self, project: String, media_id: String) -> Result<Option<String>> {
        self.run(move |c| Ok(c.prepare_cached(FIND)?.query_row(params![project, media_id], |r| r.get(0)).optional()?))
            .await
    }

    pub(in crate::store) async fn unlink_transcribe_file(&self, project: String, media_id: String) -> Result<bool> {
        self.run(move |c| Ok(c.prepare_cached(DELETE)?.execute(params![project, media_id])? > 0)).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::sqlite::{connection, query_plan};

    #[test]
    fn link_queries_use_the_unique_index() {
        let conn = connection();
        // Preparing an upsert fails unless a unique index backs its conflict target.
        assert!(!query_plan(&conn, UPSERT).iter().any(|l| l.starts_with("SCAN")));
        for sql in [FIND, DELETE] {
            let plan = query_plan(&conn, sql);
            assert!(plan.iter().any(|l| l.contains("sqlite_autoindex_transcribe_links_1")), "{plan:?}");
        }
    }
}
