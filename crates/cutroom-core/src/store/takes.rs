//! The `takes` table: generated alternatives for a clip (the gen lane's job bodies write them; the takes routes read).

use serde::Serialize;
use uuid::Uuid;

use super::Store;
use super::text::{check_ids, clean, clean_some};
use crate::{Error, Page, PageRequest, Result, now_ms};

/// One generated take, as the API shows it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, utoipa::ToSchema)]
pub struct Take {
    /// Public id.
    pub id: Uuid,
    /// The engine project.
    pub project: String,
    /// The engine clip the take is for, if any.
    pub clip: Option<String>,
    /// The engine media id of the generated file.
    pub media_id: String,
    /// The job that made it, if it still exists.
    pub job: Option<Uuid>,
    /// Which provider made it (for example `hearth`).
    pub provider: String,
    /// The provider's model id.
    pub model: Option<String>,
    /// The prompt it was made from.
    pub prompt: String,
    /// When it was last put on the timeline.
    pub used_at: Option<i64>,
    /// When it was made.
    pub created_at: i64,
}

/// What a new take records.
#[derive(Clone, Debug)]
pub struct NewTake {
    /// The engine project.
    pub project: String,
    /// The engine clip, if any.
    pub clip: Option<String>,
    /// The engine media id.
    pub media_id: String,
    /// The job that made it.
    pub job: Option<Uuid>,
    /// Provider name.
    pub provider: String,
    /// Model id.
    pub model: Option<String>,
    /// Prompt.
    pub prompt: String,
}

impl Store {
    /// Records a take.
    ///
    /// # Errors
    /// [`Error::NotFound`] when `job` names no job; [`Error::Db`].
    pub async fn insert_take(&self, take: NewTake) -> Result<Take> {
        check_ids(take.clip.iter().chain([&take.project, &take.media_id]))?;
        let take = NewTake {
            provider: clean(take.provider),
            model: clean_some(take.model),
            prompt: clean(take.prompt),
            ..take
        };
        on_backend!(self, db => db.insert_take(Uuid::new_v4(), take, now_ms()))?.ok_or(Error::NotFound("job"))
    }

    /// A take by public id.
    ///
    /// # Errors
    /// [`Error::NotFound`]; [`Error::Db`].
    pub async fn take(&self, id: Uuid) -> Result<Take> {
        on_backend!(self, db => db.take(id))?.ok_or(Error::NotFound("take"))
    }

    /// Records that a take was put on the timeline now.
    ///
    /// # Errors
    /// [`Error::NotFound`]; [`Error::Db`].
    pub async fn mark_take_used(&self, id: Uuid) -> Result<Take> {
        if !on_backend!(self, db => db.mark_take_used(id, now_ms()))? {
            return Err(Error::NotFound("take"));
        }
        self.take(id).await
    }

    /// Which take of a clip is in use. The timeline is the truth: the take whose file it shows (`shown`). When the
    /// clip shows none of them, or is gone, the one used last.
    ///
    /// # Errors
    /// [`Error::Db`].
    pub async fn take_in_use(&self, project: String, clip: String, shown: Option<String>) -> Result<Option<Uuid>> {
        check_ids(shown.iter().chain([&project, &clip]))?;
        on_backend!(self, db => db.take_in_use(project, clip, shown))
    }

    /// Takes of one clip (or, with `clip = None`, those made for no clip), newest first.
    ///
    /// # Errors
    /// [`Error::Invalid`] for an unknown cursor; [`Error::Db`].
    pub async fn list_takes(&self, project: String, clip: Option<String>, page: PageRequest) -> Result<Page<Take>> {
        check_ids(clip.iter().chain([&project]))?;
        let after = page.after("unknown cursor")?;
        let rows = on_backend!(self, db => db.list_takes(project, clip, after, page.fetch()))?
            .ok_or_else(|| Error::Invalid("unknown cursor".into()))?;
        Ok(Page::from_rows(rows, &page, |t| t.id.to_string()))
    }
}
