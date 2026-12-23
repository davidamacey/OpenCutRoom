//! What the `OpenTranscribe` backend sends, mirrored by hand from its schemas on `next/audio-engine`
//! (`backend/app/schemas/voice_context.py`, `backend/app/schemas/transcript.py`): only the fields cues read.
//!
//! Labels, cue codes, emotion codes, slots, states and reasons are open strings. `OpenTranscribe` publishes them as
//! enums but checks only requests, so a newer model may send a name no list here would know.

use serde::Deserialize;

/// One sound in a recording (`VoiceEvent`).
#[derive(Debug, Clone, Deserialize)]
pub struct VoiceEvent {
    /// The sound, for example `laughter`.
    pub label: String,
    /// Start, in seconds of the file.
    pub start_s: f64,
    /// End, in seconds of the file.
    pub end_s: f64,
    /// `model` or `person`.
    pub origin: String,
    /// `shown`, `confirmed` or `dismissed`.
    pub state: String,
    /// The model's score, 0 to 1.
    #[serde(default)]
    pub score: Option<f64>,
}

/// How one part of voice context stands for a file (`VoiceSlotStatus`).
#[derive(Debug, Clone, Deserialize)]
pub struct VoiceSlotStatus {
    /// `events`, `affect`, `quality`, `language` or `delivery`.
    pub slot: String,
    /// `done`, `partial`, `skipped` or `failed`.
    pub state: String,
    /// Why it has nothing, for `skipped` and `failed`.
    #[serde(default)]
    pub reason: Option<String>,
}

/// One page of a file's sound events (`VoiceEventPage`).
#[derive(Debug, Clone, Default, Deserialize)]
pub struct VoiceEventPage {
    /// This page's events, in time order.
    #[serde(default)]
    pub items: Vec<VoiceEvent>,
    /// Send back as `cursor`; `None` on the last page.
    #[serde(default)]
    pub next_cursor: Option<String>,
    /// What ran for the file.
    #[serde(default)]
    pub slots: Vec<VoiceSlotStatus>,
    /// Everything is withheld until redaction has finished.
    #[serde(default)]
    pub redaction_pending: bool,
}

/// How one transcript segment was said (`SegmentVoice`). `None` is "not measured", never zero.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct SegmentVoice {
    /// How the segment departs from its speaker's normal (`fast`, `long_pause`, ...).
    #[serde(default)]
    pub cues: Vec<String>,
    /// The segment's language.
    #[serde(default)]
    pub language: Option<String>,
    /// The emotion code, when shown.
    #[serde(default)]
    pub emotion: Option<String>,
    /// Its score.
    #[serde(default)]
    pub emotion_score: Option<f64>,
    /// Why the emotion is empty: `privacy` or `switched_off`.
    #[serde(default)]
    pub emotion_withheld: Option<String>,
}

/// One transcript segment with its voice (`TranscriptSegmentWithWords`); its text is never read.
#[derive(Debug, Clone, Deserialize)]
pub struct Segment {
    /// Start, in seconds of the file.
    pub start_time: f64,
    /// End, in seconds of the file.
    pub end_time: f64,
    /// How it was said; null when not measured or switched off.
    #[serde(default)]
    pub voice: Option<SegmentVoice>,
}

/// One page of segments (`TranscriptSegmentsPage`).
#[derive(Debug, Clone, Default, Deserialize)]
pub struct SegmentsPage {
    /// This page's segments.
    #[serde(default)]
    pub transcript_segments: Vec<Segment>,
    /// Send back as `segment_cursor`; `None` on the last page.
    #[serde(default)]
    pub next_segment_cursor: Option<String>,
    /// The transcript is withheld until redaction has finished.
    #[serde(default)]
    pub redaction_pending: bool,
}
