//! The clip a mask is made for: the part of its file it shows, and the change that gives it the mask.

use std::time::Duration;

use serde_json::{Value, json};

use super::{MaskError, MaskUse};
use crate::played::PlayedClip;
use crate::voice::VoiceError;

/// A video clip to make a mask for.
#[derive(Debug, Clone, PartialEq)]
pub struct FollowedClip {
    id: String,
    clip: PlayedClip,
}

impl FollowedClip {
    /// The video clip `clip_id` of `timeline`.
    ///
    /// # Errors
    /// [`MaskError`] when there is no such clip, or it is no video clip.
    pub fn find(timeline: &Value, clip_id: &str) -> Result<Self, MaskError> {
        let clip = PlayedClip::find(timeline, clip_id).map_err(|error| match error {
            VoiceError::NotFound(why) => MaskError::NotFound(why),
            VoiceError::BadRequest(why) => MaskError::BadRequest(why),
            other => MaskError::Engine(other.to_string()),
        })?;
        Ok(Self { id: clip_id.to_owned(), clip })
    }

    /// The file it plays.
    #[must_use]
    pub fn media_id(&self) -> &str {
        &self.clip.media_id
    }

    /// The part of the file it shows, with what its transitions show, microseconds; `duration` is the file's, seconds.
    #[must_use]
    pub fn span_us(&self, duration: Option<f64>) -> (u64, u64) {
        let clip = &self.clip;
        if clip.freeze_frame {
            let held = micros(clip.source_in);
            return (held, held + 1);
        }
        let (before, after) = clip.handles();
        let end = duration.map_or(clip.source_out, |d| d.max(clip.source_out).min(clip.source_out + after));
        (micros(clip.source_in - before), micros(end))
    }

    /// The op that gives the clip the mask video `media_id`, whose first frame is at `start_us` of the clip's file. How
    /// the edge of a mask it already has was set stays.
    #[must_use]
    pub fn give(&self, media_id: &str, start_us: u64, used_for: MaskUse) -> Value {
        let mut mask = json!({
            "mediaId": media_id,
            "sourceStart": Duration::from_micros(start_us).as_secs_f64(),
            "use": used_for,
        });
        for set in ["invert", "feather", "grow"] {
            if let Some(value) = self.clip.subject_mask.as_ref().and_then(|had| had.get(set)) {
                mask[set] = value.clone();
            }
        }
        json!({ "op": "updateClip", "clipId": self.id, "patch": { "subjectMask": mask } })
    }
}

#[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "a time in a file, not below 0")]
fn micros(seconds: f64) -> u64 {
    (seconds.max(0.0) * 1e6).round() as u64
}

#[cfg(test)]
mod tests;
