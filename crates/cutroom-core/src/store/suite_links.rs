//! The `suite_links` table: which engine media came from which suite item (for example an `OpenProcessor` asset), so
//! the library view can say which projects already have it.

use rusqlite::{Row, params};
use serde::Serialize;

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

pub(crate) const UPSERT: &str = "INSERT INTO suite_links (project, media_id, service, remote_id, op_project, \
     created_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6) ON CONFLICT (project, service, remote_id) \
     DO UPDATE SET media_id = excluded.media_id, op_project = excluded.op_project";
pub(crate) const BY_REMOTE: &str = "SELECT project, media_id, service, remote_id, op_project, created_at \
     FROM suite_links WHERE service = ?1 AND remote_id = ?2 ORDER BY id DESC LIMIT ?3";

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
    /// Records (or re-points) the link for `remote_id` in `project`.
    ///
    /// # Errors
    /// [`crate::Error::Db`].
    pub async fn upsert_suite_link(&self, link: SuiteLink) -> Result<()> {
        self.run(move |c| {
            let values = params![link.project, link.media_id, link.service, link.remote_id, link.op_project, now_ms()];
            c.execute(UPSERT, values)?;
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
    }

    #[tokio::test]
    async fn one_link_per_item() {
        let (store, _dir) = test_support::store().await;
        let link = |media: &str| SuiteLink {
            project: "p".into(),
            media_id: media.into(),
            service: "openprocessor".into(),
            remote_id: "a1".into(),
            op_project: Some("family".into()),
            created_at: 0,
        };
        store.upsert_suite_link(link("m1")).await.unwrap();
        store.upsert_suite_link(link("m2")).await.unwrap();
        let all = store.suite_links_of("openprocessor".into(), "a1".into(), 10).await.unwrap();
        assert_eq!(all.iter().map(|l| l.media_id.as_str()).collect::<Vec<_>>(), ["m2"]);
        let mut other = link("m9");
        other.project = "q".into();
        store.upsert_suite_link(other).await.unwrap();
        let used = store.suite_links_of("openprocessor".into(), "a1".into(), 10).await.unwrap();
        assert_eq!(used.iter().map(|l| l.project.as_str()).collect::<Vec<_>>(), ["q", "p"]);
        assert_eq!(used[0].op_project.as_deref(), Some("family"));
        assert_eq!(store.suite_links_of("openprocessor".into(), "a1".into(), 1).await.unwrap().len(), 1);
    }
}
