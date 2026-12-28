//! Filling a gap on a track: which clips sit beside it, which frame to start from, and how to lay the result in.

use cutroom_core::{
    clip::{SpeedKey, media_seconds},
    id::is_compound,
};
use serde::{Deserialize, Serialize};

use crate::{engine::safe_id, error::GenError, jobs::DAY};

/// Two times closer than this are the same cut (the engine keeps sub-frame crossfade overhangs).
const TOUCHING: f64 = 0.05;

/// The parts of an engine timeline generation reads.
#[derive(Debug, Clone, Deserialize)]
pub struct TimelineView {
    /// Tracks, bottom first.
    pub tracks: Vec<TrackView>,
}

/// One track.
#[derive(Debug, Clone, Deserialize)]
pub struct TrackView {
    /// Track id.
    pub id: String,
    /// `video`, `audio` or `caption`.
    pub kind: String,
    /// Its clips.
    #[serde(default)]
    pub clips: Vec<ClipView>,
}

/// One clip.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ClipView {
    /// Clip id.
    pub id: String,
    /// `media`, `caption`, `color` or `adjustment`.
    pub kind: String,
    /// Start on the timeline, seconds.
    pub timeline_in: f64,
    /// End on the timeline; clips without a source only.
    pub timeline_out: Option<f64>,
    /// Source start; media clips only.
    pub source_in: Option<f64>,
    /// Source end; media clips only.
    pub source_out: Option<f64>,
    /// Playback speed.
    pub speed: Option<f64>,
    /// The speed ramp, which replaces `speed`.
    #[serde(default)]
    pub speed_keyframes: Vec<SpeedKey>,
    /// Holds one frame, and then ignores the ramp.
    #[serde(default)]
    pub freeze_frame: bool,
    /// The media file shown.
    pub media_id: Option<String>,
    /// Free-form label.
    pub label: Option<String>,
}

impl ClipView {
    /// Seconds of source the clip shows.
    #[must_use]
    pub fn source_span(&self) -> f64 {
        (self.source_out.unwrap_or_default() - self.source_in.unwrap_or_default()).max(0.0)
    }

    /// The media file it plays, which a take can stand in for: none for a compound clip, whose footage is inside it.
    #[must_use]
    pub fn recording(&self) -> Option<&str> {
        self.media_id.as_deref().filter(|id| !is_compound(id))
    }

    /// Where the clip ends on the timeline, its speed ramp read as the engine reads it.
    #[must_use]
    pub fn end(&self) -> f64 {
        self.timeline_out.unwrap_or_else(|| {
            let length = media_seconds(self.source_span(), self.speed, &self.speed_keyframes, self.freeze_frame);
            self.timeline_in + length
        })
    }
}

impl TimelineView {
    /// The clip with this id and nothing else.
    #[must_use]
    pub fn clip(&self, id: &str) -> Option<&ClipView> {
        self.tracks.iter().flat_map(|t| &t.clips).find(|c| c.id == id)
    }
}

/// A stretch of a track with nothing on it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct Gap {
    /// The track: a video track for pictures, an audio track for sound.
    pub track_id: String,
    /// Seconds.
    pub start: f64,
    /// Seconds.
    pub end: f64,
}

/// The clips around a gap.
#[derive(Debug, Clone, Copy)]
pub struct Neighbours<'a> {
    /// The last clip ending at or before the gap.
    pub before: Option<&'a ClipView>,
    /// The first clip starting at or after it.
    pub after: Option<&'a ClipView>,
}

impl Gap {
    /// Seconds.
    #[must_use]
    pub fn length(&self) -> f64 {
        self.end - self.start
    }

    /// Check the track id and the times, without the timeline.
    ///
    /// # Errors
    /// [`GenError::Invalid`].
    pub fn validate(&self) -> Result<(), GenError> {
        safe_id(&self.track_id, "track")?;
        if self.start >= 0.0 && self.end > self.start && self.end <= DAY {
            return Ok(());
        }
        Err(GenError::Invalid("That gap has no length.".into()))
    }

    /// The gap's track, which must be of `kind` (`video` or `audio`) and still empty there.
    ///
    /// # Errors
    /// [`GenError::Invalid`] when the times are wrong, the track is of another kind or something is already there.
    pub fn free_on<'a>(&self, timeline: &'a TimelineView, kind: &str) -> Result<&'a TrackView, GenError> {
        if !(self.start >= 0.0 && self.length() > TOUCHING && self.end.is_finite()) {
            return Err(GenError::Invalid("That gap has no length.".into()));
        }
        let track = timeline.tracks.iter().find(|t| t.id == self.track_id && t.kind == kind);
        let track = track.ok_or_else(|| GenError::Invalid(format!("Choose a gap on one of the {kind} tracks.")))?;
        let taken = track.clips.iter().any(|c| c.timeline_in < self.end - TOUCHING && c.end() > self.start + TOUCHING);
        if taken {
            return Err(GenError::Invalid("That stretch of the timeline is no longer empty.".into()));
        }
        Ok(track)
    }

    /// Check the gap against the timeline as it is now and return what surrounds it.
    ///
    /// # Errors
    /// [`GenError::Invalid`] when the times are wrong, the track is not a video track or something is already there.
    pub fn neighbours<'a>(&self, timeline: &'a TimelineView) -> Result<Neighbours<'a>, GenError> {
        let track = self.free_on(timeline, "video")?;
        let before =
            track.clips.iter().filter(|c| c.end() <= self.start + TOUCHING).max_by(|a, b| a.end().total_cmp(&b.end()));
        let after = track
            .clips
            .iter()
            .filter(|c| c.timeline_in >= self.end - TOUCHING)
            .min_by(|a, b| a.timeline_in.total_cmp(&b.timeline_in));
        Ok(Neighbours { before, after })
    }

    /// The time of the last frame before the gap, when a clip runs right up to it: the generated clip starts there.
    #[must_use]
    pub fn start_frame_time(&self, neighbours: Neighbours<'_>, fps: f64) -> Option<f64> {
        let before = neighbours.before?;
        ((self.start - before.end()).abs() <= TOUCHING).then(|| (before.end() - 1.0 / fps).max(0.0))
    }

    /// The time of the first frame after the gap, when a clip starts right where it ends: the generated clip leads
    /// into it.
    #[must_use]
    pub fn end_frame_time(&self, neighbours: Neighbours<'_>) -> Option<f64> {
        let after = neighbours.after?;
        ((after.timeline_in - self.end).abs() <= TOUCHING).then_some(after.timeline_in)
    }
}

impl Neighbours<'_> {
    /// A line for the prompt writer about what the new clip sits between.
    #[must_use]
    pub fn describe(&self) -> String {
        let name = |clip: Option<&ClipView>, none: &str| {
            clip.map_or_else(
                || none.to_string(),
                |c| c.label.as_deref().filter(|l| !l.is_empty()).unwrap_or("another shot").to_string(),
            )
        };
        format!(
            "The clip fills a gap in an edit. Before it: {}. After it: {}.",
            name(self.before, "nothing"),
            name(self.after, "nothing")
        )
    }
}

/// The nearest frame number for a time.
#[must_use]
pub fn frame_at(time: f64, fps: f64) -> u64 {
    // Times are bounded to a day by the request checks, so the value fits.
    #[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "non-negative and bounded")]
    let frame = (time.max(0.0) * fps + 0.000_001).floor() as u64;
    frame
}

#[cfg(test)]
mod tests {
    use super::*;

    fn timeline() -> TimelineView {
        serde_json::from_value(serde_json::json!({ "tracks": [
            { "id": "v1", "kind": "video", "clips": [
                { "id": "a", "kind": "media", "timelineIn": 0, "sourceIn": 2, "sourceOut": 10, "speed": 2,
                  "mediaId": "m1", "label": "The beach" },
                { "id": "b", "kind": "media", "timelineIn": 7, "sourceIn": 0, "sourceOut": 3, "mediaId": "m2" }] },
            { "id": "a1", "kind": "audio", "clips": [] }] }))
        .unwrap()
    }

    fn gap(start: f64, end: f64) -> Gap {
        Gap { track_id: "v1".into(), start, end }
    }

    #[test]
    fn a_compound_clip_has_no_recording_to_make_a_take_of() {
        let clip = |media: serde_json::Value| -> ClipView {
            serde_json::from_value(serde_json::json!({ "id": "a", "kind": "media", "timelineIn": 0, "mediaId": media }))
                .unwrap()
        };
        assert_eq!(clip("m1".into()).recording(), Some("m1"));
        assert_eq!(clip("compound_a".into()).recording(), None);
    }

    #[test]
    fn finds_the_clips_around_a_gap_and_its_start_frame() {
        let timeline = timeline();
        let gap = gap(4.0, 7.0);
        let around = gap.neighbours(&timeline).unwrap();
        assert_eq!((around.before.unwrap().id.as_str(), around.after.unwrap().id.as_str()), ("a", "b"));
        assert!((gap.start_frame_time(around, 25.0).unwrap() - 3.96).abs() < 1e-9);
        assert_eq!(around.describe(), "The clip fills a gap in an edit. Before it: The beach. After it: another shot.");
    }

    #[test]
    fn the_frame_to_lead_into_is_the_first_of_a_clip_that_starts_where_the_gap_ends() {
        let timeline = timeline();
        let touching = gap(4.0, 7.0);
        let time = touching.end_frame_time(touching.neighbours(&timeline).unwrap()).unwrap();
        assert!((time - 7.0).abs() < 1e-9);
        let short = gap(4.0, 6.0);
        assert_eq!(short.end_frame_time(short.neighbours(&timeline).unwrap()), None);
    }

    #[test]
    fn a_gap_away_from_the_clip_before_has_no_start_frame() {
        let timeline = timeline();
        let gap = gap(5.0, 7.0);
        assert_eq!(gap.start_frame_time(gap.neighbours(&timeline).unwrap(), 25.0), None);
    }

    #[test]
    fn refuses_a_taken_stretch_an_audio_track_and_an_empty_gap() {
        let timeline = timeline();
        assert!(gap(3.0, 7.0).neighbours(&timeline).is_err());
        assert!(gap(4.0, 4.0).neighbours(&timeline).is_err());
        assert!(Gap { track_id: "a1".into(), start: 1.0, end: 2.0 }.neighbours(&timeline).is_err());
    }

    #[test]
    fn frame_numbers_do_not_slip_on_exact_times() {
        assert_eq!(frame_at(3.96, 25.0), 99);
        assert_eq!(frame_at(0.0, 30.0), 0);
    }

    #[test]
    fn a_speed_ramp_decides_where_its_clip_ends() {
        // Four seconds of footage held at half speed: the clip runs to 8, not 4.
        let ramped: TimelineView =
            serde_json::from_value(serde_json::json!({ "tracks": [{ "id": "v1", "kind": "video",
            "clips": [{ "id": "a", "kind": "media", "timelineIn": 0, "sourceIn": 0, "sourceOut": 4, "speed": 1,
                "speedKeyframes": [{ "time": 0, "speed": 0.5, "ease": "linear" }], "mediaId": "m1" }] }] }))
            .unwrap();
        let covered = Gap { track_id: "v1".into(), start: 4.0, end: 7.0 };
        assert!(covered.neighbours(&ramped).is_err(), "the ramped clip still plays there");
        let after = Gap { track_id: "v1".into(), start: 8.0, end: 10.0 };
        let around = after.neighbours(&ramped).unwrap();
        let time = after.start_frame_time(around, 25.0).unwrap();
        assert!((time - 7.96).abs() < 1e-6, "{time}");
    }
}
