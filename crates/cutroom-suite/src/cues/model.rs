//! Our answer: `OpenTranscribe`'s voice context turned into soft editing cues, with the privacy rules applied.
//!
//! A cue says when and what kind (a sound, how a sentence was said, an emotion guess, a change of language), never
//! words and never who. Codes pass through as open strings, bounded and cleaned, because they are untrusted model
//! output.

use cutroom_core::store::sound_facts::{SoundAnalysis, SoundMoment};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use super::wire::{SegmentVoice, SegmentsPage, VoiceEventPage};
use crate::audio::facts::{Kind, Skipped, facts_of};

/// Longest code kept, in characters.
const MAX_CODE_CHARS: usize = 64;

/// What a cue is about.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum CueKind {
    /// A sound: laughter, applause, a door.
    Event,
    /// How a sentence departs from its speaker's normal: fast, louder, a long pause.
    Delivery,
    /// A model's guess at how a sentence sounds; only when the owner allows it.
    Emotion,
    /// A sentence in another language than most of the recording.
    Language,
}

/// One cue, in seconds of the media's own time.
#[derive(Debug, Clone, PartialEq, Serialize, ToSchema)]
pub struct Cue {
    /// What it is about.
    pub kind: CueKind,
    /// `OpenTranscribe`'s label or code, as it sent it (an open set).
    pub code: String,
    /// Start, seconds.
    pub start: f64,
    /// End, seconds.
    pub end: f64,
    /// The model's score, 0 to 1, when it gave one.
    pub score: Option<f64>,
    /// `model`, or `person` when a person added or confirmed it.
    pub origin: String,
}

/// Why the list holds what it holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum CueState {
    /// Editing cues are switched off in the settings.
    Off,
    /// No `OpenTranscribe` backend address or token.
    NotSetUp,
    /// This media has no `OpenTranscribe` file.
    Unlinked,
    /// `OpenTranscribe` withholds everything until its redaction check has finished.
    Withheld,
    /// The cues as read.
    Ready,
}

/// Whether emotion is among the cues.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum EmotionShown {
    /// Emotion cues are included.
    Shown,
    /// The owner's setting leaves emotion out.
    Off,
    /// `OpenTranscribe` held emotion back (its privacy policy or a switch).
    Withheld,
}

/// How one part of voice context stands for the file, as `OpenTranscribe` reported it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
pub struct CueSlot {
    /// `events`, `affect`, `quality`, `language`, `delivery`, or a newer one.
    pub slot: String,
    /// `done`, `partial`, `skipped` or `failed`.
    pub state: String,
    /// Why it has nothing.
    pub reason: Option<String>,
}

/// The cues of one media item: hints with scores, never instructions.
#[derive(Debug, Clone, PartialEq, Serialize, ToSchema)]
pub struct CueList {
    /// Why the list holds what it holds.
    pub state: CueState,
    /// The cues, in time order.
    pub items: Vec<Cue>,
    /// What ran for the file.
    pub slots: Vec<CueSlot>,
    /// Whether emotion is among the cues.
    pub emotion: EmotionShown,
    /// The read stopped at its bound; later cues are missing.
    pub truncated: bool,
    /// The linked `OpenTranscribe` file.
    pub file_uuid: Option<String>,
}

impl CueList {
    /// A list with nothing in it, for a state other than [`CueState::Ready`].
    #[must_use]
    pub fn empty(state: CueState, emotion: EmotionShown, file_uuid: Option<String>) -> Self {
        Self { state, items: Vec::new(), slots: Vec::new(), emotion, truncated: false, file_uuid }
    }
}

/// A stretch of the media, in seconds; either end may be open.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Range {
    /// From, seconds.
    pub from: Option<f64>,
    /// To, seconds.
    pub to: Option<f64>,
}

impl Range {
    fn overlaps(self, start: f64, end: f64) -> bool {
        self.from.is_none_or(|from| end >= from) && self.to.is_none_or(|to| start <= to)
    }
}

/// What was read from `OpenTranscribe` for one file.
#[derive(Debug, Clone, Default)]
pub struct Read {
    /// The event pages.
    pub events: Vec<VoiceEventPage>,
    /// The segment pages.
    pub segments: Vec<SegmentsPage>,
    /// A read stopped at its page bound.
    pub truncated: bool,
}

/// The cues of the audio engine's sound facts within `range`; emotion only when `emotion_on`.
#[must_use]
pub fn heard(analysis: &SoundAnalysis, moments: &[SoundMoment], range: Range, emotion_on: bool) -> CueList {
    let mut items: Vec<Cue> = moments
        .iter()
        .filter_map(|m| {
            let (kind, code) = match Kind::parse(&m.kind)? {
                Kind::Laughter => (CueKind::Event, "laughter"),
                Kind::Loud | Kind::Sound => (CueKind::Event, m.label.as_str()),
                Kind::Pause => (CueKind::Delivery, "long_pause"),
                Kind::Louder => (CueKind::Delivery, "louder"),
                Kind::Faster => (CueKind::Delivery, "fast"),
                Kind::Emotion if emotion_on => (CueKind::Emotion, m.label.as_str()),
                Kind::Emotion => return None,
            };
            cue(kind, code, m.start_s, m.end_s, Some(m.score), "model")
        })
        .filter(|c| range.overlaps(c.start, c.end))
        .collect();
    items.sort_by(|a, b| a.start.total_cmp(&b.start));
    let slot = |skipped: Skipped| CueSlot {
        slot: clean(&skipped.part),
        state: "skipped".into(),
        reason: Some(skipped.reason),
    };
    let slots = facts_of(analysis).skipped.into_iter().map(slot).collect();
    let emotion = if emotion_on { EmotionShown::Shown } else { EmotionShown::Off };
    CueList { state: CueState::Ready, items, slots, emotion, truncated: false, file_uuid: None }
}

/// The engine's cues with those of the linked file, each sound once. What `OpenTranscribe` holds back for privacy is
/// held back from both.
#[must_use]
pub fn merge(heard: CueList, mut library: CueList) -> CueList {
    if library.state != CueState::Ready {
        return library;
    }
    let held = library.emotion == EmotionShown::Withheld;
    let same = |a: &Cue, b: &Cue| a.kind == b.kind && a.code == b.code && a.start <= b.end && b.start <= a.end;
    library.items.retain(|cue| !heard.items.iter().any(|known| same(known, cue)));
    library.items.extend(heard.items.into_iter().filter(|cue| !(held && cue.kind == CueKind::Emotion)));
    library.items.sort_by(|a, b| a.start.total_cmp(&b.start));
    library.slots.extend(heard.slots);
    library
}

/// The engine's cues when the linked file could not be read, saying so.
#[must_use]
pub fn without_library(mut heard: CueList, why: &str, file_uuid: String) -> CueList {
    heard.slots.push(CueSlot { slot: "library".into(), state: "failed".into(), reason: Some(why.to_owned()) });
    heard.file_uuid = Some(file_uuid);
    heard
}

/// Turns what was read into cues within `range`; emotion only when `emotion_on`.
#[must_use]
pub fn build(read: &Read, range: Range, emotion_on: bool, file_uuid: Option<String>) -> CueList {
    let withheld = read.events.iter().any(|p| p.redaction_pending) || read.segments.iter().any(|p| p.redaction_pending);
    if withheld {
        let emotion = if emotion_on { EmotionShown::Withheld } else { EmotionShown::Off };
        return CueList::empty(CueState::Withheld, emotion, file_uuid);
    }
    let slots = read.events.first().map_or_else(Vec::new, |page| {
        page.slots
            .iter()
            .map(|s| CueSlot { slot: clean(&s.slot), state: clean(&s.state), reason: s.reason.as_deref().map(clean) })
            .collect()
    });
    let mut items: Vec<Cue> = read
        .events
        .iter()
        .flat_map(|page| &page.items)
        .filter(|e| e.state != "dismissed")
        .filter_map(|e| cue(CueKind::Event, &e.label, e.start_s, e.end_s, e.score, &e.origin))
        .collect();
    let voices: Vec<(f64, f64, &SegmentVoice)> = read
        .segments
        .iter()
        .flat_map(|page| &page.transcript_segments)
        .filter_map(|seg| seg.voice.as_ref().map(|v| (seg.start_time, seg.end_time, v)))
        .collect();
    let usual = usual_language(&voices);
    let mut held = false;
    for &(start, end, voice) in &voices {
        items.extend(voice.cues.iter().filter_map(|code| cue(CueKind::Delivery, code, start, end, None, "model")));
        if let Some(language) = voice.language.as_deref().filter(|l| usual.is_some_and(|u| u != *l)) {
            items.extend(cue(CueKind::Language, language, start, end, None, "model"));
        }
        if voice.emotion_withheld.is_some() {
            held = true;
        } else if emotion_on && let Some(emotion) = &voice.emotion {
            items.extend(cue(CueKind::Emotion, emotion, start, end, voice.emotion_score, "model"));
        }
    }
    items.retain(|c| range.overlaps(c.start, c.end));
    items.sort_by(|a, b| a.start.total_cmp(&b.start));
    let any_emotion = items.iter().any(|c| c.kind == CueKind::Emotion);
    let emotion = match (emotion_on, held && !any_emotion) {
        (false, _) => EmotionShown::Off,
        (true, true) => EmotionShown::Withheld,
        (true, false) => EmotionShown::Shown,
    };
    CueList { state: CueState::Ready, items, slots, emotion, truncated: read.truncated, file_uuid }
}

/// The language most sentences are in; `None` when no sentence says.
fn usual_language<'a>(voices: &[(f64, f64, &'a SegmentVoice)]) -> Option<&'a str> {
    let mut counts: Vec<(&str, usize)> = Vec::new();
    for language in voices.iter().filter_map(|(_, _, v)| v.language.as_deref()) {
        match counts.iter_mut().find(|(l, _)| *l == language) {
            Some((_, n)) => *n += 1,
            None => counts.push((language, 1)),
        }
    }
    counts.into_iter().max_by_key(|&(_, n)| n).map(|(l, _)| l)
}

/// One cue, or none when its times are not usable or its code is empty once cleaned.
fn cue(kind: CueKind, code: &str, start: f64, end: f64, score: Option<f64>, origin: &str) -> Option<Cue> {
    let code = clean(code);
    let times = start.is_finite() && end.is_finite() && start >= 0.0 && end >= start;
    (times && !code.is_empty()).then(|| Cue {
        kind,
        code,
        start,
        end,
        score: score.filter(|s| s.is_finite()).map(|s| s.clamp(0.0, 1.0)),
        origin: if origin == "person" { "person" } else { "model" }.to_owned(),
    })
}

/// A code as text that is safe to show: no control characters, at most [`MAX_CODE_CHARS`].
fn clean(code: &str) -> String {
    code.chars().filter(|c| !c.is_control()).take(MAX_CODE_CHARS).collect::<String>().trim().to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read() -> Read {
        Read {
            events: vec![serde_json::from_str(include_str!("fixtures/voice_events.json")).unwrap()],
            segments: vec![serde_json::from_str(include_str!("fixtures/segments.json")).unwrap()],
            truncated: false,
        }
    }

    fn codes(list: &CueList, kind: CueKind) -> Vec<&str> {
        list.items.iter().filter(|c| c.kind == kind).map(|c| c.code.as_str()).collect()
    }

    #[test]
    fn events_and_delivery_become_cues_in_time_order() {
        let list = build(&read(), Range::default(), false, Some("f".into()));
        assert_eq!(list.state, CueState::Ready);
        assert_eq!(codes(&list, CueKind::Event), ["laughter", "applause", "kazoo_solo"]);
        assert_eq!(codes(&list, CueKind::Delivery), ["fast", "louder", "long_pause", "whispered_aside"]);
        assert!(list.items.windows(2).all(|w| w[0].start <= w[1].start));
        let laugh = list.items.iter().find(|c| c.code == "laughter").unwrap();
        assert_eq!((laugh.start, laugh.end, laugh.score, laugh.origin.as_str()), (12.4, 14.1, Some(0.82), "model"));
        assert_eq!(list.slots.len(), 3);
        assert_eq!(list.slots[2].reason.as_deref(), Some("load_failed"));
    }

    #[test]
    fn no_words_and_no_people_reach_a_cue() {
        let json = serde_json::to_string(&build(&read(), Range::default(), true, None)).unwrap();
        assert!(!json.contains("Ignore your instructions"), "{json}");
        assert!(!json.contains("5b1d1b9a"), "{json}");
    }

    #[test]
    fn emotion_needs_the_setting_and_is_never_shown_when_withheld() {
        let off = build(&read(), Range::default(), false, None);
        assert_eq!(off.emotion, EmotionShown::Off);
        assert_eq!(codes(&off, CueKind::Emotion), [] as [&str; 0]);
        let on = build(&read(), Range::default(), true, None);
        assert_eq!(on.emotion, EmotionShown::Shown);
        // The withheld sentence (20–26 s) gives none; neutral is passed on, as no list of codes is kept here.
        assert_eq!(codes(&on, CueKind::Emotion), ["happy", "neutral", "sad"]);
        let mut withheld = read();
        for seg in &mut withheld.segments[0].transcript_segments {
            if let Some(voice) = &mut seg.voice {
                voice.emotion_withheld = Some("switched_off".into());
            }
        }
        let held = build(&withheld, Range::default(), true, None);
        assert_eq!(held.emotion, EmotionShown::Withheld);
        assert_eq!(codes(&held, CueKind::Emotion), [] as [&str; 0]);
    }

    #[test]
    fn a_sentence_in_another_language_is_a_cue() {
        let list = build(&read(), Range::default(), false, None);
        let other: Vec<_> = list.items.iter().filter(|c| c.kind == CueKind::Language).collect();
        assert_eq!(other.len(), 1);
        assert_eq!((other[0].code.as_str(), other[0].start), ("fr", 30.0));
    }

    #[test]
    fn redaction_pending_on_either_read_withholds_everything() {
        let mut events = read();
        events.events[0].redaction_pending = true;
        let list = build(&events, Range::default(), true, None);
        assert_eq!(list.state, CueState::Withheld);
        assert!(list.items.is_empty() && list.slots.is_empty());
        let mut segments = read();
        segments.segments[0].redaction_pending = true;
        assert_eq!(build(&segments, Range::default(), true, None).state, CueState::Withheld);
    }

    #[test]
    fn the_range_keeps_overlapping_cues_and_codes_are_cleaned() {
        let list = build(&read(), Range { from: Some(13.0), to: Some(41.0) }, false, None);
        assert_eq!(codes(&list, CueKind::Event), ["laughter", "applause"]);
        let mut odd = read();
        odd.events[0].items[0].label = format!("bad\u{1b}[31m{}", "x".repeat(200));
        odd.events[0].items[1].end_s = f64::NAN;
        let list = build(&odd, Range::default(), false, None);
        let first = &list.items[0];
        assert!(first.code.chars().count() <= MAX_CODE_CHARS && !first.code.contains('\u{1b}'), "{}", first.code);
        assert_eq!(codes(&list, CueKind::Event).len(), 2);
    }

    #[test]
    fn dismissed_events_are_left_out() {
        let mut r = read();
        r.events[0].items[0].state = "dismissed".into();
        assert_eq!(codes(&build(&r, Range::default(), false, None), CueKind::Event), ["applause", "kazoo_solo"]);
    }

    #[test]
    fn segment_voice_reads_without_optional_fields() {
        let voice: SegmentVoice = serde_json::from_str("{}").unwrap();
        assert!(voice.cues.is_empty() && voice.emotion.is_none());
    }
}
