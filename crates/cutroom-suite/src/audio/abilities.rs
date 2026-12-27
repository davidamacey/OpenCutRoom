//! What the app uses the engine for, and why an engine does not offer one of them.

use std::collections::{HashMap, HashSet};

use super::proto::CapacityResponse;

/// Something the app uses the engine for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ability {
    /// Transcription with word times.
    Words,
    /// Word times measured again on the sound (English).
    WordTimes,
    /// Who speaks when.
    Speakers,
    /// Noise removal.
    Clean,
    /// One sound pulled out of the rest.
    Separate,
    /// Loudness and peaks.
    Loudness,
    /// Sounds such as laughter and applause.
    Events,
    /// How noisy a recording is.
    Noise,
    /// Pace and pauses of the speech.
    Delivery,
    /// Where a described sound is.
    SoundSpans,
    /// The emotion of a voice.
    Emotion,
}

impl Ability {
    /// Every ability, in the order they are shown.
    pub const ALL: [Self; 11] = [
        Self::Words,
        Self::WordTimes,
        Self::Speakers,
        Self::Clean,
        Self::Separate,
        Self::Loudness,
        Self::Events,
        Self::Noise,
        Self::Delivery,
        Self::SoundSpans,
        Self::Emotion,
    ];

    /// The stable name of the ability here; the contract's feature; the engine's own capability name
    /// (`CapabilityStatus.name`); and what it is, in a sentence.
    const fn row(self) -> (&'static str, &'static str, &'static str, &'static str) {
        match self {
            Self::Words => ("words", "jobs.asr", "transcription", "transcription"),
            Self::WordTimes => ("word_times", "jobs.align", "word_align", "word timing"),
            Self::Speakers => ("speakers", "jobs.diarize", "speakers", "speaker recognition"),
            Self::Clean => ("clean", "media.denoise", "noise_removal", "noise removal"),
            Self::Separate => ("separate", "media.separate", "separation", "sound separation"),
            Self::Loudness => ("loudness", "media.loudness", "volume", "loudness measurement"),
            Self::Events => ("events", "jobs.analysis.events", "events", "sound events"),
            Self::Noise => ("noise", "jobs.analysis.noise", "noise_level", "noise measurement"),
            Self::Delivery => ("delivery", "jobs.analysis.delivery", "delivery", "speech pace"),
            Self::SoundSpans => {
                ("sound_spans", "jobs.analysis.sound_spans", "sound_spans", "finding a described sound")
            }
            Self::Emotion => ("emotion", "jobs.analysis.affect", "emotion", "the emotion of a voice"),
        }
    }

    /// Its stable name, such as `words`.
    #[must_use]
    pub const fn name(self) -> &'static str {
        self.row().0
    }

    /// The contract's name of the feature it needs.
    #[must_use]
    pub const fn feature(self) -> &'static str {
        self.row().1
    }
}

/// What one engine offers, as it said when it was connected to.
#[derive(Debug, Default)]
pub(super) struct Offers {
    features: HashSet<String>,
    /// Why a capability is not on, by the engine's name for it.
    reasons: HashMap<String, String>,
    pub(super) version: Option<String>,
}

impl Offers {
    pub(super) fn from_capacity(capacity: CapacityResponse) -> Self {
        let off = capacity.capabilities.into_iter().filter(|c| c.state != "on");
        Self {
            features: capacity.features.into_iter().collect(),
            reasons: off.map(|c| (c.name, if c.state == "off" { c.reason } else { "after_restart".into() })).collect(),
            version: Some(capacity.engine_version).filter(|v| !v.is_empty()),
        }
    }

    /// An engine that says only its features.
    pub(super) fn from_features(features: Vec<String>, version: Option<String>) -> Self {
        Self { features: features.into_iter().collect(), reasons: HashMap::new(), version }
    }

    pub(super) fn lists(&self, feature: &str) -> bool {
        self.features.contains(feature)
    }

    /// Why `ability` is not offered; `None` when it is.
    pub(super) fn missing(&self, ability: Ability) -> Option<String> {
        if self.lists(ability.feature()) {
            return None;
        }
        let (_, _, capability, what) = ability.row();
        let because = match self.reasons.get(capability).map(String::as_str) {
            Some("not_installed") => "its model is not installed.",
            Some("not_in_stack") => "it was set up without it.",
            Some("licence") => "the licence of its model is not accepted yet.",
            Some("paused") => "it is switched off there.",
            Some("live_open") => "a live session is using the graphics card.",
            Some("does_not_fit") => "its model does not fit on the graphics card.",
            Some("no_room" | "busy") => "there is no free memory for its model now.",
            Some("load_failed") => "its model could not be loaded.",
            Some("after_restart") => "it starts after the engine is restarted.",
            _ => return Some(format!("This audio engine does not offer {what}.")),
        };
        Some(format!("This audio engine does not offer {what}: {because}"))
    }
}
