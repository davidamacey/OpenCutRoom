//! Turns picked video moments, or a memory's stored edit (`memory_timeline/1`), into Scarlet timeline ops for one
//! proposal the editor reviews. New material goes after whatever the timeline already holds.

use std::collections::HashMap;

use cutroom_core::clip::{SpeedKey, media_seconds};
use serde::Deserialize;
use serde_json::{Value, json};
use uuid::Uuid;

use crate::SuiteError;
use crate::music::AddedTrack;
use crate::op::wire::{EndCard, MediaKind, Motion, Music, Shot, TimelineDocument};
use crate::pull::MomentRange;

/// Seconds a photo stays when nothing says how long.
const PHOTO_SECONDS: f64 = 3.0;
/// Seconds a chapter title stands when the memory gives none.
const CHAPTER_SECONDS: f64 = 2.0;
/// Seconds a closing card stands when it is made only to name the song.
const CARD_SECONDS: f64 = 3.0;
/// The levels a song may be set to, in decibels.
const GAIN_DB: (f64, f64) = (-60.0, 24.0);
/// Scarlet's longest transition.
const MAX_TRANSITION: f64 = 10.0;
/// Shorter than a frame at 25 fps: not worth a clip.
const MIN_SECONDS: f64 = 0.04;
const FULL: [f64; 4] = [0.0, 0.0, 1.0, 1.0];

/// An imported item, as the engine knows it.
#[derive(Debug, Clone)]
pub struct SourceMedia {
    /// Engine media id.
    pub media_id: String,
    /// Photo or video.
    pub kind: MediaKind,
    /// Pixel width over height, when known.
    pub aspect: Option<f64>,
}

/// A track of the timeline being added to.
#[derive(Debug, Clone, PartialEq)]
pub struct TrackState {
    /// Track id.
    pub id: String,
    /// `video`, `audio` or `caption`.
    pub kind: String,
    /// Where its last clip ends.
    pub end: f64,
}

/// What to propose.
#[derive(Debug)]
pub struct Proposal {
    /// Scarlet `TimelineOp`s.
    pub ops: Vec<Value>,
    /// Pictures and video spans among them.
    pub clips: usize,
    /// What was left out, in sentences.
    pub warnings: Vec<String>,
}

#[derive(Deserialize)]
struct EngineTrack {
    id: String,
    kind: String,
    #[serde(default)]
    clips: Vec<EngineClip>,
}

/// Where an engine clip sits on the timeline.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct EngineClip {
    #[serde(default)]
    pub(crate) timeline_in: f64,
    timeline_out: Option<f64>,
    source_in: Option<f64>,
    source_out: Option<f64>,
    speed: Option<f64>,
    #[serde(default)]
    speed_keyframes: Vec<SpeedKey>,
    #[serde(default)]
    freeze_frame: bool,
}

impl EngineClip {
    pub(crate) fn end(&self) -> f64 {
        self.timeline_out.unwrap_or_else(|| {
            let span = self.source_out.unwrap_or(0.0) - self.source_in.unwrap_or(0.0);
            self.timeline_in + media_seconds(span, self.speed, &self.speed_keyframes, self.freeze_frame)
        })
    }
}

/// The tracks of an engine `Timeline`, with where each one ends.
///
/// # Errors
/// [`SuiteError::Engine`] when a track cannot be read: left out, new material could be laid over it.
pub fn tracks_of(timeline: &Value) -> Result<Vec<TrackState>, SuiteError> {
    let tracks = Vec::<EngineTrack>::deserialize(&timeline["tracks"]).map_err(|error| {
        tracing::warn!(%error, "the engine's timeline could not be read");
        SuiteError::Engine("its timeline could not be read.".into())
    })?;
    let tracks = tracks.into_iter().map(|t| {
        let end = t.clips.iter().map(EngineClip::end).fold(0.0, f64::max);
        TrackState { id: t.id, kind: t.kind, end }
    });
    Ok(tracks.collect())
}

struct Caption {
    start: f64,
    end: f64,
    text: String,
}

struct Builder {
    tracks: Vec<TrackState>,
    offset: f64,
    ops: Vec<Value>,
    captions: Vec<Caption>,
    clips: usize,
    left_out: usize,
}

impl Builder {
    fn new(tracks: &[TrackState]) -> Self {
        let offset = tracks.iter().map(|t| t.end).fold(0.0, f64::max);
        Self { tracks: tracks.to_vec(), offset, ops: Vec::new(), captions: Vec::new(), clips: 0, left_out: 0 }
    }

    /// The `nth` track of a kind, added when the timeline has fewer.
    fn track(&mut self, kind: &str, nth: usize) -> String {
        loop {
            if let Some(track) = self.tracks.iter().filter(|t| t.kind == kind).nth(nth) {
                return track.id.clone();
            }
            self.new_track(kind, if kind == "caption" { "Captions" } else { "Library" });
        }
    }

    fn new_track(&mut self, kind: &str, name: &str) -> String {
        let id = format!("op-{kind}-{}", Uuid::new_v4().simple());
        self.ops.push(json!({"op": "addTrack", "track": {"id": id, "kind": kind, "name": name, "clips": []}}));
        self.tracks.push(TrackState { id: id.clone(), kind: kind.to_owned(), end: 0.0 });
        id
    }

    fn add(&mut self, track: &str, mut clip: Value) {
        clip["id"] = json!(format!("op-{}", Uuid::new_v4().simple()));
        self.ops.push(json!({"op": "addClip", "trackId": track, "clip": clip}));
    }

    fn caption(&mut self, start: f64, end: f64, text: &str) {
        let text = text.trim();
        if !text.is_empty() {
            self.captions.push(Caption { start, end, text: text.to_owned() });
        }
    }

    fn card(&mut self, start: f64, end: f64) {
        let track = self.track("video", 0);
        self.add(&track, json!({"kind": "color", "timelineIn": start, "timelineOut": end, "color": "#000000"}));
    }

    /// Captions share one track, so those starting together are joined and each ends where the next starts.
    fn finish(mut self, mut warnings: Vec<String>) -> Proposal {
        let mut captions = std::mem::take(&mut self.captions);
        captions.sort_by(|a, b| a.start.total_cmp(&b.start));
        let mut joined: Vec<Caption> = Vec::new();
        for next in captions {
            match joined.last_mut() {
                Some(last) if (next.start - last.start).abs() < MIN_SECONDS => {
                    last.text = format!("{}\n{}", last.text, next.text);
                    last.end = last.end.max(next.end);
                }
                Some(last) => {
                    last.end = last.end.min(next.start);
                    joined.push(next);
                }
                None => joined.push(next),
            }
        }
        for c in joined.into_iter().filter(|c| c.end - c.start >= MIN_SECONDS) {
            let track = self.track("caption", 0);
            let at = self.offset;
            let clip =
                json!({"kind": "caption", "timelineIn": at + c.start, "timelineOut": at + c.end, "text": c.text});
            self.add(&track, clip);
        }
        if self.left_out > 0 {
            warnings.push(format!("{} shots were left out because their files were not copied.", self.left_out));
        }
        Proposal { ops: self.ops, clips: self.clips, warnings }
    }
}

/// The picked video spans, one after another. A photo among them stays a few seconds.
#[must_use]
pub fn from_moments(moments: &[MomentRange], media: &HashMap<String, SourceMedia>, tracks: &[TrackState]) -> Proposal {
    let mut builder = Builder::new(tracks);
    let mut at = builder.offset;
    for moment in moments {
        let Some(source) = media.get(&moment.image_id) else {
            builder.left_out += 1;
            continue;
        };
        let (source_in, source_out) = match source.kind {
            MediaKind::Video => (moment.start_s, moment.end_s),
            MediaKind::Photo => (0.0, PHOTO_SECONDS),
        };
        if source_out - source_in < MIN_SECONDS {
            continue;
        }
        let track = builder.track("video", 0);
        let clip = json!({"kind": "media", "mediaId": source.media_id, "timelineIn": at,
                          "sourceIn": source_in, "sourceOut": source_out});
        builder.add(&track, clip);
        builder.clips += 1;
        at += source_out - source_in;
    }
    builder.finish(Vec::new())
}

/// One frame of the memory: a single shot, or the cells of a shared frame.
struct Frame<'a> {
    start: f64,
    end: f64,
    cells: Vec<&'a Shot>,
}

/// Shots as frames in time order, none running into the next.
fn frames(items: &[Shot]) -> Vec<Frame<'_>> {
    let mut frames: Vec<Frame<'_>> = Vec::new();
    for shot in items {
        let end = shot.start_s + shot.duration_s;
        match (&shot.split, frames.last_mut()) {
            (Some(split), Some(last)) if split.slot > 0 => {
                last.end = last.end.max(end);
                last.cells.push(shot);
            }
            _ => frames.push(Frame { start: shot.start_s, end, cells: vec![shot] }),
        }
    }
    frames.sort_by(|a, b| a.start.total_cmp(&b.start));
    for i in 1..frames.len() {
        let next = frames[i].start;
        frames[i - 1].end = frames[i - 1].end.min(next);
    }
    frames
}

/// The closing card: the memory's lines, and the song's credit unless a line already names the song and its artist.
fn closing(card: Option<&EndCard>, song: Option<&AddedTrack>) -> Option<(f64, Vec<String>)> {
    let mut lines = card.map(|c| c.lines.clone()).unwrap_or_default();
    let mut duration = card.map_or(0.0, |c| c.duration_s);
    if let Some(AddedTrack { track, .. }) = song
        && let Some(credit) = &track.credit
    {
        let names = |line: &String| {
            let line = line.to_lowercase();
            let named = |name: &str| !name.is_empty() && line.contains(&name.to_lowercase());
            line == credit.to_lowercase() || (named(&track.title) && named(&track.artist))
        };
        if !lines.iter().any(names) {
            lines.push(credit.clone());
            if duration < MIN_SECONDS {
                duration = CARD_SECONDS;
            }
        }
    }
    (duration >= MIN_SECONDS).then_some((duration, lines))
}

/// The song on a track of its own, from the place in it the memory starts at, under the `length` of the film.
fn add_song(builder: &mut Builder, music: &Music, song: &AddedTrack, length: f64, warnings: &mut Vec<String>) {
    let start = music.start_s.max(0.0);
    // A length the library does not know is taken to be long enough.
    let left = if song.track.duration_s > 0.0 { song.track.duration_s - start } else { length };
    let span = length.min(left);
    if span + MIN_SECONDS < length {
        warnings.push("The memory's song ends before the film does.".to_owned());
    }
    if span < MIN_SECONDS {
        return;
    }
    let fade = |seconds: f64| seconds.clamp(0.0, span / 2.0);
    let clip = json!({"kind": "media", "mediaId": song.media_id, "timelineIn": builder.offset,
        "sourceIn": start, "sourceOut": start + span,
        "volume": 10_f64.powf(music.gain_db.clamp(GAIN_DB.0, GAIN_DB.1) / 20.0),
        "audioFadeIn": fade(music.fade_in_s), "audioFadeOut": fade(music.fade_out_s)});
    let track = builder.new_track("audio", "Music");
    builder.add(&track, clip);
}

/// The memory's title card, shots, captions, end card and, once it is in the project, its song.
#[must_use]
pub fn from_memory(
    document: &TimelineDocument,
    media: &HashMap<String, SourceMedia>,
    tracks: &[TrackState],
    song: Option<&AddedTrack>,
) -> Proposal {
    let mut builder = Builder::new(tracks);
    let canvas = match document.preset.as_str() {
        "portrait_1080p" => 9.0 / 16.0,
        "square_1080p" => 1.0,
        _ => 16.0 / 9.0,
    };
    let frames = frames(&document.items);
    for (index, frame) in frames.iter().enumerate() {
        add_frame(&mut builder, frame, index > 0, canvas, media);
    }
    if let Some(card) = &document.title_card {
        // A card drawn under a shot would be hidden, so it is only laid where no shot plays yet.
        if frames.first().is_none_or(|f| f.start >= card.duration_s - 1e-6) && card.duration_s >= MIN_SECONDS {
            let at = builder.offset;
            builder.card(at, at + card.duration_s);
        }
        let text = [Some(card.title.as_str()), card.subtitle.as_deref()].into_iter().flatten();
        builder.caption(0.0, card.duration_s, &text.collect::<Vec<_>>().join("\n"));
    }
    let shots_end = frames.last().map_or(0.0, |f| f.end);
    let mut length = shots_end.max(document.title_card.as_ref().map_or(0.0, |card| card.duration_s));
    if let Some((duration, lines)) = closing(document.end_card.as_ref(), song) {
        let at = builder.offset + shots_end;
        builder.card(at, at + duration);
        builder.caption(shots_end, shots_end + duration, &lines.join("\n"));
        length = length.max(shots_end + duration);
    }
    let mut warnings = Vec::new();
    if let Some(music) = &document.music {
        match song {
            Some(song) => add_song(&mut builder, music, song, length, &mut warnings),
            None => warnings.push("The memory's music is not on the timeline. Add music in the editor.".to_owned()),
        }
    }
    builder.finish(warnings)
}

fn add_frame(builder: &mut Builder, frame: &Frame<'_>, joins: bool, canvas: f64, media: &HashMap<String, SourceMedia>) {
    let length = frame.end - frame.start;
    if length < MIN_SECONDS {
        return;
    }
    let shared = frame.cells.len() > 1;
    for (nth, shot) in frame.cells.iter().enumerate() {
        if let Some(text) = &shot.chapter_title {
            let stands = shot.chapter_card_s.unwrap_or(CHAPTER_SECONDS).min(length);
            builder.caption(frame.start, frame.start + stands, text);
        }
        if let Some(text) = &shot.caption {
            builder.caption(frame.start, frame.end, text);
        }
        let Some(source) = media.get(&shot.image_id) else {
            builder.left_out += 1;
            continue;
        };
        let (source_in, mut source_out) = match &shot.clip {
            Some(span) => (span.start_s, span.end_s.min(span.start_s + length)),
            None => (0.0, length),
        };
        source_out = source_out.max(source_in + MIN_SECONDS);
        let mut clip = json!({"kind": "media", "mediaId": source.media_id,
                              "timelineIn": builder.offset + frame.start,
                              "sourceIn": source_in, "sourceOut": source_out});
        if shot.clip.as_ref().is_some_and(|span| !span.with_sound) {
            clip["volume"] = json!(0);
        }
        if let (true, Some(kind)) = (joins && shot.transition_s > 0.0, transition(&shot.transition)) {
            clip["transitionIn"] = json!({"type": kind, "duration": shot.transition_s.min(MAX_TRANSITION).min(length)});
        }
        if shared {
            let of = f64::from(shot.split.as_ref().map_or(1, |s| s.of).max(1));
            let slot = f64::from(shot.split.as_ref().map_or(0, |s| s.slot));
            clip["transform"] = json!({"x": (slot + 0.5) / of - 0.5, "y": 0.0, "scale": 1.0 / of});
        } else if let (Some(motion), Some(aspect)) = (&shot.motion, source.aspect) {
            add_motion(&mut clip, motion, aspect, canvas, length);
        }
        let track = builder.track("video", nth);
        builder.add(&track, clip);
        builder.clips += 1;
    }
}

fn transition(name: &str) -> Option<&'static str> {
    match name {
        "dissolve" => Some("dissolve"),
        "slide" => Some("slide"),
        _ => None,
    }
}

/// The Scarlet transform that shows the rectangle `r` of a picture as large as the canvas allows. Scarlet's scale 1
/// is the whole picture fitted inside the canvas, and its offsets are fractions of the canvas.
fn shows(r: [f64; 4], aspect: f64, canvas: f64) -> Value {
    let width = (aspect / canvas).min(1.0);
    let height = (canvas / aspect).min(1.0);
    let rect_width = (r[2] - r[0]).clamp(0.05, 1.0);
    let rect_height = (r[3] - r[1]).clamp(0.05, 1.0);
    let scale = (1.0 / (rect_width * width)).min(1.0 / (rect_height * height));
    let x = (0.5 - f64::midpoint(r[0], r[2])) * width * scale;
    let y = (0.5 - f64::midpoint(r[1], r[3])) * height * scale;
    json!({"x": x, "y": y, "scale": scale})
}

/// Whether two rectangles differ by less than a pixel of any real picture.
fn same(a: [f64; 4], b: [f64; 4]) -> bool {
    a.iter().zip(b).all(|(x, y)| (x - y).abs() < 1e-6)
}

fn add_motion(clip: &mut Value, motion: &Motion, aspect: f64, canvas: f64, length: f64) {
    if !(aspect.is_finite() && aspect > 0.0) || (same(motion.from, FULL) && same(motion.to, FULL)) {
        return;
    }
    let from = shows(motion.from, aspect, canvas);
    if same(motion.from, motion.to) {
        clip["transform"] = from;
    } else {
        let to = shows(motion.to, aspect, canvas);
        clip["keyframes"] = json!([{"time": 0.0, "transform": from}, {"time": length, "transform": to}]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn media(pairs: &[(&str, MediaKind)]) -> HashMap<String, SourceMedia> {
        pairs
            .iter()
            .map(|(id, kind)| {
                let source = SourceMedia { media_id: format!("m-{id}"), kind: *kind, aspect: Some(1.5) };
                ((*id).to_owned(), source)
            })
            .collect()
    }

    fn clips(proposal: &Proposal, kind: &str) -> Vec<Value> {
        proposal.ops.iter().filter(|op| op["clip"]["kind"] == kind).map(|op| op["clip"].clone()).collect()
    }

    fn close(value: &Value, expected: f64) -> bool {
        value.as_f64().is_some_and(|v| (v - expected).abs() < 1e-9)
    }

    #[test]
    fn moments_go_after_what_the_timeline_holds() {
        let timeline = json!({"tracks": [
            {"id": "v1", "kind": "video", "clips": [
                {"timelineIn": 2.0, "sourceIn": 10.0, "sourceOut": 14.0, "speed": 2.0}]},
            {"id": "c1", "kind": "caption", "clips": [{"timelineIn": 0.0, "timelineOut": 1.0}]}
        ]});
        let tracks = tracks_of(&timeline).unwrap();
        assert!(close(&json!(tracks[0].end), 4.0));
        let moments = [
            MomentRange { image_id: "a".into(), start_s: 5.0, end_s: 8.0 },
            MomentRange { image_id: "gone".into(), start_s: 0.0, end_s: 1.0 },
            MomentRange { image_id: "b".into(), start_s: 1.0, end_s: 2.0 },
        ];
        let proposal = from_moments(&moments, &media(&[("a", MediaKind::Video), ("b", MediaKind::Video)]), &tracks);
        let added = clips(&proposal, "media");
        assert_eq!(proposal.clips, 2);
        assert!(close(&added[0]["timelineIn"], 4.0) && close(&added[0]["sourceIn"], 5.0));
        assert!(close(&added[1]["timelineIn"], 7.0) && close(&added[1]["sourceOut"], 2.0));
        assert_eq!(proposal.ops[0]["trackId"], "v1");
        assert_eq!(proposal.warnings.len(), 1);
    }

    #[test]
    fn a_slowed_ramp_moves_where_its_track_ends() {
        // Ten seconds of footage held at half speed by a ramp fill twenty seconds of the timeline.
        let timeline = json!({"tracks": [{"id": "v1", "kind": "video", "clips": [
            {"timelineIn": 1.0, "sourceIn": 0.0, "sourceOut": 10.0, "speed": 1.0,
             "speedKeyframes": [{"time": 0, "speed": 0.5, "ease": "linear"}]}
        ]}]});
        let end = tracks_of(&timeline).unwrap()[0].end;
        assert!(close(&json!(end), 21.0), "{end}");
    }

    #[test]
    fn a_memory_becomes_cards_clips_and_captions() {
        let document: TimelineDocument = serde_json::from_value(json!({
            "version": 1, "preset": "landscape_1080p", "fps": 30,
            "music": {"track_id": "t", "start_s": 0, "gain_db": 0, "fade_in_s": 0, "fade_out_s": 0},
            "title_card": {"title": "Lisbon", "subtitle": "5 days", "duration_s": 3.0},
            "items": [
                {"image_id": "p", "start_s": 3.0, "duration_s": 2.5, "transition": "cut", "transition_s": 0,
                 "motion": {"from": [0, 0, 1, 1], "to": [0.25, 0.25, 0.75, 0.75]}, "chapter_title": "Day one",
                 "chapter_card_s": 1.0, "caption": "Tram"},
                {"image_id": "v", "start_s": 5.0, "duration_s": 4.0, "transition": "dissolve", "transition_s": 0.5,
                 "motion": {"from": [0, 0, 1, 1], "to": [0, 0, 1, 1]}, "chapter_title": null, "caption": null,
                 "clip": {"image_id": "v", "start_s": 71.0, "end_s": 79.0, "with_sound": false}}
            ],
            "end_card": {"lines": ["The end"], "duration_s": 2.0}
        }))
        .unwrap();
        let sources = media(&[("p", MediaKind::Photo), ("v", MediaKind::Video)]);
        let tracks = [TrackState { id: "v1".into(), kind: "video".into(), end: 0.0 }];
        let proposal = from_memory(&document, &sources, &tracks, None);

        let pictures = clips(&proposal, "media");
        assert!(close(&pictures[0]["sourceOut"], 2.0), "cut short where the next shot starts");
        assert_eq!(pictures[0]["keyframes"].as_array().map(Vec::len), Some(2));
        assert!(pictures[0]["keyframes"][1]["transform"]["scale"].as_f64() > Some(1.9));
        assert!(close(&pictures[1]["sourceIn"], 71.0) && close(&pictures[1]["sourceOut"], 75.0));
        assert!(close(&pictures[1]["volume"], 0.0));
        assert_eq!(pictures[1]["transitionIn"]["type"], "dissolve");

        let cards = clips(&proposal, "color");
        assert_eq!(cards.len(), 2);
        assert!(close(&cards[1]["timelineIn"], 9.0) && close(&cards[1]["timelineOut"], 11.0));

        let captions = clips(&proposal, "caption");
        let texts: Vec<_> = captions.iter().filter_map(|c| c["text"].as_str()).collect();
        assert_eq!(texts, ["Lisbon\n5 days", "Day one\nTram", "The end"]);
        assert!(proposal.ops.iter().any(|op| op["op"] == "addTrack" && op["track"]["kind"] == "caption"));
        assert!(proposal.warnings.iter().any(|w| w.contains("music")));
    }

    /// A memory of nine seconds and a two second closing card, its song from the tenth second on.
    fn with_song(end_lines: Option<&[&str]>) -> TimelineDocument {
        let end = end_lines.map(|lines| json!({"lines": lines, "duration_s": 2.0}));
        serde_json::from_value(json!({
            "version": 1,
            "music": {"track_id": "t", "start_s": 10.0, "gain_db": -6.0, "fade_in_s": 1.0, "fade_out_s": 2.0},
            "items": [{"image_id": "p", "start_s": 0.0, "duration_s": 9.0, "transition": "cut", "transition_s": 0}],
            "end_card": end
        }))
        .unwrap()
    }

    fn song(duration_s: f64) -> AddedTrack {
        let track = serde_json::from_value::<crate::op::wire::MusicTrack>(json!(
            {"track_id": "t", "title": "Dawn", "artist": "A. Artist", "licence": "cc_by", "duration_s": duration_s}
        ));
        AddedTrack { media_id: "m-song".into(), track: track.unwrap().into() }
    }

    fn laid(document: &TimelineDocument, song: &AddedTrack) -> Proposal {
        let tracks = [
            TrackState { id: "v1".into(), kind: "video".into(), end: 4.0 },
            TrackState { id: "a1".into(), kind: "audio".into(), end: 1.0 },
        ];
        from_memory(document, &media(&[("p", MediaKind::Photo)]), &tracks, Some(song))
    }

    fn played(proposal: &Proposal) -> (Value, String) {
        let add = proposal.ops.iter().find(|op| op["clip"]["mediaId"] == "m-song").expect("no song clip");
        let track = proposal.ops.iter().find(|op| op["track"]["id"] == add["trackId"]).expect("not on its own track");
        (add["clip"].clone(), track["track"]["name"].as_str().unwrap().to_owned())
    }

    fn lines(proposal: &Proposal) -> String {
        let captions = clips(proposal, "caption");
        captions.iter().filter_map(|c| c["text"].as_str()).collect::<Vec<_>>().join("\n")
    }

    #[test]
    fn a_memorys_song_plays_under_the_film_from_its_place_at_its_level() {
        let proposal = laid(&with_song(Some(&["The end"])), &song(142.0));
        let (clip, track) = played(&proposal);
        assert_eq!(track, "Music", "a track of its own, not the one with sound on it");
        assert!(close(&clip["timelineIn"], 4.0), "{clip}");
        assert!(close(&clip["sourceIn"], 10.0) && close(&clip["sourceOut"], 21.0), "{clip}");
        assert!((clip["volume"].as_f64().unwrap() - 0.501_187).abs() < 1e-5, "{clip}");
        assert!(close(&clip["audioFadeIn"], 1.0) && close(&clip["audioFadeOut"], 2.0), "{clip}");
        assert_eq!(lines(&proposal), "The end\nMusic: Dawn by A. Artist, CC BY");
        assert_eq!(proposal.clips, 1, "the song is not counted as a picture");
        assert!(proposal.warnings.is_empty(), "{:?}", proposal.warnings);
    }

    #[test]
    fn a_song_is_credited_once_on_a_card_made_when_there_is_none() {
        let named = laid(&with_song(Some(&["Dawn, A. Artist (CC BY 4.0)"])), &song(142.0));
        assert_eq!(lines(&named), "Dawn, A. Artist (CC BY 4.0)");

        let proposal = laid(&with_song(None), &song(142.0));
        assert_eq!(lines(&proposal), "Music: Dawn by A. Artist, CC BY");
        let card = &clips(&proposal, "color")[0];
        assert!(close(&card["timelineIn"], 13.0) && close(&card["timelineOut"], 16.0), "{card}");
        assert!(close(&played(&proposal).0["sourceOut"], 22.0), "and the song carries on under it");
    }

    #[test]
    fn a_song_that_is_too_short_says_so() {
        let proposal = laid(&with_song(None), &song(15.0));
        assert!(close(&played(&proposal).0["sourceOut"], 15.0));
        assert!(proposal.warnings.iter().any(|w| w.contains("ends before")), "{:?}", proposal.warnings);
    }

    #[test]
    fn a_shared_frame_uses_one_track_per_cell() {
        let shot = |id: &str, slot: u8| {
            json!({"image_id": id, "start_s": 0.0, "duration_s": 3.0, "transition": "cut", "transition_s": 0,
                   "split": {"slot": slot, "of": 2}})
        };
        let document: TimelineDocument =
            serde_json::from_value(json!({"version": 1, "items": [shot("a", 0), shot("b", 1)]})).unwrap();
        let sources = media(&[("a", MediaKind::Photo), ("b", MediaKind::Photo)]);
        let tracks = [TrackState { id: "v1".into(), kind: "video".into(), end: 0.0 }];
        let proposal = from_memory(&document, &sources, &tracks, None);
        let adds: Vec<_> = proposal.ops.iter().filter(|op| op["op"] == "addClip").collect();
        assert_ne!(adds[0]["trackId"], adds[1]["trackId"]);
        assert!(close(&adds[0]["clip"]["transform"]["x"], -0.25));
        assert!(close(&adds[1]["clip"]["transform"]["x"], 0.25));
    }
}
