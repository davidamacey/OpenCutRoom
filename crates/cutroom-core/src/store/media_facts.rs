//! The `media_facts` table: the editor's rating and keywords of a media item, and what was measured in a file the photo
//! library does not have. One row per media item of a project, made when there is something to keep.

use serde_json::Value;

use super::Store;
use super::text::check_ids;
use crate::Result;

/// The highest rating. 0 is "not rated".
pub const RATING_MAX: u8 = 5;

/// What is kept about one media item.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MediaFacts {
    /// The engine media id.
    pub media_id: String,
    /// 1 to [`RATING_MAX`]; 0 when not rated.
    pub rating: u8,
    /// The editor's keywords.
    pub keywords: Vec<String>,
    /// What was measured in the file.
    pub measured: Option<Value>,
}

/// A row whose JSON columns are still text.
pub(super) struct StoredFacts {
    pub media_id: String,
    pub rating: u8,
    pub keywords: String,
    pub measured: Option<String>,
}

impl Store {
    /// Keeps the editor's rating (0 to [`RATING_MAX`]) and keywords of one media item, in place of the ones before.
    ///
    /// # Errors
    /// [`crate::Error::Db`], also for a rating out of range.
    pub async fn set_media_marks(
        &self,
        project: String,
        media_id: String,
        rating: u8,
        keywords: &[String],
    ) -> Result<()> {
        check_ids([&project, &media_id])?;
        let keywords = serde_json::to_string(keywords)?;
        on_backend!(self, db => db.set_media_marks(project, media_id, rating, keywords))
    }

    /// Keeps what was measured in one media item.
    ///
    /// # Errors
    /// [`crate::Error::Db`].
    pub async fn set_media_measured(&self, project: String, media_id: String, measured: &Value) -> Result<()> {
        check_ids([&project, &media_id])?;
        let measured = serde_json::to_string(measured)?;
        on_backend!(self, db => db.set_media_measured(project, media_id, measured))
    }

    /// What is kept about these media items of a project; items with nothing kept are left out.
    ///
    /// # Errors
    /// [`crate::Error::Db`], [`crate::Error::Json`].
    pub async fn media_facts(&self, project: String, media_ids: &[String]) -> Result<Vec<MediaFacts>> {
        check_ids(media_ids.iter().chain([&project]))?;
        let rows = on_backend!(self, db => db.media_facts(project, media_ids))?;
        let parsed = rows.into_iter().map(|StoredFacts { media_id, rating, keywords, measured }| {
            let keywords = serde_json::from_str(&keywords)?;
            let measured = measured.as_deref().map(serde_json::from_str).transpose()?;
            Ok(MediaFacts { media_id, rating, keywords, measured })
        });
        parsed.collect()
    }
}
