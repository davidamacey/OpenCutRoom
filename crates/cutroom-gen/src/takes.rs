//! Takes: the media files made for a clip, one of them in use. The server's store holds the rows.

use std::future::Future;

use serde::Serialize;
use serde_json::{Value, json};
use uuid::Uuid;

use crate::{error::GenError, gapfill::ClipView};

/// The provider recorded for the file a clip showed before its first generated take.
pub const ORIGINAL: &str = "original";

/// One take.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, utoipa::ToSchema)]
pub struct Take {
    /// Public id.
    pub id: Uuid,
    /// The engine project.
    pub project: String,
    /// The engine clip.
    pub clip: Option<String>,
    /// The engine media file.
    pub media_id: String,
    /// The job that made it.
    pub job: Option<Uuid>,
    /// Who made it (`hearth`, or [`ORIGINAL`]).
    pub provider: String,
    /// The model id.
    pub model: Option<String>,
    /// The prompt; empty for the original file.
    pub prompt: String,
    /// When it was last put on the timeline (Unix milliseconds).
    pub used_at: Option<i64>,
    /// When it was recorded (Unix milliseconds).
    pub created_at: i64,
}

/// A take to record.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewTake {
    /// The engine project.
    pub project: String,
    /// The engine clip.
    pub clip: Option<String>,
    /// The engine media file.
    pub media_id: String,
    /// The job that made it.
    pub job: Option<Uuid>,
    /// Who made it.
    pub provider: String,
    /// The model id.
    pub model: Option<String>,
    /// The prompt.
    pub prompt: String,
}

/// A page of takes, newest first.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TakePage {
    /// The takes.
    pub items: Vec<Take>,
    /// Pass back as the cursor for older ones.
    pub next_cursor: Option<String>,
}

/// The takes repository the server's store provides.
pub trait TakesStore: Send + Sync + 'static {
    /// Record a take.
    fn insert(&self, take: NewTake) -> impl Future<Output = Result<Take, GenError>> + Send;
    /// A take by id; [`GenError::NotFound`] when there is none.
    fn take(&self, id: Uuid) -> impl Future<Output = Result<Take, GenError>> + Send;
    /// Record that a take was put on the timeline now.
    fn mark_used(&self, id: Uuid) -> impl Future<Output = Result<Take, GenError>> + Send;
    /// The takes of one clip, newest first; `limit` is 1 to 200.
    fn list(
        &self,
        project: String,
        clip: String,
        cursor: Option<String>,
        limit: u32,
    ) -> impl Future<Output = Result<TakePage, GenError>> + Send;
}

/// Which take is in use. The timeline is the truth: the take whose file the clip shows. When the clip shows none of
/// them (or is gone), the one used last.
#[must_use]
pub fn chosen(takes: &[Take], shown: Option<&str>) -> Option<Uuid> {
    shown
        .and_then(|media| takes.iter().find(|t| t.media_id == media))
        .or_else(|| takes.iter().filter(|t| t.used_at.is_some()).max_by_key(|t| t.used_at))
        .map(|t| t.id)
}

/// The `updateClip` patch that puts `media_id` in a clip: same length on the timeline, from the file's start, or the
/// whole file when it is shorter. `duration` is `None` for a still picture, which fills any length.
#[must_use]
pub fn use_patch(clip: &ClipView, media_id: &str, duration: Option<f64>) -> Value {
    let wanted = clip.source_span();
    let out = duration.filter(|d| *d > 0.0).map_or(wanted, |d| wanted.min(d));
    json!({ "mediaId": media_id, "sourceIn": 0, "sourceOut": out })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn take(media: &str, used_at: Option<i64>) -> Take {
        Take {
            id: Uuid::new_v4(),
            project: "p".into(),
            clip: Some("c".into()),
            media_id: media.into(),
            job: None,
            provider: "hearth".into(),
            model: None,
            prompt: String::new(),
            used_at,
            created_at: 0,
        }
    }

    #[test]
    fn the_file_on_the_timeline_is_the_chosen_take() {
        let takes = [take("a", Some(9)), take("b", None)];
        assert_eq!(chosen(&takes, Some("b")), Some(takes[1].id));
    }

    #[test]
    fn without_a_match_the_take_used_last_is_chosen() {
        let takes = [take("a", Some(3)), take("b", Some(8)), take("c", None)];
        assert_eq!(chosen(&takes, Some("z")), Some(takes[1].id));
        assert_eq!(chosen(&takes, None), Some(takes[1].id));
        assert_eq!(chosen(&takes[2..], None), None);
    }

    #[test]
    fn a_new_take_keeps_the_clip_length_unless_it_is_shorter() {
        let clip: ClipView = serde_json::from_value(
            json!({ "id": "c", "kind": "media", "timelineIn": 4, "sourceIn": 10, "sourceOut": 16 }),
        )
        .unwrap();
        assert_eq!(use_patch(&clip, "m", Some(10.0)), json!({ "mediaId": "m", "sourceIn": 0, "sourceOut": 6.0 }));
        assert_eq!(use_patch(&clip, "m", Some(5.0))["sourceOut"], 5.0);
        assert_eq!(use_patch(&clip, "m", None)["sourceOut"], 6.0);
    }
}
