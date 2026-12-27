//! The reads cutroom makes, one method each. All are `GET`; what is written is in [`super::write`] and
//! [`crate::ingest`].

use std::collections::BTreeSet;
use std::path::Path;

use cutroom_core::id::safe_segment;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use super::client::OpClient;
use super::wire;
use crate::SuiteError;

/// The photo and video library built into `OpenProcessor`.
const BUILT_IN_LIBRARY: &str = "core";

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

/// The library's largest page of face tracks.
const MAX_TRACK_PAGE: u32 = 200;
/// Most pages read of a list that is needed whole.
const MAX_PAGES: usize = 10;
/// Largest music file read (`OpenProcessor` takes none above 64 MiB).
const MAX_MUSIC_BYTES: usize = 64 * 1024 * 1024;
/// Largest caption file read (`OpenProcessor` keeps none above 2 MiB).
const MAX_CAPTION_BYTES: usize = 4 * 1024 * 1024;

/// Whether the library's sharpness check passed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(rename_all = "lowercase")]
#[schema(as = OpQuality)]
pub enum Quality {
    /// Blurred.
    Low,
    /// Not blurred.
    Ok,
}

/// The search terms cutroom passes on. The library knows more of them, which stay out: an area on the map is
/// coordinates, and number plates, folders and hidden photos are no business of a film.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[schema(as = OpFilter)]
pub struct Filter {
    /// All of these people, by id.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub person: Vec<String>,
    /// Any of these places, by key (`country:PT`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub place: Vec<String>,
    /// All of these kinds of object.
    #[serde(default, rename = "object", alias = "class_name", skip_serializing_if = "Vec::is_empty")]
    pub class_name: Vec<String>,
    /// First day.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub taken_from: Option<String>,
    /// Last day.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub taken_to: Option<String>,
    /// Only favourites, or only the others.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub favourite: Option<bool>,
    /// Only sharp ones, or only blurred ones.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub quality: Option<Quality>,
    /// Only photos, or only videos.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub media_kind: Option<wire::MediaKind>,
}

impl Filter {
    /// Whether nothing is asked for.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }

    /// The library's own terms as a filter; `None` when one of them is not passed on.
    #[must_use]
    pub fn from_terms(terms: &Map<String, Value>) -> Option<Self> {
        const CARRIED: [&str; 8] =
            ["person", "place", "class_name", "taken_from", "taken_to", "favourite", "quality", "media_kind"];
        let set = |value: &Value| !value.is_null() && value.as_array().is_none_or(|list| !list.is_empty());
        let mut kept = Map::new();
        for (name, value) in terms.iter().filter(|(_, value)| set(value)) {
            // Every filter of the library names its default view.
            if name == "visibility" && value == "default" {
                continue;
            }
            if !CARRIED.contains(&name.as_str()) {
                return None;
            }
            kept.insert(name.clone(), value.clone());
        }
        serde_json::from_value(Value::Object(kept)).ok()
    }

    fn query(&self) -> Result<Vec<(&'static str, &str)>, SuiteError> {
        let mut query = Vec::new();
        for person in &self.person {
            query.push(("person", segment(person)?));
        }
        query.extend(self.place.iter().map(|place| ("place", place.as_str())));
        query.extend(self.class_name.iter().map(|class| ("class_name", class.as_str())));
        query.extend(self.taken_from.as_deref().map(|day| ("taken_from", day)));
        query.extend(self.taken_to.as_deref().map(|day| ("taken_to", day)));
        query.extend(self.favourite.map(|only| ("favourite", if only { "true" } else { "false" })));
        query.extend(self.quality.map(|q| ("quality", if q == Quality::Ok { "ok" } else { "low" })));
        let kind = |k| if k == wire::MediaKind::Video { "video" } else { "photo" };
        query.extend(self.media_kind.map(|k| ("media_kind", kind(k))));
        Ok(query)
    }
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
        let mut answer: wire::Projects = self.page("/curation/projects", &[], page).await?;
        // The server's built-in library is never listed: it is asked for by name, and goes first.
        if page.cursor.is_none() && !answer.projects.iter().any(|p| p.slug == BUILT_IN_LIBRARY) {
            let path = format!("/curation/projects/{BUILT_IN_LIBRARY}");
            match self.get_json::<wire::Project>(&path, &[]).await {
                Ok(library) => answer.projects.insert(0, library),
                // A server without one, or a key that may not read it.
                Err(SuiteError::Upstream { status: 403 | 404, .. }) => {}
                Err(error) => return Err(error),
            }
        }
        Ok(answer)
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

    /// Library search by words and terms. Either may be empty.
    ///
    /// # Errors
    /// Transport, status and shape errors.
    pub async fn search<T: DeserializeOwned>(
        &self,
        project: &str,
        q: &str,
        filter: &Filter,
        page: &Page,
    ) -> Result<T, SuiteError> {
        let path = format!("{}/search", library(project)?);
        let mut query = vec![("q", q)];
        query.extend(filter.query()?);
        self.page(&path, &query, page).await
    }

    /// A sentence read as search terms. `choices` are `drop`, `pick` and `apply` with the id of a chip.
    ///
    /// # Errors
    /// Transport, status and shape errors.
    pub async fn understand(
        &self,
        project: &str,
        sentence: &str,
        choices: &[(&str, &str)],
    ) -> Result<wire::Understood, SuiteError> {
        let mut query = vec![("q", sentence)];
        query.extend_from_slice(choices);
        self.get_json(&format!("{}/search/understand", library(project)?), &query).await
    }

    /// The keys of the place somebody calls `name`; `None` when the library has no such place.
    ///
    /// # Errors
    /// Transport, status and shape errors.
    pub async fn place_named(&self, project: &str, name: &str) -> Result<Option<Vec<String>>, SuiteError> {
        let path = format!("{}/search/suggest", library(project)?);
        let answer: wire::Suggestions = self.get_json(&path, &[("q", name)]).await?;
        let places = answer.items.iter().filter(|item| item.kind == "place");
        Ok(places.filter_map(|item| Filter::from_terms(&item.filter)).map(|f| f.place).find(|keys| !keys.is_empty()))
    }

    /// What the library's analysis found in a video.
    ///
    /// # Errors
    /// Transport, status and shape errors.
    pub async fn video(&self, project: &str, video: &str) -> Result<wire::VideoDetail, SuiteError> {
        self.get_json(&video_path(project, video)?, &[]).await
    }

    /// The people of a video and when they are in view.
    ///
    /// # Errors
    /// Transport, status and shape errors.
    pub async fn video_people(&self, project: &str, video: &str) -> Result<wire::VideoPeople, SuiteError> {
        self.get_json(&format!("{}/people", video_path(project, video)?), &[]).await
    }

    /// The faces followed through a video, up to 2,000 of them.
    ///
    /// # Errors
    /// Transport, status and shape errors.
    pub async fn face_tracks(&self, project: &str, video: &str) -> Result<Vec<wire::FaceTrack>, SuiteError> {
        let path = format!("{}/face_tracks", video_path(project, video)?);
        let mut page = Page { cursor: None, limit: MAX_TRACK_PAGE };
        let mut tracks = Vec::new();
        for _ in 0..MAX_PAGES {
            let answer: wire::FaceTracks = self.page(&path, &[], &page).await?;
            tracks.extend(answer.tracks);
            page.cursor = answer.next_cursor;
            if page.cursor.is_none() {
                break;
            }
        }
        Ok(tracks)
    }

    /// The spans of one video that match a sentence, best first.
    ///
    /// # Errors
    /// Transport, status and shape errors.
    pub async fn video_moments(&self, project: &str, video: &str, q: &str) -> Result<wire::VideoMoments, SuiteError> {
        self.get_json(&format!("{}/moments", video_path(project, video)?), &[("q", q)]).await
    }

    /// A caption track of a video as `WebVTT`.
    ///
    /// # Errors
    /// Transport and status errors.
    pub async fn caption_text(&self, project: &str, video: &str, caption: &str) -> Result<String, SuiteError> {
        let path = format!("{}/captions/{}.vtt", video_path(project, video)?, segment(caption)?);
        // The bounded read of a picture is one of any small file.
        let (_, bytes) = self.get_picture(&path, MAX_CAPTION_BYTES).await?;
        Ok(String::from_utf8_lossy(&bytes).into_owned())
    }

    /// The ids of the people who may be named: somebody named them and nobody hid them. One photo's own list has the
    /// hidden people in it too, so its names are held against this. A library with faces turned off has none.
    ///
    /// # Errors
    /// Transport, status and shape errors.
    pub async fn visible_people(&self, project: &str) -> Result<BTreeSet<String>, SuiteError> {
        let mut page = Page { cursor: None, limit: MAX_PAGE };
        let mut visible = BTreeSet::new();
        for _ in 0..MAX_PAGES {
            let answer = match self.people(project, &page).await {
                Err(SuiteError::Upstream { status: 404 | 409, .. }) => return Ok(BTreeSet::new()),
                answer => answer?,
            };
            visible.extend(answer.people.into_iter().filter(|p| !p.hidden && p.name.is_some()).map(|p| p.person_id));
            page.cursor = answer.next_cursor;
            if page.cursor.is_none() {
                break;
            }
        }
        Ok(visible)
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

    /// The library's music.
    ///
    /// # Errors
    /// Transport, status and shape errors.
    pub async fn music(&self, project: &str) -> Result<wire::MusicTracks, SuiteError> {
        self.get_json(&format!("{}/music", library(project)?), &[]).await
    }

    /// The track the library suggests for a memory; `None` while it has none ready.
    ///
    /// # Errors
    /// Transport, status and shape errors.
    pub async fn suggested_music(&self, project: &str, memory: &str) -> Result<Option<wire::MusicTrack>, SuiteError> {
        let path = format!("{}/memories/{}/music/suggested", library(project)?, segment(memory)?);
        let answer: wire::MusicSuggested = self.get_json(&path, &[]).await?;
        Ok(answer.track)
    }

    /// A track's sound: the type it is served as and its bytes.
    ///
    /// # Errors
    /// Transport and status errors, [`SuiteError::TooLarge`] past 64 MiB.
    pub async fn music_audio(&self, project: &str, track: &str) -> Result<(String, Vec<u8>), SuiteError> {
        let path = format!("{}/music/{}/audio", library(project)?, segment(track)?);
        self.get_sound(&path, MAX_MUSIC_BYTES).await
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

pub(super) fn segment(value: &str) -> Result<&str, SuiteError> {
    if safe_segment(value) { Ok(value) } else { Err(SuiteError::BadRequest("That is not an OpenProcessor id.".into())) }
}

pub(super) fn video_path(project: &str, video: &str) -> Result<String, SuiteError> {
    Ok(format!("{}/videos/{}", library(project)?, segment(video)?))
}

fn library(project: &str) -> Result<String, SuiteError> {
    Ok(format!("/curation/projects/{}/library", segment(project)?))
}
