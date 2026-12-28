//! The `transcribe_links` table: which `OpenTranscribe` file holds an engine media item's voice context, the source
//! of the editing cues. One link per media item in a project; the cues themselves are never stored here.

use super::Store;
use super::text::check_ids;
use crate::{Result, now_ms};

impl Store {
    /// Records (or re-points) the `OpenTranscribe` file of one media item.
    ///
    /// # Errors
    /// [`crate::Error::Db`].
    pub async fn link_transcribe_file(&self, project: String, media_id: String, file_uuid: String) -> Result<()> {
        check_ids([&project, &media_id, &file_uuid])?;
        on_backend!(self, db => db.link_transcribe_file(project, media_id, file_uuid, now_ms()))
    }

    /// The `OpenTranscribe` file of one media item, if it was linked.
    ///
    /// # Errors
    /// [`crate::Error::Db`].
    pub async fn transcribe_file(&self, project: String, media_id: String) -> Result<Option<String>> {
        check_ids([&project, &media_id])?;
        on_backend!(self, db => db.transcribe_file(project, media_id))
    }

    /// Forgets the link of one media item; true when there was one.
    ///
    /// # Errors
    /// [`crate::Error::Db`].
    pub async fn unlink_transcribe_file(&self, project: String, media_id: String) -> Result<bool> {
        check_ids([&project, &media_id])?;
        on_backend!(self, db => db.unlink_transcribe_file(project, media_id))
    }
}
