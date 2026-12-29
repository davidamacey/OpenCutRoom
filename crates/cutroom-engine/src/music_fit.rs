//! Fits a song to a length by taking whole bars out of its middle: one jump from a downbeat to a later downbeat, with a
//! short crossfade, so that the intro and the ending stay and nothing is played faster or slower. The bars come from
//! the engine's `music-beats` reading (Scarlet's `apps/server/src/services/musicBeats.ts`).
//!
//! [`Song::fit`] chooses the jump, [`Place`] is where the song sits on a timeline, and [`Place::ops`] turns both into
//! Scarlet ops for a change the editor reviews.

use cutroom_core::{
    clip::{SpeedKey, media_seconds},
    id::is_compound,
};
use serde::Deserialize;
use serde_json::{Map, Value, json};

#[cfg(test)]
mod tests;

/// The crossfade at a jump, centred on the downbeat, in seconds.
pub const FADE_S: f64 = 0.06;
/// The track a song goes on when it is not on the timeline yet.
const TRACK: &str = "Music";
/// Bars of intro and of ending kept when there is room, and the bars most phrases are counted in.
const PHRASE: usize = 4;
/// Two times this close are the same instant.
const MEET: f64 = 0.002;

/// Why a song cannot be fitted: a sentence the editor reads.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum Unfit {
    /// The song ends before the length asked for.
    #[error("The song is too short: it plays {0} from where it starts, and {1} is wanted. Choose a longer song.")]
    TooShort(String, String),
    /// Even with one bar of intro and one of ending the song is longer.
    #[error("The song cannot be cut down to {1}: with its intro and ending it is at least {0} long.")]
    TooLong(String, String),
    /// The engine could not tell the bars.
    #[error("The bars of this song cannot be told from its sound, so it cannot be cut on them.")]
    NoBars,
    /// The song has that length already.
    #[error("The song already has that length.")]
    Already,
    /// There is no such clip, or it is not a song that can be cut.
    #[error("{0}")]
    Clip(&'static str),
}

fn clock(seconds: f64) -> String {
    let tenths = (seconds.max(0.0) * 10.0).round() / 10.0;
    let minutes = (tenths / 60.0).floor();
    format!("{minutes}:{:04.1}", tenths - minutes * 60.0)
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct Levels {
    step_seconds: f64,
    db: Vec<f64>,
}

/// What the engine measured in a whole song.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct Song {
    /// Where its sound starts and ends in the file, seconds.
    from: f64,
    to: f64,
    /// The first beat of each bar; empty when the meter is unclear.
    downbeats: Vec<f64>,
    levels: Levels,
}

/// The parts of the file to play one after the other, in seconds of the file: one, or two that meet on a downbeat.
#[derive(Debug, Clone, PartialEq)]
pub struct Fit {
    /// Start and end of each part, without the crossfade.
    pub parts: Vec<(f64, f64)>,
}

impl Fit {
    /// How long the result plays.
    #[must_use]
    pub fn length(&self) -> f64 {
        self.parts.iter().map(|(start, end)| end - start).sum()
    }

    /// Where the parts meet, in seconds from the start of the result.
    #[must_use]
    pub fn joins(&self) -> Vec<f64> {
        let mut at = 0.0;
        let ends = self.parts.iter().map(|(start, end)| {
            at += end - start;
            at
        });
        ends.take(self.parts.len().saturating_sub(1)).collect()
    }
}

impl Song {
    /// Mean level between two instants, dB; `None` where nothing was measured.
    fn level(&self, start: f64, end: f64) -> Option<f64> {
        let step = self.levels.step_seconds;
        if step <= 0.0 {
            return None;
        }
        let (mut sum, mut count) = (0.0, 0.0);
        let mut at = self.from;
        for db in &self.levels.db {
            if at + step > start && at < end {
                sum += db;
                count += 1.0;
            }
            at += step;
        }
        (count > 0.0).then(|| sum / count)
    }

    /// The song from `start` to its own end, made to last `target` seconds to within half a bar.
    ///
    /// # Errors
    /// [`Unfit`] when it is too short, cannot be cut that short, or has no clear bars.
    pub fn fit(&self, start: f64, target: f64) -> Result<Fit, Unfit> {
        let whole = self.to - start;
        let bars: Vec<f64> = self.downbeats.iter().copied().filter(|d| *d > start && *d < self.to).collect();
        let mut lengths: Vec<f64> = bars.windows(2).map(|pair| pair[1] - pair[0]).collect();
        lengths.sort_by(f64::total_cmp);
        let bar = lengths.get(lengths.len() / 2).copied();
        let half = bar.unwrap_or(0.0) / 2.0;
        if target > whole + half.max(MEET) {
            return Err(Unfit::TooShort(clock(whole), clock(target)));
        }
        if whole - target <= half.max(MEET) {
            return Ok(Fit { parts: vec![(start, self.to)] });
        }
        let bar = bar.ok_or(Unfit::NoBars)?;
        // A whole bar at least stays on either side of the jump.
        let bars: Vec<f64> =
            bars.into_iter().filter(|b| b - start >= bar - MEET && self.to - b >= bar - MEET).collect();
        let (Some(first), Some(last)) = (bars.first(), bars.last()) else { return Err(Unfit::NoBars) };
        let shortest = whole - (last - first);
        if shortest > target + half {
            return Err(Unfit::TooLong(clock(shortest), clock(target)));
        }
        let (leave, land) = self.jump(&bars, whole - target, half).ok_or(Unfit::NoBars)?;
        Ok(Fit { parts: vec![(start, leave), (land, self.to)] })
    }

    /// The pair of downbeats about `remove` seconds apart whose jump is heard least: the bars on either side are as loud
    /// as the ones they replace, whole phrases go, and some intro and ending stay. Lower is better, in dB or its like.
    fn jump(&self, bars: &[f64], remove: f64, half: f64) -> Option<(f64, f64)> {
        let levels: Vec<Option<f64>> =
            bars.iter().enumerate().map(|(i, b)| self.level(*b, bars.get(i + 1).copied().unwrap_or(self.to))).collect();
        let step = |a: Option<usize>, b: Option<usize>| match (a.and_then(|a| levels[a]), b.and_then(|b| levels[b])) {
            (Some(a), Some(b)) => (a - b).abs(),
            _ => 0.0,
        };
        #[expect(clippy::cast_precision_loss, reason = "at most four")]
        let missing = |kept: usize| PHRASE.saturating_sub(kept) as f64;
        let mut best: Option<(f64, f64, f64)> = None;
        for (i, leave) in bars.iter().enumerate() {
            for (j, land) in bars.iter().enumerate().skip(i + 1) {
                let off = (land - leave - remove).abs();
                if off > half + MEET {
                    continue;
                }
                let loudness = step(Some(i), Some(j)) + step(i.checked_sub(1), j.checked_sub(1));
                let phrase = if (j - i).is_multiple_of(PHRASE) { 0.0 } else { 3.0 };
                let ends = 3.0 * (missing(i + 1) + missing(bars.len() - j));
                let cost = loudness + phrase + ends + off / half;
                if best.is_none_or(|(least, ..)| cost < least) {
                    best = Some((cost, *leave, *land));
                }
            }
        }
        best.map(|(_, leave, land)| (leave, land))
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Timed {
    timeline_in: f64,
    timeline_out: Option<f64>,
    #[serde(default)]
    source_in: f64,
    #[serde(default)]
    source_out: f64,
    speed: Option<f64>,
    #[serde(default)]
    speed_keyframes: Vec<SpeedKey>,
    #[serde(default)]
    freeze_frame: bool,
}

/// Where a clip starts and ends. One that cannot be read reaches to the end, so nothing is laid over it.
fn span(clip: &Value) -> (f64, f64) {
    let Ok(c) = Timed::deserialize(clip) else {
        return (clip["timelineIn"].as_f64().unwrap_or(0.0), f64::INFINITY);
    };
    let end = c.timeline_out.unwrap_or_else(|| {
        c.timeline_in + media_seconds(c.source_out - c.source_in, c.speed, &c.speed_keyframes, c.freeze_frame)
    });
    (c.timeline_in, end)
}

fn list<'a>(value: &'a Value, key: &str) -> impl Iterator<Item = &'a Value> {
    value[key].as_array().into_iter().flatten()
}

/// Where the picture ends: the last clip that is switched on, on a video track that is shown. An adjustment clip has
/// no picture.
#[must_use]
pub fn picture_end(timeline: &Value) -> f64 {
    let shown = list(timeline, "tracks").filter(|t| t["kind"] == "video" && t["hidden"] != true);
    let clips = shown.flat_map(|t| list(t, "clips")).filter(|c| c["enabled"] != false && c["kind"] != "adjustment");
    clips.map(|c| span(c).1).filter(|end| end.is_finite()).fold(0.0, f64::max)
}

/// A song on the timeline, or the place for one.
#[derive(Debug, Clone, PartialEq)]
pub struct Place {
    /// The media file.
    pub media_id: String,
    /// Where it starts on the timeline.
    pub at: f64,
    /// Where it starts in its file.
    pub source_in: f64,
    /// Where it stops playing in its file; `None` when it is not on the timeline yet.
    source_out: Option<f64>,
    /// The first clip, which gives the fitted song its level, fades and effects.
    clip: Map<String, Value>,
    /// The fade its last clip ends with.
    fade_out: f64,
    /// Clips an earlier fit made after the first one, to be taken off.
    old: Vec<String>,
    /// Its track.
    track: Option<String>,
    /// What else is on that track.
    others: Vec<(f64, f64)>,
}

/// Whether `next` is the second part an earlier fit made after `before`.
fn follows(before: &Value, next: &Value) -> bool {
    before["mediaId"] == next["mediaId"]
        && (next["audioFadeIn"].as_f64().unwrap_or(0.0) - FADE_S).abs() < MEET
        && (span(before).1 - span(next).0 - FADE_S).abs() < MEET
}

impl Place {
    /// The song `clip_id` belongs to. A song fitted before is taken as one, whichever of its clips is given.
    ///
    /// # Errors
    /// [`Unfit::Clip`] when it is no song on a sound track at its normal speed.
    pub fn of_clip(timeline: &Value, clip_id: &str) -> Result<Self, Unfit> {
        let track = list(timeline, "tracks")
            .find(|t| list(t, "clips").any(|c| c["id"] == clip_id))
            .ok_or(Unfit::Clip("That clip is not on the timeline."))?;
        if track["kind"] != "audio" {
            return Err(Unfit::Clip("Pick a song on a sound track."));
        }
        let clips: Vec<&Value> = list(track, "clips").collect();
        let mut song: Vec<&Value> = clips.iter().copied().filter(|c| c["id"] == clip_id).collect();
        while let Some(before) = clips.iter().find(|c| !song.contains(c) && follows(c, song[0])) {
            song.insert(0, before);
        }
        while let Some(next) = clips.iter().find(|c| !song.contains(c) && follows(song[song.len() - 1], c)) {
            song.push(next);
        }
        let (first, last) = (song[0], song[song.len() - 1]);
        let (Some("media"), Some(media_id), Some(source_in), Some(clip)) =
            (first["kind"].as_str(), first["mediaId"].as_str(), first["sourceIn"].as_f64(), first.as_object())
        else {
            return Err(Unfit::Clip("Pick a song on a sound track."));
        };
        if is_compound(media_id) {
            return Err(Unfit::Clip("That is a compound clip: pick a song on a sound track."));
        }
        let changed = |c: &&Value| {
            c["speed"].as_f64().is_some_and(|s| (s - 1.0).abs() > 1e-6)
                || list(c, "speedKeyframes").next().is_some()
                || c["reverse"] == true
                || c["freezeFrame"] == true
        };
        if song.iter().any(changed) {
            return Err(Unfit::Clip("Set the song back to its normal speed first."));
        }
        Ok(Self {
            media_id: media_id.to_owned(),
            at: span(first).0,
            source_in,
            source_out: if song.len() == 1 { first["sourceOut"].as_f64() } else { None },
            clip: clip.clone(),
            fade_out: last["audioFadeOut"].as_f64().unwrap_or(0.0),
            old: song[1..].iter().filter_map(|c| c["id"].as_str().map(str::to_owned)).collect(),
            track: track["id"].as_str().map(str::to_owned),
            others: clips.iter().filter(|c| !song.contains(c)).map(|c| span(c)).collect(),
        })
    }

    /// A place for a file that is not on the timeline yet, starting at `at`.
    #[must_use]
    pub fn new(media_id: &str, at: f64) -> Self {
        Self {
            media_id: media_id.to_owned(),
            at,
            source_in: 0.0,
            source_out: None,
            clip: Map::new(),
            fade_out: 0.0,
            old: Vec::new(),
            track: None,
            others: Vec::new(),
        }
    }

    /// The first part's clip: the song's own times, with the crossfade when another part follows.
    fn first(&self, (start, end): (f64, f64), joined: bool) -> Value {
        let length = end - start;
        if joined {
            json!({ "sourceIn": start, "sourceOut": end + FADE_S / 2.0, "audioFadeOut": FADE_S })
        } else {
            json!({ "sourceIn": start, "sourceOut": end, "audioFadeOut": self.fade_out.min(length) })
        }
    }

    /// The part after a join at `at`: the song's clip again, its level keys staying at their place on the timeline.
    fn second(&self, (start, end): (f64, f64), at: f64, id: &str) -> Value {
        let mut clip = self.clip.clone();
        // They belong to the first clip alone.
        for key in ["link", "splitEdit", "shot"] {
            clip.remove(key);
        }
        let from = at - FADE_S / 2.0;
        if let Some(keys) = clip.get_mut("volumeKeyframes").and_then(Value::as_array_mut) {
            for key in keys {
                key["time"] = (key["time"].as_f64().unwrap_or(0.0) - (from - self.at)).into();
            }
        }
        let own = json!({
            "id": id, "kind": "media", "mediaId": self.media_id, "timelineIn": from,
            "sourceIn": start - FADE_S / 2.0, "sourceOut": end,
            "audioFadeIn": FADE_S, "audioFadeOut": self.fade_out.min(end - start - FADE_S / 2.0).max(0.0),
        });
        clip.extend(own.as_object().cloned().unwrap_or_default());
        clip.into()
    }

    /// The ops that play `fit` here. `new_id` gives ids for new clips and tracks.
    ///
    /// # Errors
    /// [`Unfit`] when that is what plays already, or another clip on the track is in the way.
    pub fn ops(&self, timeline: &Value, fit: &Fit, mut new_id: impl FnMut() -> String) -> Result<Vec<Value>, Unfit> {
        let Some(first) = fit.parts.first() else { return Err(Unfit::NoBars) };
        let end = self.at + fit.length();
        let joined = fit.parts.len() > 1;
        if !joined && self.source_out.is_some_and(|out| (out - first.1).abs() < MEET) {
            return Err(Unfit::Already);
        }
        let free = |others: &[(f64, f64)]| others.iter().all(|(a, b)| *a >= end - MEET || *b <= self.at + MEET);
        let mut ops = Vec::new();
        let patch = self.first(*first, joined);
        let track = if let Some(track) = &self.track {
            if !free(&self.others) {
                return Err(Unfit::Clip("Another clip on the song's track is in the way. Move one of them first."));
            }
            ops.extend(self.old.iter().map(|id| json!({ "op": "removeClip", "clipId": id })));
            ops.push(json!({ "op": "updateClip", "clipId": self.clip["id"], "patch": patch }));
            track.clone()
        } else {
            let usable = |t: &&Value| t["kind"] == "audio" && t["name"] == TRACK && t["muted"] != true;
            let found = list(timeline, "tracks")
                .filter(usable)
                .find(|t| free(&list(t, "clips").map(span).collect::<Vec<_>>()))
                .and_then(|t| t["id"].as_str());
            let track = found.map_or_else(&mut new_id, str::to_owned);
            if found.is_none() {
                let new = json!({ "id": track, "kind": "audio", "name": TRACK, "clips": [] });
                ops.push(json!({ "op": "addTrack", "track": new }));
            }
            let mut clip = json!({ "id": new_id(), "kind": "media", "mediaId": self.media_id, "timelineIn": self.at });
            if let (Some(clip), Some(patch)) = (clip.as_object_mut(), patch.as_object()) {
                clip.extend(patch.clone());
            }
            ops.push(json!({ "op": "addClip", "trackId": track, "clip": clip }));
            track
        };
        for (part, join) in fit.parts.iter().skip(1).zip(fit.joins()) {
            let clip = self.second(*part, self.at + join, &new_id());
            ops.push(json!({ "op": "addClip", "trackId": track, "clip": clip }));
        }
        Ok(ops)
    }
}
