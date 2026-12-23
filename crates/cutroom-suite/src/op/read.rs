//! The reads cutroom makes, one method each. All are `GET`; the only write anywhere is the library ingest.

use std::path::Path;

use serde::de::DeserializeOwned;

use super::client::OpClient;
use super::{is_safe_segment, wire};
use crate::SuiteError;

/// `OpenProcessor`'s largest page.
const MAX_PAGE: u32 = 500;
/// Largest thumbnail passed through.
const MAX_THUMBNAIL_BYTES: usize = 4 * 1024 * 1024;

/// One page of a cursor list.
#[derive(Debug, Clone, Default)]
pub struct Page {
    /// `next_cursor` of the page before.
    pub cursor: Option<String>,
    /// Items wanted.
    pub limit: u32,
}

/// Which bytes to fetch for one item.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Original {
    /// The stored video.
    Video,
    /// The stored photo, as it is.
    Photo,
    /// A JPEG of the photo at most 4096 px long, for formats the engine may not read (HEIC, TIFF).
    PhotoJpeg,
    /// The JPEG preview (at most 1600 px) of a RAW file.
    Preview,
}

impl OpClient {
    /// Projects the key may read.
    ///
    /// # Errors
    /// Transport, status and shape errors.
    pub async fn projects(&self, page: &Page) -> Result<wire::Projects, SuiteError> {
        self.page("/curation/projects", &[], page).await
    }

    /// The slug of the library to use when none is named: the server's default if it is a library, else the first.
    ///
    /// # Errors
    /// [`SuiteError::BadRequest`] when the key sees no library.
    pub async fn default_library(&self) -> Result<String, SuiteError> {
        let answer = self.projects(&Page { cursor: None, limit: 200 }).await?;
        let libraries = || answer.projects.iter().filter(|p| p.kind == "library" && p.status == "active");
        libraries()
            .find(|p| Some(&p.slug) == answer.default_slug.as_ref())
            .or_else(|| libraries().next())
            .map(|p| p.slug.clone())
            .ok_or_else(|| SuiteError::BadRequest("The OpenProcessor key sees no photo library.".into()))
    }

    /// Albums of a library; `q` filters by title words.
    ///
    /// # Errors
    /// Transport, status and shape errors.
    pub async fn albums(&self, project: &str, q: &str, page: &Page) -> Result<wire::Albums, SuiteError> {
        let path = format!("{}/albums", library(project)?);
        let query: &[(&str, &str)] = if q.is_empty() { &[] } else { &[("q", q)] };
        self.page(&path, query, page).await
    }

    /// The photos and videos of an album.
    ///
    /// # Errors
    /// Transport, status and shape errors.
    pub async fn album_items(&self, project: &str, album: &str, page: &Page) -> Result<wire::Tiles, SuiteError> {
        let path = format!("{}/albums/{}/photos", library(project)?, segment(album)?);
        self.page(&path, &[], page).await
    }

    /// Every video of a library.
    ///
    /// # Errors
    /// Transport, status and shape errors.
    pub async fn videos(&self, project: &str, page: &Page) -> Result<wire::Videos, SuiteError> {
        let path = format!("{}/videos", library(project)?);
        self.page(&path, &[], page).await
    }

    /// Library search by words, optionally only items with all of `persons`.
    ///
    /// # Errors
    /// Transport, status and shape errors.
    pub async fn search(
        &self,
        project: &str,
        q: &str,
        persons: &[String],
        page: &Page,
    ) -> Result<wire::Tiles, SuiteError> {
        let path = format!("{}/search", library(project)?);
        let mut query = vec![("q", q)];
        for person in persons {
            query.push(("person", segment(person)?));
        }
        self.page(&path, &query, page).await
    }

    /// People somebody has named.
    ///
    /// # Errors
    /// Transport, status and shape errors; `faces_off` when the library has faces turned off.
    pub async fn people(&self, project: &str, page: &Page) -> Result<wire::People, SuiteError> {
        let path = format!("{}/people", library(project)?);
        self.page(&path, &[("named", "true"), ("include_hidden", "false")], page).await
    }

    /// Memories. `mark_seen=false`, because this `GET` otherwise writes.
    ///
    /// # Errors
    /// Transport, status and shape errors.
    pub async fn memories(&self, project: &str, page: &Page) -> Result<wire::Memories, SuiteError> {
        let path = format!("{}/memories", library(project)?);
        self.page(&path, &[("mark_seen", "false")], page).await
    }

    /// The stored edit of a memory.
    ///
    /// # Errors
    /// Transport, status and shape errors.
    pub async fn memory_timeline(&self, project: &str, memory: &str) -> Result<wire::TimelineDocument, SuiteError> {
        let path = format!("{}/memories/{}/timeline", library(project)?, segment(memory)?);
        let answer: wire::MemoryTimeline = self.get_json(&path, &[]).await?;
        if answer.timeline.version != 1 {
            return Err(SuiteError::BadRequest("This memory's timeline has a version cutroom does not read.".into()));
        }
        Ok(answer.timeline)
    }

    /// One photo or video.
    ///
    /// # Errors
    /// Transport, status and shape errors.
    pub async fn detail(&self, project: &str, image: &str) -> Result<wire::Detail, SuiteError> {
        let path = format!("{}/photos/{}", library(project)?, segment(image)?);
        self.get_json(&path, &[]).await
    }

    /// The small picture of an item: content type and bytes.
    ///
    /// # Errors
    /// Transport and status errors.
    pub async fn thumbnail(&self, project: &str, image: &str) -> Result<(String, Vec<u8>), SuiteError> {
        let path = format!("/curation/projects/{}/images/{}/thumbnail", segment(project)?, segment(image)?);
        self.get_picture(&path, MAX_THUMBNAIL_BYTES).await
    }

    /// Stream one item's bytes to `dest`.
    ///
    /// # Errors
    /// As [`OpClient::download`].
    pub async fn fetch_original(
        &self,
        project: &str,
        image: &str,
        which: Original,
        dest: &Path,
        keep_going: &(dyn Fn() -> bool + Send + Sync),
    ) -> Result<u64, SuiteError> {
        let library = library(project)?;
        let image = segment(image)?;
        let file = format!("/curation/projects/{}/images/{image}/file", segment(project)?);
        let (path, query): (String, &[(&str, &str)]) = match which {
            Original::Video => (format!("{library}/videos/{image}/file"), &[]),
            Original::Photo => (file, &[]),
            Original::PhotoJpeg => (file, &[("max_dim", "4096")]),
            Original::Preview => (format!("{library}/photos/{image}/preview"), &[]),
        };
        self.download(&path, query, dest, keep_going).await
    }

    async fn page<T: DeserializeOwned>(
        &self,
        path: &str,
        query: &[(&str, &str)],
        page: &Page,
    ) -> Result<T, SuiteError> {
        let limit = page.limit.clamp(1, MAX_PAGE).to_string();
        let mut all = query.to_vec();
        all.push(("limit", &limit));
        if let Some(cursor) = page.cursor.as_deref().filter(|c| !c.is_empty()) {
            all.push(("cursor", cursor));
        }
        self.get_json(path, &all).await
    }
}

fn segment(value: &str) -> Result<&str, SuiteError> {
    if is_safe_segment(value) {
        Ok(value)
    } else {
        Err(SuiteError::BadRequest("That is not an OpenProcessor id.".into()))
    }
}

fn library(project: &str) -> Result<String, SuiteError> {
    Ok(format!("/curation/projects/{}/library", segment(project)?))
}
