//! Laying sound on a timeline, as Scarlet ops (`packages/timeline/src/ops.ts` at v0.1.1666). Pure functions over the
//! timeline JSON, shared by narration, sound clean-up and generated sound.

use serde::Deserialize;
use serde_json::{Value, json};
use uuid::Uuid;

use crate::clip::TimelineClip;

/// Two times this close are the same instant.
const MEET: f64 = 1e-6;

/// The tracks of a timeline.
pub fn tracks(timeline: &Value) -> impl Iterator<Item = &Value> {
    timeline["tracks"].as_array().into_iter().flatten()
}

/// The clips of a track.
pub fn clips(track: &Value) -> impl Iterator<Item = &Value> {
    track["clips"].as_array().into_iter().flatten()
}

/// Where a clip sits on the timeline. A clip that cannot be read counts as reaching to the end: the new sound then
/// goes on a track of its own.
fn span(clip: &Value) -> (f64, f64) {
    match TimelineClip::deserialize(clip) {
        Ok(clip) => (clip.timeline_in, clip.end()),
        Err(_) => (clip["timelineIn"].as_f64().unwrap_or(0.0), f64::INFINITY),
    }
}

/// Puts `clip` on the audio track called `name` when it has room there, else on a new track of that name.
#[must_use]
pub fn add_audio(timeline: &Value, name: &str, clip: &Value) -> Vec<Value> {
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
            { "id": "v1", "kind": "video", "name": "Video", "muted": false, "clips": [] },
            { "id": "a1", "kind": "audio", "name": "Music", "muted": false, "clips": [
                { "id": "c2", "kind": "media", "mediaId": "m2", "timelineIn": 0.0, "sourceIn": 1.0, "sourceOut": 21.0 },
            ]},
            { "id": "n1", "kind": "audio", "name": "Narration", "muted": false, "clips": [
                { "id": "c3", "kind": "media", "mediaId": "m3", "timelineIn": 0.0, "sourceIn": 0.0, "sourceOut": 2.0 },
            ]},
        ]})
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
    fn a_speed_ramp_takes_its_track_up_to_where_the_ramp_ends() {
        let mut timeline = timeline();
        // Two seconds of sound at half speed: the clip ends at 4.
        timeline["tracks"][2]["clips"][0]["speedKeyframes"] = json!([{ "time": 0, "speed": 0.5 }]);
        assert_eq!(place_sound(&timeline, "new", 3.0, 1.0, "Narration")[0]["op"], "addTrack");
        assert_eq!(place_sound(&timeline, "new", 4.0, 1.0, "Narration")[0]["trackId"], "n1");
    }
}
