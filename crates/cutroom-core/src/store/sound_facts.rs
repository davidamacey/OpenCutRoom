//! What the audio engine found in the recordings of a project: one analysis per media item, with the file and engine
//! it was made from, and its moments (a laugh, a long pause). The same file in another project is analysed once: its
//! analysis is found by the file and copied.

use serde_json::Value;

use super::Store;
use super::text::{check_ids, clean};
use crate::{Error, Page, PageRequest, Result, now_ms};

/// One media item's analysis.
#[derive(Clone, Debug, PartialEq)]
pub struct SoundAnalysis {
    /// The engine project.
    pub project: String,
    /// The engine media id.
    pub media_id: String,
    /// The recording: its file, size, time and track.
    pub file_key: String,
    /// The engine version and models that answered.
    pub engine_key: String,
    /// What was found about the file as a whole.
    pub facts: Value,
}

/// A stretch of a recording worth knowing about.
#[derive(Clone, Debug, PartialEq)]
pub struct SoundMoment {
    /// What kind, such as `laughter`.
    pub kind: String,
    /// The sound, phrase or emotion it names.
    pub label: String,
    /// Seconds of the media.
    pub start_s: f64,
    /// Seconds of the media.
    pub end_s: f64,
    /// 0 to 1, within its kind.
    pub score: f64,
}

/// A moment as a page lists it.
#[derive(Clone, Debug, PartialEq)]
pub struct ListedMoment {
    /// The cursor of the page after it.
    pub id: String,
    /// The media item.
    pub media_id: String,
    /// The moment.
    pub moment: SoundMoment,
}

/// Which moments a page holds.
#[derive(Clone, Debug, Default)]
pub struct MomentFilter {
    /// Only these media items; all when empty.
    pub media_ids: Vec<String>,
    /// Only this kind.
    pub kind: Option<String>,
    /// Emotion moments too.
    pub emotion: bool,
}

const LIST_CHANGED: &str = "The list changed since that page. Start again.";

/// An analysis whose facts are still text.
pub(super) struct StoredAnalysis {
    pub project: String,
    pub media_id: String,
    pub file_key: String,
    pub engine_key: String,
    pub facts: String,
}

impl StoredAnalysis {
    fn parsed(self) -> Result<SoundAnalysis> {
        let Self { project, media_id, file_key, engine_key, facts } = self;
        Ok(SoundAnalysis { project, media_id, file_key, engine_key, facts: serde_json::from_str(&facts)? })
    }
}

fn parsed(found: Option<(StoredAnalysis, Vec<SoundMoment>)>) -> Result<Option<(SoundAnalysis, Vec<SoundMoment>)>> {
    found.map(|(analysis, moments)| Ok((analysis.parsed()?, moments))).transpose()
}

fn cleaned(moments: Vec<SoundMoment>) -> Vec<SoundMoment> {
    moments.into_iter().map(|m| SoundMoment { kind: clean(m.kind), label: clean(m.label), ..m }).collect()
}

impl Store {
    /// Keeps a media item's analysis in place of the one before.
    ///
    /// # Errors
    /// [`Error::Db`], [`Error::Json`].
    pub async fn save_sound(&self, analysis: SoundAnalysis, moments: Vec<SoundMoment>) -> Result<()> {
        let SoundAnalysis { project, media_id, file_key, engine_key, facts } = analysis;
        check_ids([&project, &media_id, &file_key, &engine_key])?;
        let facts = serde_json::to_string(&facts)?;
        let analysis = StoredAnalysis { project, media_id, file_key, engine_key, facts };
        on_backend!(self, db => db.save_sound(analysis, cleaned(moments), now_ms()))
    }

    /// Adds moments to a media item's analysis and replaces its facts; false when it has none.
    ///
    /// # Errors
    /// [`Error::Db`], [`Error::Json`].
    pub async fn add_sound_moments(
        &self,
        project: String,
        media_id: String,
        facts: Value,
        moments: Vec<SoundMoment>,
    ) -> Result<bool> {
        check_ids([&project, &media_id])?;
        let facts = serde_json::to_string(&facts)?;
        on_backend!(self, db => db.add_sound_moments(project, media_id, facts, cleaned(moments)))
    }

    /// The analyses of these media items; items without one are left out.
    ///
    /// # Errors
    /// [`Error::Db`], [`Error::Json`].
    pub async fn sound_analyses(&self, project: String, media_ids: &[String]) -> Result<Vec<SoundAnalysis>> {
        check_ids(media_ids.iter().chain([&project]))?;
        let rows = on_backend!(self, db => db.sound_analyses(project, media_ids))?;
        rows.into_iter().map(StoredAnalysis::parsed).collect()
    }

    /// An analysis of the same file by the same engine, with its moments, in any project.
    ///
    /// # Errors
    /// [`Error::Db`], [`Error::Json`].
    pub async fn sound_of_file(
        &self,
        file_key: String,
        engine_key: String,
    ) -> Result<Option<(SoundAnalysis, Vec<SoundMoment>)>> {
        check_ids([&file_key, &engine_key])?;
        parsed(on_backend!(self, db => db.sound_of_file(file_key, engine_key))?)
    }

    /// The analysis of one media item, with all its moments.
    ///
    /// # Errors
    /// [`Error::Db`], [`Error::Json`].
    pub async fn sound_of_media(
        &self,
        project: String,
        media_id: String,
    ) -> Result<Option<(SoundAnalysis, Vec<SoundMoment>)>> {
        check_ids([&project, &media_id])?;
        parsed(on_backend!(self, db => db.sound_of_media(project, media_id))?)
    }

    /// Moments of a project, best first.
    ///
    /// # Errors
    /// [`Error::Invalid`] for a cursor that names no moment of the project.
    pub async fn sound_moments(
        &self,
        project: String,
        filter: MomentFilter,
        page: PageRequest,
    ) -> Result<Page<ListedMoment>> {
        check_ids(filter.media_ids.iter().chain(&filter.kind).chain([&project]))?;
        let after = page.after(LIST_CHANGED)?;
        let rows = on_backend!(self, db => db.sound_moments(project, filter, after, page.fetch()))?
            .ok_or_else(|| Error::Invalid(LIST_CHANGED.into()))?;
        Ok(Page::from_rows(rows, &page, |m| m.id.clone()))
    }
}
