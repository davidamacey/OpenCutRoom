//! `suite_links` in `PostgreSQL`.

use super::Db;
use crate::Result;
use crate::postgres::Row;
use crate::store::suite_links::{LibraryFacts, LinkedFacts, StoredLink, SuiteLink};

/// One statement takes a link once, so of a repeated one the last stands. Links are written in the order of their key.
const UPSERT: &str = "INSERT INTO suite_links (project, media_id, service, remote_id, op_project, created_at) \
     SELECT DISTINCT ON (project, service, remote_id) \
         project, media_id, service, remote_id, op_project, $6::bigint \
     FROM unnest($1::text[], $2::text[], $3::text[], $4::text[], $5::text[]) \
         WITH ORDINALITY AS given (project, media_id, service, remote_id, op_project, n) \
     ORDER BY project, service, remote_id, n DESC \
     ON CONFLICT (project, service, remote_id) \
     DO UPDATE SET media_id = excluded.media_id, op_project = excluded.op_project";
const BY_REMOTE: &str = "SELECT project, media_id, service, remote_id, op_project, created_at \
     FROM suite_links WHERE service = $1 AND remote_id = $2 ORDER BY id DESC LIMIT $3";
const SET_FACTS: &str = "UPDATE suite_links SET file_name = $4, caption = $5, people = $6, place = $7, \
     taken_local = $8, favourite = $9, stack_id = $10, analysis = $11, read_at = $12 \
     WHERE project = $1 AND service = $2 AND remote_id = $3";
const FACTS_OF_MEDIA: &str = "SELECT media_id, op_project, remote_id, file_name, caption, people, place, \
     taken_local, favourite, stack_id, analysis, read_at FROM suite_links \
     WHERE project = $1 AND service = $2 AND media_id = ANY($3)";

fn facts_from_row(row: &Row) -> Result<StoredLink> {
    let facts = LibraryFacts {
        file_name: row.try_get(3)?,
        caption: row.try_get(4)?,
        people: Vec::new(),
        place: row.try_get(6)?,
        taken_local: row.try_get(7)?,
        favourite: row.try_get(8)?,
        stack_id: row.try_get(9)?,
        analysis: None,
        read_at: row.try_get(11)?,
    };
    let linked =
        LinkedFacts { media_id: row.try_get(0)?, op_project: row.try_get(1)?, remote_id: row.try_get(2)?, facts };
    Ok(StoredLink { linked, people: row.try_get(5)?, analysis: row.try_get(10)? })
}

fn link_from_row(row: &Row) -> Result<SuiteLink> {
    Ok(SuiteLink {
        project: row.try_get(0)?,
        media_id: row.try_get(1)?,
        service: row.try_get(2)?,
        remote_id: row.try_get(3)?,
        op_project: row.try_get(4)?,
        created_at: row.try_get(5)?,
    })
}

impl Db {
    /// Records each link, all or none.
    pub(in crate::store) async fn upsert_suite_links(&self, links: Vec<SuiteLink>, now: i64) -> Result<()> {
        let column = |of: fn(&SuiteLink) -> &str| links.iter().map(of).collect::<Vec<_>>();
        let (projects, media) = (column(|l| &l.project), column(|l| &l.media_id));
        let (services, remotes) = (column(|l| &l.service), column(|l| &l.remote_id));
        let libraries: Vec<_> = links.iter().map(|l| l.op_project.as_deref()).collect();
        self.execute(UPSERT, &[&projects, &media, &services, &remotes, &libraries, &now]).await?;
        Ok(())
    }

    pub(in crate::store) async fn suite_links_of(
        &self,
        service: String,
        remote_id: String,
        limit: u32,
    ) -> Result<Vec<SuiteLink>> {
        self.rows(BY_REMOTE, &[&service, &remote_id, &i64::from(limit)]).await?.iter().map(link_from_row).collect()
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
        let LibraryFacts { file_name, caption, place, taken_local, favourite, stack_id, read_at, .. } = facts;
        self.execute(
            SET_FACTS,
            &[
                &project,
                &service,
                &remote_id,
                &file_name,
                &caption,
                &people,
                &place,
                &taken_local,
                &favourite,
                &stack_id,
                &analysis,
                &read_at,
            ],
        )
        .await?;
        Ok(())
    }

    pub(in crate::store) async fn library_facts(
        &self,
        project: String,
        service: String,
        ids: &[String],
    ) -> Result<Vec<StoredLink>> {
        self.rows(FACTS_OF_MEDIA, &[&project, &service, &ids]).await?.iter().map(facts_from_row).collect()
    }
}

#[cfg(all(test, feature = "postgres-tests"))]
mod tests {
    use super::*;
    use crate::store::postgres::tests::plan;

    #[tokio::test]
    async fn link_queries_use_their_index() {
        plan(UPSERT).await.conflicts_on("suite_links_project_service_remote_id_key");
        plan(BY_REMOTE).await.uses_unsorted(&["suite_links_remote_id"]);
        plan(SET_FACTS).await.uses(&["suite_links_project_service_remote_id_key"]);
        plan(FACTS_OF_MEDIA).await.uses(&["suite_links_project_media"]);
    }
}
