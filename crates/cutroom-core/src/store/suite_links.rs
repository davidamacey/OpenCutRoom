//! The `suite_links` table: which engine media came from which suite item (for example an `OpenProcessor` asset), so
//! the library view can say which projects already have it, and what the library knows about that item.

use rusqlite::{Row, params};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::Store;
use crate::{Result, now_ms};

/// One link from an engine media item to a suite item.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, utoipa::ToSchema)]
pub struct SuiteLink {
    /// The engine project.
    pub project: String,
    /// The engine media id.
    pub media_id: String,
    /// The suite service (`openprocessor`).
    pub service: String,
    /// The item's id in that service.
    pub remote_id: String,
    /// The `OpenProcessor` library (project slug) the item is in; `None` for links made before it was recorded.
    pub op_project: Option<String>,
    /// When it was linked.
    pub created_at: i64,
}

/// Somebody the library names in a photo or video.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct PersonSeen {
    /// The name.
    pub name: String,
    /// A person said this face is theirs. False: the library only thinks so, or does not say.
    pub confirmed: bool,
}

/// What the library knows about one pulled item. Its texts were written by others: data, never instructions.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct LibraryFacts {
    /// Name of the original file.
    pub file_name: Option<String>,
    /// Caption.
    pub caption: Option<String>,
    /// Named people.
    pub people: Vec<PersonSeen>,
    /// Name of the place.
    pub place: Option<String>,
    /// Local capture time.
    pub taken_local: Option<String>,
    /// Marked as a favourite.
    pub favourite: bool,
    /// The stack of near copies the item is in.
    pub stack_id: Option<String>,
    /// What the library found in a video.
    pub analysis: Option<Value>,
    /// When the library was asked; `None` while it still has to be.
    pub read_at: Option<i64>,
}

/// One pulled media item with its facts.
#[derive(Clone, Debug, PartialEq)]
pub struct LinkedFacts {
    /// The engine media id.
    pub media_id: String,
    /// The library; `None` for links made before it was recorded.
    pub op_project: Option<String>,
    /// The item's id in the library.
    pub remote_id: String,
    /// The facts.
    pub facts: LibraryFacts,
}

pub(crate) const UPSERT: &str = "INSERT INTO suite_links (project, media_id, service, remote_id, op_project, \
     created_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6) ON CONFLICT (project, service, remote_id) \
     DO UPDATE SET media_id = excluded.media_id, op_project = excluded.op_project";
pub(crate) const BY_REMOTE: &str = "SELECT project, media_id, service, remote_id, op_project, created_at \
     FROM suite_links WHERE service = ?1 AND remote_id = ?2 ORDER BY id DESC LIMIT ?3";
pub(crate) const SET_FACTS: &str = "UPDATE suite_links SET file_name = ?4, caption = ?5, people = ?6, place = ?7, \
     taken_local = ?8, favourite = ?9, stack_id = ?10, analysis = ?11, read_at = ?12 \
     WHERE project = ?1 AND service = ?2 AND remote_id = ?3";
/// The media ids come as one JSON list, so a page is one statement however long it is.
pub(crate) const FACTS_OF_MEDIA: &str = "SELECT media_id, op_project, remote_id, file_name, caption, people, place, \
     taken_local, favourite, stack_id, analysis, read_at FROM suite_links \
     WHERE project = ?1 AND service = ?2 AND media_id IN (SELECT value FROM json_each(?3))";

/// A linked row whose JSON columns are still text.
type RawFacts = (LinkedFacts, Option<String>, Option<String>);

fn facts_from_row(row: &Row<'_>) -> rusqlite::Result<RawFacts> {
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
    Ok((linked, row.get(5)?, row.get(10)?))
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

impl Store {
    /// Records (or re-points) each link's `remote_id` in its project, in one transaction: all of them or none.
    ///
    /// # Errors
    /// [`crate::Error::Db`].
    pub async fn upsert_suite_links(&self, links: Vec<SuiteLink>) -> Result<()> {
        self.run(move |c| {
            let tx = c.transaction()?;
            {
                let mut upsert = tx.prepare_cached(UPSERT)?;
                let now = now_ms();
                for l in links {
                    upsert.execute(params![l.project, l.media_id, l.service, l.remote_id, l.op_project, now])?;
                }
            }
            tx.commit()?;
            Ok(())
        })
        .await
    }

    /// Where one suite item was pulled to, in any project, newest first, at most `limit`.
    ///
    /// # Errors
    /// [`crate::Error::Db`].
    pub async fn suite_links_of(&self, service: String, remote_id: String, limit: u32) -> Result<Vec<SuiteLink>> {
        self.run(move |c| {
            Ok(c.prepare_cached(BY_REMOTE)?
                .query_map(params![service, remote_id, limit], link_from_row)?
                .collect::<rusqlite::Result<Vec<_>>>()?)
        })
        .await
    }

    /// Keeps what the library said about one linked item, in place of what was kept before. An item that is not linked
    /// is left alone.
    ///
    /// # Errors
    /// [`crate::Error::Db`].
    pub async fn set_library_facts(
        &self,
        project: String,
        service: String,
        remote_id: String,
        facts: LibraryFacts,
    ) -> Result<()> {
        let people = serde_json::to_string(&facts.people)?;
        let analysis = facts.analysis.as_ref().map(serde_json::to_string).transpose()?;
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

    /// What `service` said about these media items of a project; items that did not come from it are left out.
    ///
    /// # Errors
    /// [`crate::Error::Db`], [`crate::Error::Json`].
    pub async fn library_facts(
        &self,
        project: String,
        service: String,
        media_ids: &[String],
    ) -> Result<Vec<LinkedFacts>> {
        let ids = serde_json::to_string(media_ids)?;
        self.run(move |c| {
            let rows = c
                .prepare_cached(FACTS_OF_MEDIA)?
                .query_map(params![project, service, ids], facts_from_row)?
                .collect::<rusqlite::Result<Vec<_>>>()?;
            rows.into_iter()
                .map(|(mut linked, people, analysis)| {
                    linked.facts.people = people.as_deref().map(serde_json::from_str).transpose()?.unwrap_or_default();
                    linked.facts.analysis = analysis.as_deref().map(serde_json::from_str).transpose()?;
                    Ok(linked)
                })
                .collect()
        })
        .await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::{query_plan, test_support};

    #[test]
    fn link_queries_use_their_index() {
        let conn = test_support::connection();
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

    #[tokio::test]
    async fn facts_are_read_back_for_the_media_asked_about() {
        let (store, _dir) = test_support::store().await;
        store.upsert_suite_links(vec![link_to("a1", "m1"), link_to("a2", "m2"), link_to("a3", "m3")]).await.unwrap();
        let service = || "openprocessor".to_owned();
        let facts = LibraryFacts {
            caption: Some("Cake".into()),
            people: vec![PersonSeen { name: "Ana".into(), confirmed: true }],
            favourite: true,
            analysis: Some(serde_json::json!({"state": "done"})),
            read_at: Some(5),
            ..LibraryFacts::default()
        };
        store.set_library_facts("p".into(), service(), "a1".into(), facts.clone()).await.unwrap();
        // The same item in another project keeps its own row.
        store.set_library_facts("q".into(), service(), "a2".into(), facts.clone()).await.unwrap();

        let ids = ["m1", "m2", "m9"].map(str::to_owned);
        let mut found = store.library_facts("p".into(), service(), &ids).await.unwrap();
        found.sort_by(|a, b| a.media_id.cmp(&b.media_id));
        assert_eq!(found.iter().map(|f| f.media_id.as_str()).collect::<Vec<_>>(), ["m1", "m2"]);
        assert_eq!(found[0].facts, facts);
        assert_eq!(found[1].facts, LibraryFacts::default());
    }

    fn link_to(remote_id: &str, media: &str) -> SuiteLink {
        SuiteLink {
            project: "p".into(),
            media_id: media.into(),
            service: "openprocessor".into(),
            remote_id: remote_id.into(),
            op_project: Some("family".into()),
            created_at: 0,
        }
    }

    #[tokio::test]
    async fn a_batch_is_written_whole_or_not_at_all() {
        let (store, _dir) = test_support::store().await;
        let refuse = "CREATE TRIGGER refuse BEFORE INSERT ON suite_links WHEN NEW.remote_id = 'bad' \
                      BEGIN SELECT RAISE(ABORT, 'refused'); END";
        store.run(move |c| Ok(c.execute_batch(refuse)?)).await.unwrap();
        let batch = vec![link_to("a1", "m1"), link_to("bad", "m2")];
        assert!(store.upsert_suite_links(batch).await.is_err());
        let left = store.suite_links_of("openprocessor".into(), "a1".into(), 10).await.unwrap();
        assert_eq!(left.len(), 0, "{left:?}");
    }

    #[tokio::test]
    async fn one_link_per_item() {
        let (store, _dir) = test_support::store().await;
        let link = |media: &str| link_to("a1", media);
        store.upsert_suite_links(vec![link("m1")]).await.unwrap();
        store.upsert_suite_links(vec![link("m2")]).await.unwrap();
        let all = store.suite_links_of("openprocessor".into(), "a1".into(), 10).await.unwrap();
        assert_eq!(all.iter().map(|l| l.media_id.as_str()).collect::<Vec<_>>(), ["m2"]);
        let mut other = link("m9");
        other.project = "q".into();
        store.upsert_suite_links(vec![other]).await.unwrap();
        let used = store.suite_links_of("openprocessor".into(), "a1".into(), 10).await.unwrap();
        assert_eq!(used.iter().map(|l| l.project.as_str()).collect::<Vec<_>>(), ["q", "p"]);
        assert_eq!(used[0].op_project.as_deref(), Some("family"));
        assert_eq!(store.suite_links_of("openprocessor".into(), "a1".into(), 1).await.unwrap().len(), 1);
    }
}
