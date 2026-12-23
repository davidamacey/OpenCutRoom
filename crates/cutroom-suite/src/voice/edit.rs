//! The timeline changes of the voice jobs, as Scarlet ops (`packages/timeline/src/ops.ts` at v0.1.1538): swap a
//! clip's sound for a new file, or lay narration on an audio track. Pure functions over the timeline JSON.

use serde_json::{Map, Value, json};
use uuid::Uuid;

use super::VoiceError;

/// Two times this close are the same instant.
const MEET: f64 = 1e-6;

/// The sound of one clip, as a job reads it.
#[derive(Debug, Clone, PartialEq)]
pub struct ClipSound {
    /// The clip.
    pub id: String,
    /// The file it plays.
    pub media_id: String,
    /// Where it starts in the file, seconds.
    pub source_in: f64,
    /// Where it ends in the file, seconds.
    pub source_out: f64,
    /// The clip's own audio stream choice.
    pub audio_track: Option<Value>,
    on_audio_track: bool,
    clip: Map<String, Value>,
}

impl ClipSound {
    /// Seconds of the file the clip plays.
    #[must_use]
    pub fn window(&self) -> f64 {
        self.source_out - self.source_in
    }

    /// Whether `other` still plays the same part of the same file.
    #[must_use]
    pub fn same_source(&self, other: &Self) -> bool {
        self.media_id == other.media_id
            && (self.source_in - other.source_in).abs() < MEET
            && (self.source_out - other.source_out).abs() < MEET
    }
}

fn tracks(timeline: &Value) -> impl Iterator<Item = &Value> {
    timeline["tracks"].as_array().into_iter().flatten()
}

fn clips(track: &Value) -> impl Iterator<Item = &Value> {
    track["clips"].as_array().into_iter().flatten()
}

fn bad(message: &str) -> VoiceError {
    VoiceError::BadRequest(message.into())
}

/// The sound of clip `clip_id`.
///
/// # Errors
/// [`VoiceError`] when there is no such clip, or it makes no sound.
pub fn find_clip(timeline: &Value, clip_id: &str) -> Result<ClipSound, VoiceError> {
    let (track, clip) = tracks(timeline)
        .find_map(|t| clips(t).find(|c| c["id"].as_str() == Some(clip_id)).map(|c| (t, c)))
        .ok_or_else(|| VoiceError::NotFound("That clip is not on the timeline.".into()))?;
    let (Some("media"), Some(media_id), Some(clip_map)) =
        (clip["kind"].as_str(), clip["mediaId"].as_str(), clip.as_object())
    else {
        return Err(bad("Pick a video or sound clip."));
    };
    if clip["enabled"].as_bool() == Some(false) {
        return Err(bad("This clip is switched off."));
    }
    if clip["freezeFrame"].as_bool() == Some(true) {
        return Err(bad("A held frame has no sound."));
    }
    if clip["volume"].as_f64() == Some(0.0) {
        return Err(bad("This clip's sound is off. Pick the clip you can hear."));
    }
    if track["muted"].as_bool() == Some(true) {
        return Err(bad("This clip's track is muted."));
    }
    let source_in = clip["sourceIn"].as_f64().ok_or_else(|| bad("The clip has no start."))?;
    let source_out = clip["sourceOut"].as_f64().ok_or_else(|| bad("The clip has no end."))?;
    if !(source_out - source_in).is_finite() || source_out - source_in <= MEET {
        return Err(bad("The clip is too short."));
    }
    Ok(ClipSound {
        id: clip_id.to_owned(),
        media_id: media_id.to_owned(),
        source_in,
        source_out,
        audio_track: clip.get("audioTrack").filter(|v| !v.is_null()).cloned(),
        on_audio_track: track["kind"].as_str() == Some("audio"),
        clip: clip_map.clone(),
    })
}

/// Where a clip sits on the timeline. A speed ramp's length needs Scarlet's own math, so such a clip counts as
/// reaching to the end: the new sound then goes on a track of its own.
fn span(clip: &Value) -> (f64, f64) {
    let start = clip["timelineIn"].as_f64().unwrap_or(0.0);
    if let Some(end) = clip["timelineOut"].as_f64() {
        return (start, end);
    }
    if clip["speedKeyframes"].as_array().is_some_and(|k| !k.is_empty()) {
        return (start, f64::INFINITY);
    }
    let window = clip["sourceOut"].as_f64().unwrap_or(0.0) - clip["sourceIn"].as_f64().unwrap_or(0.0);
    let speed = clip["speed"].as_f64().filter(|s| *s > 0.0).unwrap_or(1.0);
    (start, start + window.max(0.0) / speed)
}

/// Puts `clip` on the audio track called `name` when it has room there, else on a new track of that name.
fn add_audio(timeline: &Value, name: &str, clip: &Value) -> Vec<Value> {
    let (start, end) = span(clip);
    let free = tracks(timeline).find(|t| {
        t["kind"].as_str() == Some("audio")
            && t["name"].as_str() == Some(name)
            && t["muted"].as_bool() != Some(true)
            && clips(t).all(|c| {
                let (other_start, other_end) = span(c);
                other_start >= end - MEET || other_end <= start + MEET
            })
    });
    if let Some(id) = free.and_then(|t| t["id"].as_str()) {
        return vec![json!({ "op": "addClip", "trackId": id, "clip": clip })];
    }
    let id = Uuid::new_v4().to_string();
    vec![
        json!({ "op": "addTrack", "track": { "id": id, "kind": "audio", "name": name, "clips": [] } }),
        json!({ "op": "addClip", "trackId": id, "clip": clip }),
    ]
}

/// The ops that make `clip` sound from `media_id`, whose first `length` seconds are the clip's sound.
///
/// A sound clip is pointed at the new file. A picture clip is silenced and the new sound laid under it on the audio
/// track `name`, with the same timing, speed, level, fades and effects.
#[must_use]
pub fn replace_sound(timeline: &Value, clip: &ClipSound, media_id: &str, length: f64, name: &str) -> Vec<Value> {
    if clip.on_audio_track {
        return vec![json!({
            "op": "updateClip",
            "clipId": clip.id,
            // The new file has one audio stream.
            "patch": { "mediaId": media_id, "sourceIn": 0, "sourceOut": length, "audioTrack": 0 },
        })];
    }
    let mut sound = Map::new();
    let kept = [
        "timelineIn",
        "speed",
        "speedKeyframes",
        "reverse",
        "volume",
        "volumeKeyframes",
        "audioFadeIn",
        "audioFadeOut",
        "effects",
        "splitEdit",
    ];
    for key in kept {
        if let Some(value) = clip.clip.get(key) {
            sound.insert(key.into(), value.clone());
        }
    }
    sound.insert("id".into(), Uuid::new_v4().to_string().into());
    sound.insert("kind".into(), "media".into());
    sound.insert("mediaId".into(), media_id.into());
    sound.insert("sourceIn".into(), 0.into());
    sound.insert("sourceOut".into(), length.into());
    sound.insert("label".into(), name.into());
    let mut ops = vec![json!({ "op": "updateClip", "clipId": clip.id, "patch": { "volume": 0 } })];
    ops.extend(add_audio(timeline, name, &Value::Object(sound)));
    ops
}

/// The ops that lay `length` seconds of `media_id` on the audio track `name` at `at`.
#[must_use]
pub fn place_sound(timeline: &Value, media_id: &str, at: f64, length: f64, name: &str) -> Vec<Value> {
    let clip = json!({
        "id": Uuid::new_v4().to_string(), "kind": "media", "mediaId": media_id,
        "timelineIn": at, "sourceIn": 0, "sourceOut": length, "label": name,
    });
    add_audio(timeline, name, &clip)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn timeline() -> Value {
        json!({ "tracks": [
            { "id": "v1", "kind": "video", "name": "Video", "muted": false, "clips": [
                { "id": "c1", "kind": "media", "mediaId": "m1", "timelineIn": 2.0, "sourceIn": 10.0, "sourceOut": 14.0,
                  "speed": 2.0, "volume": 0.8, "audioFadeIn": 0.5, "opacity": 1.0, "effects": [{ "type": "eq" }],
                  "transform": { "x": 0.1 } },
                { "id": "mute", "kind": "media", "mediaId": "m1", "timelineIn": 8.0, "sourceIn": 0.0, "sourceOut": 1.0,
                  "volume": 0.0 },
                { "id": "still", "kind": "media", "mediaId": "m1", "timelineIn": 9.0, "sourceIn": 0.0,
                  "sourceOut": 1.0, "freezeFrame": true },
                { "id": "colour", "kind": "color", "timelineIn": 10.0, "timelineOut": 11.0 },
                { "id": "off", "kind": "media", "mediaId": "m1", "timelineIn": 12.0, "sourceIn": 0.0, "sourceOut": 1.0,
                  "enabled": false },
            ]},
            { "id": "a1", "kind": "audio", "name": "Music", "muted": false, "clips": [
                { "id": "c2", "kind": "media", "mediaId": "m2", "timelineIn": 0.0, "sourceIn": 1.0, "sourceOut": 21.0,
                  "audioTrack": 1 },
            ]},
            { "id": "n1", "kind": "audio", "name": "Narration", "muted": false, "clips": [
                { "id": "c3", "kind": "media", "mediaId": "m3", "timelineIn": 0.0, "sourceIn": 0.0, "sourceOut": 2.0 },
            ]},
        ]})
    }

    #[test]
    fn a_picture_clip_is_silenced_and_its_new_sound_laid_under_it() {
        let timeline = timeline();
        let clip = find_clip(&timeline, "c1").unwrap();
        assert!((clip.window() - 4.0).abs() < 1e-9);
        let ops = replace_sound(&timeline, &clip, "new", 4.0, "Cleaned audio");
        assert_eq!(ops[0], json!({ "op": "updateClip", "clipId": "c1", "patch": { "volume": 0 } }));
        assert_eq!(ops[1]["op"], "addTrack");
        assert_eq!(ops[1]["track"]["kind"], "audio");
        assert_eq!(ops[2]["trackId"], ops[1]["track"]["id"]);
        let sound = &ops[2]["clip"];
        assert_eq!(sound["mediaId"], "new");
        assert_eq!((sound["timelineIn"].as_f64(), sound["sourceIn"].as_f64()), (Some(2.0), Some(0.0)));
        assert_eq!((sound["sourceOut"].as_f64(), sound["speed"].as_f64()), (Some(4.0), Some(2.0)));
        assert_eq!((sound["volume"].as_f64(), sound["audioFadeIn"].as_f64()), (Some(0.8), Some(0.5)));
        assert_eq!(sound["effects"][0]["type"], "eq");
        assert!(sound.get("transform").is_none() && sound.get("opacity").is_none());
    }

    #[test]
    fn a_sound_clip_is_pointed_at_the_new_file() {
        let timeline = timeline();
        let clip = find_clip(&timeline, "c2").unwrap();
        assert_eq!(clip.audio_track, Some(json!(1)));
        let ops = replace_sound(&timeline, &clip, "new", 20.0, "Cleaned audio");
        assert_eq!(
            ops,
            vec![json!({ "op": "updateClip", "clipId": "c2",
                "patch": { "mediaId": "new", "sourceIn": 0, "sourceOut": 20.0, "audioTrack": 0 } })]
        );
    }

    #[test]
    fn clips_without_sound_are_refused() {
        let timeline = timeline();
        for id in ["mute", "still", "colour", "off", "missing"] {
            assert!(find_clip(&timeline, id).is_err(), "{id}");
        }
    }

    #[test]
    fn narration_reuses_its_track_only_where_it_is_free() {
        let timeline = timeline();
        let free = place_sound(&timeline, "new", 2.0, 3.0, "Narration");
        assert_eq!(free.len(), 1);
        assert_eq!(free[0]["trackId"], "n1");
        let taken = place_sound(&timeline, "new", 1.5, 3.0, "Narration");
        assert_eq!(taken[0]["op"], "addTrack");
        assert_eq!(taken[1]["clip"]["timelineIn"], 1.5);
    }

    #[test]
    fn a_speed_ramp_counts_as_taking_the_rest_of_its_track() {
        let mut timeline = timeline();
        timeline["tracks"][2]["clips"][0]["speedKeyframes"] = json!([{ "time": 0, "speed": 2 }]);
        assert_eq!(place_sound(&timeline, "new", 50.0, 1.0, "Narration")[0]["op"], "addTrack");
    }
}
