//! The terms a voice's model is under. `OpenSpeakers` names each model's licence in a word of its registry
//! (`CC-BY-NC-4.0`, `FISH_AUDIO_RESEARCH`); this says what a person who uses the voice has to know.

use serde::{Deserialize, Serialize};

/// The licence of the model behind a voice.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct VoiceLicence {
    /// Its name, such as `Apache-2.0`.
    pub id: String,
    /// Its text, a web address, when known.
    pub url: Option<String>,
    /// The model may not be used for commercial work.
    pub non_commercial: bool,
    /// A line its publisher asks to be shown.
    pub credit: Option<String>,
}

impl VoiceLicence {
    /// The licence `OpenSpeakers` names; `None` when it names none.
    #[must_use]
    pub fn named(word: &str) -> Option<Self> {
        let words: Vec<&str> =
            word.split(|c: char| c.is_whitespace() || c.is_control()).filter(|w| !w.is_empty()).collect();
        let id: String = words.join(" ").chars().take(80).collect();
        if id.is_empty() {
            return None;
        }
        let plain = id.to_ascii_uppercase().replace(|c: char| !c.is_ascii_alphanumeric(), "-");
        if plain.starts_with("FISH-AUDIO") {
            // The credit is asked for by section IV.a of the licence.
            return Some(Self {
                id: "Fish Audio Research License".into(),
                url: Some("https://huggingface.co/fishaudio/s2-pro/blob/main/LICENSE.md".into()),
                non_commercial: true,
                credit: Some("Built with Fish Audio".into()),
            });
        }
        let non_commercial = plain.split('-').any(|part| matches!(part, "NC" | "NONCOMMERCIAL" | "RESEARCH"))
            || plain.contains("NON-COMMERCIAL");
        let url = match plain.as_str() {
            "APACHE-2-0" => Some("https://www.apache.org/licenses/LICENSE-2.0"),
            "MIT" => Some("https://opensource.org/license/mit"),
            "CC0-1-0" => Some("https://creativecommons.org/publicdomain/zero/1.0/"),
            "CC-BY-4-0" => Some("https://creativecommons.org/licenses/by/4.0/"),
            "CC-BY-NC-4-0" => Some("https://creativecommons.org/licenses/by-nc/4.0/"),
            "CC-BY-NC-SA-4-0" => Some("https://creativecommons.org/licenses/by-nc-sa/4.0/"),
            _ => None,
        };
        Some(Self { id, url: url.map(Into::into), non_commercial, credit: None })
    }
}

#[cfg(test)]
mod tests {
    use super::VoiceLicence;

    #[test]
    fn non_commercial_and_research_licences_are_told_from_the_free_ones() {
        let restricted = |word: &str| VoiceLicence::named(word).unwrap().non_commercial;
        for word in ["CC-BY-NC-4.0", "cc-by-nc-sa-4.0", "FISH_AUDIO_RESEARCH", "Own (non-commercial)", "X Research"] {
            assert!(restricted(word), "{word}");
        }
        for word in ["Apache-2.0", "MIT", "CC0-1.0", "CC-BY-4.0", "Sync-1.0"] {
            assert!(!restricted(word), "{word}");
        }
        assert_eq!(VoiceLicence::named(" \n"), None);
    }
}
