//! A clip on a video track as a job that works on its file reads it: which part of the file it shows, at what speed,
//! and what its transitions show beyond it.

use cutroom_core::clip::SpeedKey;
use serde::Deserialize;
use serde_json::Value;

use crate::voice::VoiceError;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Raw {
    kind: String,
    media_id: Option<String>,
    #[serde(default)]
    source_in: f64,
    #[serde(default)]
    source_out: f64,
    speed: Option<f64>,
    #[serde(default)]
    speed_keyframes: Vec<SpeedKey>,
    #[serde(default)]
    reverse: bool,
    #[serde(default)]
    freeze_frame: bool,
    subject_mask: Option<Value>,
}

/// One clip of a video track that plays a file.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct PlayedClip {
    /// The file it plays.
    pub(crate) media_id: String,
    /// The part of the file it plays, seconds.
    pub(crate) source_in: f64,
    pub(crate) source_out: f64,
    /// Its speed, when it has one speed.
    speed: Option<f64>,
    speed_keyframes: Vec<SpeedKey>,
    reverse: bool,
    /// It holds one picture.
    pub(crate) freeze_frame: bool,
    /// The moving mask it has, as the engine wrote it.
    pub(crate) subject_mask: Option<Value>,
    /// How long its transition from the clip before lasts, and the next clip's from it, seconds as played.
    transition_in: f64,
    transition_out: f64,
}

/// Seconds a clip's transition from the clip before it lasts.
fn transition(clip: Option<&Value>) -> f64 {
    clip.and_then(|c| c["transitionIn"]["duration"].as_f64()).filter(|d| *d > 0.0).unwrap_or(0.0)
}

impl PlayedClip {
    /// The video clip `clip_id` of `timeline`.
    ///
    /// # Errors
    /// [`VoiceError`] when there is no such clip, or it is no video clip.
    pub(crate) fn find(timeline: &Value, clip_id: &str) -> Result<Self, VoiceError> {
        let lists = |value: &'_ Value, key: &str| value[key].as_array().cloned().unwrap_or_default();
        let tracks = lists(timeline, "tracks");
        let found = tracks.iter().find_map(|track| {
            let mut clips = lists(track, "clips");
            clips.sort_by(|a, b| {
                a["timelineIn"].as_f64().unwrap_or(0.0).total_cmp(&b["timelineIn"].as_f64().unwrap_or(0.0))
            });
            let at = clips.iter().position(|c| c["id"] == clip_id)?;
            Some((track, clips, at))
        });
        let (track, clips, at) =
            found.ok_or_else(|| VoiceError::NotFound("That clip is not on the timeline.".into()))?;
        let not_video = || VoiceError::BadRequest("Pick a video clip.".into());
        let raw = Raw::deserialize(&clips[at]).map_err(|_| not_video())?;
        let (true, "media", Some(media_id)) = (track["kind"] == "video", raw.kind.as_str(), raw.media_id) else {
            return Err(not_video());
        };
        Ok(Self {
            media_id,
            source_in: raw.source_in,
            source_out: raw.source_out,
            speed: raw.speed,
            speed_keyframes: raw.speed_keyframes,
            reverse: raw.reverse,
            freeze_frame: raw.freeze_frame,
            subject_mask: raw.subject_mask,
            transition_in: transition(clips.get(at)),
            transition_out: transition(clips.get(at + 1)),
        })
    }

    /// Its slowest and its fastest speed.
    pub(crate) fn speeds(&self) -> (f64, f64) {
        if self.speed_keyframes.is_empty() {
            let flat = self.speed.filter(|s| *s > 0.0).unwrap_or(1.0);
            return (flat, flat);
        }
        let speeds = self.speed_keyframes.iter().map(|k| k.speed);
        (speeds.clone().fold(f64::INFINITY, f64::min), speeds.fold(0.0, f64::max))
    }

    /// Seconds of the file before and after the clip that its transitions show.
    pub(crate) fn handles(&self) -> (f64, f64) {
        let fastest = self.speeds().1;
        let (before, after) = (self.transition_in * fastest, self.transition_out * fastest);
        // Played backwards, what comes before the clip is what follows it in the file.
        if self.reverse { (after, before) } else { (before, after) }
    }
}
