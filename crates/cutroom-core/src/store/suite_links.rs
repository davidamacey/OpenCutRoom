//! The `suite_links` table: which engine media came from which suite item (for example an `OpenProcessor` asset), so
//! the library view can say which projects already have it, and what the library knows about that item.

use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::Store;
use super::text::{check_ids, clean_some};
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

/// A linked row whose JSON columns are still text.
pub(super) struct StoredLink {
    pub linked: LinkedFacts,
    pub people: Option<String>,
    pub analysis: Option<String>,
}

impl Store {
    /// Records (or re-points) each link's `remote_id` in its project, in one transaction: all of them or none.
    ///
    /// # Errors
    /// [`crate::Error::Db`].
    pub async fn upsert_suite_links(&self, links: Vec<SuiteLink>) -> Result<()> {
        for l in &links {
            check_ids(l.op_project.iter().chain([&l.project, &l.media_id, &l.service, &l.remote_id]))?;
        }
        on_backend!(self, db => db.upsert_suite_links(links, now_ms()))
    }

    /// Where one suite item was pulled to, in any project, newest first, at most `limit`.
    ///
    /// # Errors
    /// [`crate::Error::Db`].
    pub async fn suite_links_of(&self, service: String, remote_id: String, limit: u32) -> Result<Vec<SuiteLink>> {
        check_ids([&service, &remote_id])?;
        on_backend!(self, db => db.suite_links_of(service, remote_id, limit))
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
        check_ids([&project, &service, &remote_id])?;
        let people = serde_json::to_string(&facts.people)?;
        let analysis = facts.analysis.as_ref().map(serde_json::to_string).transpose()?;
        let facts = LibraryFacts {
            file_name: clean_some(facts.file_name),
            caption: clean_some(facts.caption),
            place: clean_some(facts.place),
            taken_local: clean_some(facts.taken_local),
            stack_id: clean_some(facts.stack_id),
            ..facts
        };
        on_backend!(self, db => db.set_library_facts(project, service, remote_id, facts, people, analysis))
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
        check_ids(media_ids.iter().chain([&project, &service]))?;
        let rows = on_backend!(self, db => db.library_facts(project, service, media_ids))?;
        let parsed = rows.into_iter().map(|StoredLink { mut linked, people, analysis }| {
            linked.facts.people = people.as_deref().map(serde_json::from_str).transpose()?.unwrap_or_default();
            linked.facts.analysis = analysis.as_deref().map(serde_json::from_str).transpose()?;
            Ok(linked)
        });
        parsed.collect()
    }
}
