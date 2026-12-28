//! `suite_links` in `SQLite`.

use rusqlite::{Row, params};

use super::{Db, id_list};
use crate::Result;
use crate::store::suite_links::{LibraryFacts, LinkedFacts, StoredLink, SuiteLink};

const UPSERT: &str = "INSERT INTO suite_links (project, media_id, service, remote_id, op_project, \
     created_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6) ON CONFLICT (project, service, remote_id) \
     DO UPDATE SET media_id = excluded.media_id, op_project = excluded.op_project";
const BY_REMOTE: &str = "SELECT project, media_id, service, remote_id, op_project, created_at \
     FROM suite_links WHERE service = ?1 AND remote_id = ?2 ORDER BY id DESC LIMIT ?3";
const SET_FACTS: &str = "UPDATE suite_links SET file_name = ?4, caption = ?5, people = ?6, place = ?7, \
     taken_local = ?8, favourite = ?9, stack_id = ?10, analysis = ?11, read_at = ?12 \
     WHERE project = ?1 AND service = ?2 AND remote_id = ?3";
const FACTS_OF_MEDIA: &str = "SELECT media_id, op_project, remote_id, file_name, caption, people, place, \
     taken_local, favourite, stack_id, analysis, read_at FROM suite_links \
     WHERE project = ?1 AND service = ?2 AND media_id IN (SELECT value FROM json_each(?3))";

fn facts_from_row(row: &Row<'_>) -> rusqlite::Result<StoredLink> {
    let facts = LibraryFacts {
        file_name: row.get(3)?,
        caption: row.get(4)?,
        people: Vec::new(),
        place: row.get(6)?,
        taken_local: row.get(7)?,
        favourite: row.get(8)?,
        stack_id: row.get(9)?,
        analysis: None,
        read_at: row.get(11)?,
    };
    let linked = LinkedFacts { media_id: row.get(0)?, op_project: row.get(1)?, remote_id: row.get(2)?, facts };
    Ok(StoredLink { linked, people: row.get(5)?, analysis: row.get(10)? })
}

fn link_from_row(row: &Row<'_>) -> rusqlite::Result<SuiteLink> {
    Ok(SuiteLink {
        project: row.get(0)?,
        media_id: row.get(1)?,
        service: row.get(2)?,
        remote_id: row.get(3)?,
        op_project: row.get(4)?,
        created_at: row.get(5)?,
    })
}

impl Db {
    /// Records each link, in order, in one transaction.
    pub(in crate::store) async fn upsert_suite_links(&self, links: Vec<SuiteLink>, now: i64) -> Result<()> {
        self.run(move |c| {
            let tx = c.transaction()?;
            {
                let mut upsert = tx.prepare_cached(UPSERT)?;
                for l in links {
                    upsert.execute(params![l.project, l.media_id, l.service, l.remote_id, l.op_project, now])?;
                }
            }
            tx.commit()?;
            Ok(())
        })
        .await
    }

    pub(in crate::store) async fn suite_links_of(
        &self,
        service: String,
        remote_id: String,
        limit: u32,
    ) -> Result<Vec<SuiteLink>> {
        self.run(move |c| {
            Ok(c.prepare_cached(BY_REMOTE)?
                .query_map(params![service, remote_id, limit], link_from_row)?
                .collect::<rusqlite::Result<Vec<_>>>()?)
        })
        .await
    }

    /// Keeps `facts` of one linked item; `people` and `analysis` are its JSON columns.
    pub(in crate::store) async fn set_library_facts(
        &self,
        project: String,
        service: String,
        remote_id: String,
        facts: LibraryFacts,
        people: String,
        analysis: Option<String>,
    ) -> Result<()> {
        self.run(move |c| {
            c.prepare_cached(SET_FACTS)?.execute(params![
                project,
                service,
                remote_id,
                facts.file_name,
                facts.caption,
                people,
                facts.place,
                facts.taken_local,
                facts.favourite,
                facts.stack_id,
                analysis,
                facts.read_at,
            ])?;
            Ok(())
        })
        .await
    }

    pub(in crate::store) async fn library_facts(
        &self,
        project: String,
        service: String,
        ids: &[String],
    ) -> Result<Vec<StoredLink>> {
        let ids = id_list(ids)?;
        self.run(move |c| {
            Ok(c.prepare_cached(FACTS_OF_MEDIA)?
                .query_map(params![project, service, ids], facts_from_row)?
                .collect::<rusqlite::Result<Vec<_>>>()?)
        })
        .await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::sqlite::{connection, query_plan};

    #[test]
    fn link_queries_use_their_index() {
        let conn = connection();
        // Preparing an upsert fails unless a unique index backs its conflict target.
        assert!(!query_plan(&conn, UPSERT).iter().any(|l| l.starts_with("SCAN")));
        let plan = query_plan(&conn, BY_REMOTE);
        assert!(plan.iter().any(|l| l.contains("suite_links_remote_id")), "{plan:?}");
        assert!(!plan.iter().any(|l| l.starts_with("SCAN") || l.contains("TEMP B-TREE")), "{plan:?}");
        for (sql, index) in
            [(SET_FACTS, "sqlite_autoindex_suite_links_1"), (FACTS_OF_MEDIA, "suite_links_project_media")]
        {
            let plan = query_plan(&conn, sql);
            assert!(plan.iter().any(|l| l.contains(index)), "{plan:?}");
            assert!(!plan.iter().any(|l| l.starts_with("SCAN suite_links")), "{plan:?}");
        }
    }
}
