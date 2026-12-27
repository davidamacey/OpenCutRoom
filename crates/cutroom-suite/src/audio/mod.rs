//! The `OpenTranscribe` engine, as every audio feature uses it.

pub mod proto;
mod state;
#[cfg(test)]
mod tests;

pub use state::{AbilityState, ServiceState};

/// Every ability of the engine the app uses, in the order it is shown.
pub const ABILITIES: [&str; 11] = [
    "words",
    "word_times",
    "speakers",
    "clean",
    "separate",
    "loudness",
    "events",
    "noise",
    "delivery",
    "sound_spans",
    "emotion",
];

/// What the engine can do now. Not looked at yet.
#[must_use]
pub fn check() -> ServiceState {
    ServiceState::unknown(ABILITIES, "Not checked.")
}
