//! What a contact sheet reads from `OpenProcessor`: search results with their storyboard tiles, the storyboard sheets,
//! and whether anything in a picture must be covered. The last is new in release 0.8.0; an older answer has none of
//! those fields and no video redaction route.

use serde::Deserialize;
use serde::de::IgnoredAny;

use super::client::OpClient;
use super::read::{segment, video_path};
use super::wire::MediaKind;
use crate::SuiteError;

/// Largest storyboard sheet read (ten tiles by ten).
const MAX_SHEET_BYTES: usize = 8 * 1024 * 1024;
/// Most pages of a video's covered spans followed.
const MAX_REDACTION_PAGES: usize = 20;

/// A page of search results.
#[derive(Debug, Deserialize)]
pub(crate) struct Found {
    pub(crate) photos: Vec<FoundTile>,
}

/// One result, with what a sheet needs of it. Names, captions and alternative text are left unread.
#[derive(Debug, Deserialize)]
pub(crate) struct FoundTile {
    pub(crate) image_id: String,
    pub(crate) media_kind: MediaKind,
    #[serde(default)]
    pub(crate) taken_local: Option<String>,
    #[serde(default)]
    pub(crate) moment: Option<FoundMoment>,
    #[serde(flatten)]
    pub(crate) cover: Cover,
}

/// The second of a video a search matched, and its still.
#[derive(Debug, Deserialize)]
pub(crate) struct FoundMoment {
    pub(crate) t_s: f64,
    #[serde(default)]
    pub(crate) frame: Option<FrameTile>,
}

/// The storyboard tile that shows a second of a video, in the sheet's pixels.
#[derive(Debug, Deserialize)]
pub(crate) struct FrameTile {
    pub(crate) sheet_url: String,
    pub(crate) x: u32,
    pub(crate) y: u32,
    pub(crate) w: u32,
    pub(crate) h: u32,
}

/// The boxes to blur or cover in a picture, of which only whether there are any is read.
#[derive(Debug, Default, Deserialize)]
pub(crate) struct Cover {
    #[serde(default)]
    redact: Vec<IgnoredAny>,
    #[serde(default)]
    redact_pending: bool,
}

impl Cover {
    /// Something in the picture is to be covered, or may have to be once the library has looked.
    pub(crate) fn applies(&self) -> bool {
        self.redact_pending || !self.redact.is_empty()
    }
}

#[derive(Debug, Deserialize)]
struct Redaction {
    #[serde(default)]
    spans: Vec<IgnoredAny>,
    #[serde(default)]
    pending: bool,
    #[serde(default)]
    next_from_s: Option<f64>,
}

impl OpClient {
    /// Whether the still of a photo or video must be covered.
    ///
    /// # Errors
    /// Transport, status and shape errors.
    pub(crate) async fn cover(&self, project: &str, image: &str) -> Result<Cover, SuiteError> {
        let path = format!("/curation/projects/{}/library/photos/{}", segment(project)?, segment(image)?);
        self.get_json(&path, &[]).await
    }

    /// Whether anything is covered at any time of a video. An older library has no such route and covers nothing.
    ///
    /// # Errors
    /// Transport, status and shape errors.
    pub(crate) async fn video_covered(&self, project: &str, video: &str) -> Result<bool, SuiteError> {
        let path = format!("{}/redaction", video_path(project, video)?);
        let mut from = None::<String>;
        for _ in 0..MAX_REDACTION_PAGES {
            let query: Vec<(&str, &str)> = from.iter().map(|at| ("from_s", at.as_str())).collect();
            let page: Redaction = match self.get_json(&path, &query).await {
                Err(SuiteError::Upstream { status: 404, .. }) => return Ok(false),
                page => page?,
            };
            if page.pending || !page.spans.is_empty() {
                return Ok(true);
            }
            let Some(next) = page.next_from_s else { return Ok(false) };
            from = Some(next.to_string());
        }
        // Too long to have been read to its end: not shown rather than guessed.
        Ok(true)
    }

    /// The storyboard sheet a tile is on. Only the sheet's number is taken from `sheet_url`; the address is ours.
    ///
    /// # Errors
    /// [`SuiteError::BadRequest`] for a name that is no sheet; transport and status errors.
    pub(crate) async fn storyboard_sheet(
        &self,
        project: &str,
        video: &str,
        sheet_url: &str,
    ) -> Result<Vec<u8>, SuiteError> {
        let name = sheet_url.split('?').next().unwrap_or_default().rsplit('/').next().unwrap_or_default();
        let number = name.strip_suffix(".jpg").filter(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()));
        let number = number.ok_or_else(|| SuiteError::BadRequest("That is not a storyboard sheet.".into()))?;
        let path = format!("{}/storyboard/{number}.jpg", video_path(project, video)?);
        Ok(self.get_picture(&path, MAX_SHEET_BYTES).await?.1)
    }
}
