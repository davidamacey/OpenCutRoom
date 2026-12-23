//! Editing cues from `OpenTranscribe`'s voice context (plan `docs/design/04_editing_cues_plan.md`): sound events,
//! delivery, emotion and language, read live from the `OpenTranscribe` backend and given to the editor and the
//! assistant as hints with scores, never as instructions.

pub mod client;
mod error;
pub mod model;
pub mod routes;
#[cfg(test)]
mod tests;
pub mod wire;

pub use client::TranscribeBackend;
pub use error::CueError;
pub use model::{Cue, CueKind, CueList, CueSlot, CueState, EmotionShown, Range};
pub use routes::{CueLink, CueSettings, CuesState, cues_for, router};
