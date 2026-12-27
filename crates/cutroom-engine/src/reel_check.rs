//! A measured check of a finished cut: its cuts against the music's beats, gaps, repeated footage, near copies, words
//! and laughs cut short, source sound that stands out, its length and shots too short to see. It only reports.
//!
//! A check whose facts are missing is `not_done`, never `passed`. The report holds ids and numbers only: no name, word
//! or caption of the footage is in it.

mod checks;
mod cut;
mod ramp;
#[cfg(test)]
mod tests;

use std::collections::HashMap;

use serde::Serialize;
use utoipa::ToSchema;

pub use cut::{Cut, Graphic, MediaItem};

/// What is known about the media of a cut. A media id that is absent from a map is one whose fact is not known.
#[derive(Debug, Default)]
pub struct Known {
    /// The library's stack of near copies; `None` for a file known to be in none.
    pub stacks: HashMap<String, Option<String>>,
    /// The spoken words as source seconds; empty for a file with no speech.
    pub words: HashMap<String, Vec<(f64, f64)>>,
    /// The laughs as source seconds; empty for a file laughter was looked for in and not found.
    pub laughs: HashMap<String, Vec<(f64, f64)>>,
    /// Integrated loudness, LUFS.
    pub loudness: HashMap<String, f64>,
    /// The noise outside speech, LUFS.
    pub noise: HashMap<String, f64>,
}

/// The music of the cut.
#[derive(Debug)]
pub struct Music {
    /// Its media id.
    pub media_id: String,
    /// Its beats in seconds of its file, or why there are none.
    pub beats: Result<Vec<f64>, String>,
}

/// How a check ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    /// Everything was there to look at, and nothing was found.
    Passed,
    /// Something was found.
    Found,
    /// Facts are missing, so nothing can be said (or only about a part).
    NotDone,
}

/// One thing a check found.
#[derive(Clone, Debug, Default, PartialEq, Serialize, ToSchema)]
pub struct Finding {
    /// Where on the timeline, seconds.
    pub at_s: f64,
    /// How much: seconds off the beat, of gap, of repeated footage, of shot or past the target; dB over the neighbours.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub by: Option<f64>,
    /// Which end of the clip cuts a word or a laugh: `start` or `end`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub edge: Option<&'static str>,
    /// The clips concerned.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub clips: Vec<String>,
    /// The media concerned.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub media: Vec<String>,
}

/// One check of a cut.
#[derive(Clone, Debug, Serialize, ToSchema)]
pub struct Check {
    /// `beats`, `gaps`, `repeats`, `near_copies`, `words`, `laughs`, `loud`, `noisy`, `length` or `short_shots`.
    pub name: &'static str,
    /// How it ended.
    pub status: Status,
    /// How many were found; `findings` may hold fewer.
    pub count: usize,
    /// What could not be checked, and why.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    /// What was found, in timeline order.
    pub findings: Vec<Finding>,
}

/// How far a picture cut is from the nearest beat.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, ToSchema)]
pub struct BeatOffset {
    /// The cut, timeline seconds.
    pub at_s: f64,
    /// Seconds after the beat; negative before it.
    pub off_s: f64,
}

/// The check of one cut.
#[derive(Debug, Serialize, ToSchema)]
pub struct ReelReport {
    /// The length of the cut, seconds.
    pub duration_s: f64,
    /// Every check, done or not.
    pub checks: Vec<Check>,
    /// Each picture cut's distance from a beat.
    pub beat_offsets: Vec<BeatOffset>,
}

/// The checks of a report, in its order.
const NAMES: [&str; 10] =
    ["beats", "gaps", "repeats", "near_copies", "words", "laughs", "loud", "noisy", "length", "short_shots"];

impl Cut {
    /// Checks the cut against what is known. `music` is the reason when no music could be told.
    #[must_use]
    pub fn check(&self, known: &Known, music: Result<&Music, &str>, target_s: Option<f64>) -> ReelReport {
        let duration_s = (self.duration() * 100.0).round() / 100.0;
        if duration_s <= 0.0 {
            let checks = NAMES.iter().map(|name| checks::not_done(name, "The timeline is empty.")).collect();
            return ReelReport { duration_s, checks, beat_offsets: Vec::new() };
        }
        let shots = self.shots();
        let (beats, beat_offsets) = checks::beats(self, &shots, music);
        let tune = music.ok().map(|music| music.media_id.as_str());
        let checks = vec![
            beats,
            checks::gaps(self),
            checks::repeats(self),
            checks::near_copies(self, known),
            checks::words(self, known, tune),
            checks::laughs(self, known, tune),
            checks::loud(self, known),
            checks::noisy(self, known),
            checks::length(self, target_s),
            checks::short_shots(self, &shots),
        ];
        ReelReport { duration_s, checks, beat_offsets }
    }
}
