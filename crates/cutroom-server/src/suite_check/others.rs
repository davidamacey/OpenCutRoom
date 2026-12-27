//! Hearth and `OpenSpeakers`, asked with the clients that use them.

use cutroom_core::Secret;
use cutroom_gen::error::GenError;
use cutroom_gen::hearth::{HearthConfig, HearthProvider};
use cutroom_gen::provider::{GenerationProvider, ModelKind};
use cutroom_suite::audio::AbilityState;
use cutroom_suite::voice::{self, OpenSpeakers, SpeakersConfig};

use super::{Found, NOTHING_ANSWERS, refused};

const IMAGE: &str = "image";
const VIDEO: &str = "video";
const SOUND: &str = "sound";
/// What Hearth is used for.
const MADE: [&str; 3] = [IMAGE, VIDEO, SOUND];
const NARRATION: &str = "narration";

pub(super) async fn hearth(url: &str, key: Option<Secret>) -> Found {
    let sent_one = key.is_some();
    let key = key.map(|k| k.expose().to_owned()).unwrap_or_default();
    let provider = match HearthProvider::new(HearthConfig::new(url.to_owned(), key)) {
        Ok(provider) => provider,
        Err(error) => return Found::broken(&MADE, error.to_string()),
    };
    match provider.catalog().await {
        Ok(catalog) => {
            let kind = |name, wanted, what: &str| {
                let mut listed = catalog.models.iter().filter(|m| m.kind == wanted).peekable();
                let why = listed.peek().and_then(|m| m.reason.clone());
                if listed.any(|m| m.available) {
                    AbilityState::ready(name)
                } else if let Some(why) = why {
                    AbilityState::missing(name, format!("No {what} model can be used: {why}."))
                } else {
                    AbilityState::missing(name, format!("The gateway has no {what} model ready. Add one there."))
                }
            };
            let abilities = vec![
                kind(IMAGE, ModelKind::Image, "image"),
                kind(VIDEO, ModelKind::Video, "video"),
                kind(SOUND, ModelKind::Sound, "sound"),
            ];
            let models = catalog.models.iter().filter(|m| m.available).map(|m| m.name.clone()).collect();
            // Music and effects come from a service of their own, which a Hearth may do without.
            Found { abilities, models, optional: vec![SOUND], ..Found::default() }.reached(sent_one.then_some(true))
        }
        Err(GenError::Unauthorized) => Found::broken(&MADE, refused(sent_one)).reached(Some(false)),
        Err(GenError::NotFound(_)) => {
            let message = "Something else answers there. Give the address of the Hearth gateway.";
            Found::broken(&MADE, message).reached(None)
        }
        Err(error) => Found::broken(&MADE, error.to_string()),
    }
}

pub(super) async fn openspeakers(url: &str, key: Option<Secret>) -> Found {
    let sent_one = key.is_some();
    let key = key.and_then(|k| voice::Secret::new(k.expose().to_owned()));
    let client = match OpenSpeakers::new(SpeakersConfig { url: url.to_owned(), key }) {
        Ok(client) => client,
        Err(error) => return Found::broken(&[NARRATION], error.to_string()),
    };
    match client.models_status().await {
        Ok(status) if matches!(status.as_u16(), 401 | 403) => {
            return Found::broken(&[NARRATION], refused(sent_one)).reached(Some(false));
        }
        Ok(status) if !status.is_success() => {
            let message = format!("It answered {}, so it is not OpenSpeakers. Correct the address.", status.as_u16());
            return Found::broken(&[NARRATION], message).reached(None);
        }
        Ok(_) => {}
        Err(_) => return Found::broken(&[NARRATION], NOTHING_ANSWERS),
    }
    match client.voices().await {
        Ok(voices) => {
            let narration = if voices.is_empty() {
                AbilityState::missing(NARRATION, "It has no voice ready. Start a speech model there.")
            } else {
                AbilityState::ready(NARRATION)
            };
            let models = voices.iter().map(|voice| voice.name.clone()).collect();
            Found { abilities: vec![narration], models, ..Found::default() }.reached(sent_one.then_some(true))
        }
        Err(error) => Found::broken(&[NARRATION], error.to_string()).reached(None),
    }
}
