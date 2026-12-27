//! The timeline as the checks read it: where each clip is, what of its file it plays, and the shots one sees.

use std::collections::{HashMap, HashSet};

use serde::Deserialize;
use serde_json::Value;

use super::ramp::{self, SpeedKey};

/// Two times closer than this are the same moment.
pub(super) const EPS: f64 = 0.002;

/// A media item as the engine lists it (`packages/timeline/src/mediaSchema.ts`).
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct MediaItem {
    /// Id.
    pub id: String,
    /// `video`, `audio` or `image`.
    pub kind: String,
    /// `false` for a video without sound.
    pub has_audio: Option<bool>,
    /// The picture has holes to see through.
    pub has_alpha: bool,
    /// Set for a graphic the engine drew.
    pub graphic: Option<Graphic>,
}

/// What the engine says of a graphic it drew.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Graphic {
    full_frame: bool,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct Timeline {
    tracks: Vec<Track>,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct Track {
    kind: String,
    muted: bool,
    hidden: bool,
    solo: bool,
    volume: Option<f64>,
    clips: Vec<Clip>,
}

#[derive(Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct Clip {
    id: String,
    kind: String,
    enabled: Option<bool>,
    timeline_in: f64,
    timeline_out: f64,
    media_id: Option<String>,
    source_in: f64,
    source_out: f64,
    speed: Option<f64>,
    speed_keyframes: Vec<SpeedKey>,
    reverse: bool,
    freeze_frame: bool,
    opacity: Option<f64>,
    opacity_keyframes: Vec<Value>,
    volume: Option<f64>,
    volume_keyframes: Vec<Value>,
    picture_layer: i64,
    transform: Option<Value>,
    mask: Option<Value>,
    blend_mode: Option<String>,
}

/// How a clip's file runs as it plays.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Motion {
    /// Forwards at one speed.
    Even,
    /// Forwards, faster or slower as it goes, or standing still.
    Uneven,
    /// Backwards.
    Reversed,
}

/// What a clip is to the picture.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Shown {
    /// Not in it.
    No,
    /// Over or beside what one sees: a picture in a picture, a graphic, a fade.
    Partly,
    /// Covers the whole frame, so it is what one sees.
    Full,
}

/// One clip, placed.
#[derive(Debug)]
pub(super) struct Placed {
    pub id: String,
    pub media: Option<String>,
    /// Higher is drawn over lower: track, layer within it, place in it.
    order: (usize, i64, usize),
    pub start: f64,
    pub end: f64,
    pub source_in: f64,
    pub source_out: f64,
    pub speed: f64,
    pub motion: Motion,
    framing: Option<Value>,
    pub shown: Shown,
    pub audible: bool,
    /// Linear level of its sound.
    pub gain: f64,
}

impl Placed {
    /// The source instants at its start and at its end.
    pub fn edges(&self) -> (f64, f64) {
        if self.motion == Motion::Reversed {
            (self.source_out, self.source_in)
        } else {
            (self.source_in, self.source_out)
        }
    }

    /// Whether `next` carries straight on from this clip, as the two halves of a split do.
    pub fn runs_into(&self, next: &Self) -> bool {
        self.media.is_some()
            && self.media == next.media
            && self.motion != Motion::Reversed
            && next.motion != Motion::Reversed
            && (next.start - self.end).abs() < EPS
            && (next.source_in - self.source_out).abs() < EPS
    }
}

/// A stretch of the picture that shows one thing.
#[derive(Debug)]
pub(super) struct Shot {
    pub start: f64,
    pub end: f64,
    /// Index into the clips of the one it starts with.
    pub clip: usize,
}

/// One timeline, ready to check.
#[derive(Debug)]
pub struct Cut {
    pub(super) clips: Vec<Placed>,
    media: HashMap<String, MediaItem>,
}

/// Whether the picture is drawn full frame, as far as its own framing says.
fn fills(clip: &Clip) -> bool {
    let framed = clip.transform.as_ref().is_none_or(|t| {
        let cropped = ["cropLeft", "cropRight", "cropTop", "cropBottom"];
        t["scale"].as_f64().unwrap_or(1.0) >= 0.99 && cropped.iter().all(|side| t[side].as_f64().unwrap_or(0.0) <= 0.0)
    });
    let blended = clip.blend_mode.as_deref().is_some_and(|mode| mode != "normal");
    framed && clip.mask.is_none() && !blended && (clip.opacity.unwrap_or(1.0) >= 0.99)
}

impl Cut {
    /// Reads a timeline as the engine sends it.
    ///
    /// # Errors
    /// Why it cannot be read.
    pub fn new(timeline: &Value, media: &[MediaItem]) -> Result<Self, String> {
        let timeline = Timeline::deserialize(timeline).map_err(|error| format!("unreadable timeline: {error}"))?;
        let media: HashMap<String, MediaItem> = media.iter().map(|m| (m.id.clone(), m.clone())).collect();
        let soloed = timeline.tracks.iter().any(|t| t.solo);
        let mut clips = Vec::new();
        for (at, track) in timeline.tracks.into_iter().enumerate() {
            let video = track.kind == "video";
            if !video && track.kind != "audio" {
                continue;
            }
            let heard = !track.muted && (!soloed || track.solo);
            let track_gain = track.volume.unwrap_or(1.0);
            for (place, clip) in track.clips.into_iter().enumerate() {
                if clip.enabled == Some(false) || (clip.kind != "media" && clip.kind != "color") {
                    continue;
                }
                let item = clip.media_id.as_ref().and_then(|id| media.get(id));
                let speed = clip.speed.filter(|s| *s > 0.0).unwrap_or(1.0);
                let span = (clip.source_out - clip.source_in).max(0.0);
                let length = if clip.kind == "color" {
                    (clip.timeline_out - clip.timeline_in).max(0.0)
                } else if clip.speed_keyframes.is_empty() || clip.freeze_frame {
                    span / speed
                } else {
                    ramp::duration(&clip.speed_keyframes, span)
                };
                if !(length.is_finite() && clip.timeline_in.is_finite() && length > EPS) {
                    continue;
                }
                let shows = clip.opacity.unwrap_or(1.0) > 0.0 || !clip.opacity_keyframes.is_empty();
                let picture = video && !track.hidden && shows;
                let overlay = item.is_some_and(|m| m.has_alpha && !m.graphic.as_ref().is_some_and(|g| g.full_frame))
                    || item.is_some_and(|m| m.graphic.as_ref().is_some_and(|g| !g.full_frame));
                let gain = clip.volume.unwrap_or(1.0) * track_gain;
                let sounds = clip.kind == "media"
                    && !clip.freeze_frame
                    && item.is_some_and(|m| m.kind != "image" && m.has_audio != Some(false));
                let level = gain > 0.0 || (!clip.volume_keyframes.is_empty() && track_gain > 0.0);
                clips.push(Placed {
                    order: (at, clip.picture_layer, place),
                    start: clip.timeline_in,
                    end: clip.timeline_in + length,
                    source_in: clip.source_in,
                    source_out: clip.source_out,
                    speed,
                    motion: if clip.reverse {
                        Motion::Reversed
                    } else if !clip.speed_keyframes.is_empty() || clip.freeze_frame {
                        Motion::Uneven
                    } else {
                        Motion::Even
                    },
                    shown: match (picture, !overlay && fills(&clip)) {
                        (false, _) => Shown::No,
                        (true, false) => Shown::Partly,
                        (true, true) => Shown::Full,
                    },
                    audible: heard && sounds && level,
                    gain: if gain > 0.0 { gain } else { track_gain },
                    framing: clip.transform,
                    media: clip.media_id,
                    id: clip.id,
                });
            }
        }
        clips.sort_by(|a, b| a.start.total_cmp(&b.start).then(a.order.cmp(&b.order)));
        Ok(Self { clips, media })
    }

    pub(super) fn kind_of(&self, clip: &Placed) -> &str {
        clip.media.as_ref().and_then(|id| self.media.get(id)).map_or("", |m| m.kind.as_str())
    }

    /// Footage in the picture: not a graphic over it, not a colour card.
    pub(super) fn footage(&self) -> impl Iterator<Item = &Placed> {
        self.clips.iter().filter(|c| {
            let item = c.media.as_ref().and_then(|id| self.media.get(id));
            c.shown != Shown::No && item.is_some_and(|m| !m.has_alpha && m.graphic.is_none())
        })
    }

    /// The length of the cut: where the last clip that shows or sounds ends.
    pub(super) fn duration(&self) -> f64 {
        self.clips.iter().filter(|c| c.shown != Shown::No || c.audible).map(|c| c.end).fold(0.0, f64::max)
    }

    /// What one sees, in order: the topmost full-frame clip of each stretch. The halves of a split are one shot.
    pub(super) fn shots(&self) -> Vec<Shot> {
        let full: Vec<usize> = (0..self.clips.len()).filter(|i| self.clips[*i].shown == Shown::Full).collect();
        let mut marks: Vec<f64> = full.iter().flat_map(|i| [self.clips[*i].start, self.clips[*i].end]).collect();
        marks.sort_by(f64::total_cmp);
        marks.dedup_by(|a, b| (*a - *b).abs() < EPS);
        let mut shots: Vec<(Shot, usize)> = Vec::new();
        // The clips that have started and not yet ended, so that each stretch looks at those only.
        let (mut next, mut open) = (0, Vec::<usize>::new());
        for pair in marks.windows(2) {
            let [start, end] = pair else { continue };
            let middle = f64::midpoint(*start, *end);
            while full.get(next).is_some_and(|i| self.clips[*i].start <= middle) {
                open.push(full[next]);
                next += 1;
            }
            open.retain(|i| self.clips[*i].end > middle);
            let Some(top) = open.iter().copied().max_by_key(|i| self.clips[*i].order) else { continue };
            if let Some((shot, last)) = shots.last_mut()
                && (shot.end - start).abs() < EPS
            {
                let (before, now) = (&self.clips[*last], &self.clips[top]);
                if *last == top || (before.runs_into(now) && before.framing == now.framing) {
                    shot.end = *end;
                    *last = top;
                    continue;
                }
            }
            shots.push((Shot { start: *start, end: *end, clip: top }, top));
        }
        shots.into_iter().map(|(shot, _)| shot).collect()
    }

    /// The media id of the music: the one asked for, else the only audio file on the timeline.
    ///
    /// # Errors
    /// Why there is none to check against.
    pub fn music(&self, asked: Option<&str>) -> Result<String, String> {
        if let Some(asked) = asked {
            let there = self.clips.iter().any(|c| c.media.as_deref() == Some(asked));
            return there.then(|| asked.to_owned()).ok_or_else(|| "That music is not on the timeline.".into());
        }
        let mut found = distinct(self.clips.iter().filter(|c| self.kind_of(c) == "audio"));
        match found.len() {
            0 => Err("No music is on the timeline.".into()),
            1 => Ok(found.remove(0)),
            _ => Err("Several audio files are on the timeline: name the music.".into()),
        }
    }

    /// The media that show in the picture.
    #[must_use]
    pub fn picture_media(&self) -> Vec<String> {
        distinct(self.footage())
    }

    /// The media that are heard, the music aside.
    #[must_use]
    pub fn sound_media(&self, music: Option<&str>) -> Vec<String> {
        distinct(self.clips.iter().filter(|c| c.audible && c.media.as_deref() != music))
    }
}

/// The media of these clips, each once, in the order they are first used.
fn distinct<'a>(clips: impl Iterator<Item = &'a Placed>) -> Vec<String> {
    let mut seen = HashSet::new();
    clips.filter_map(|c| c.media.as_ref()).filter(|id| seen.insert(id.as_str())).cloned().collect()
}
