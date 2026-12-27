//! What each suite service can do now: the answer of `GET /api/status`, of a settings card's Test button and of
//! `cutroom services` (`./opencutroom.sh health`), all from one check.
//!
//! A service is **ready** (all it is needed for works), **partly** ready (something is missing, with the reason) or
//! **off**. Each comes with one sentence that says what to do. A check reads only, takes at most [`DEADLINE`], and
//! [`Cache`] keeps its answer for a minute, so a service that returns is picked up without a restart.
//!
//! - `OpenProcessor`: `GET /curation/auth/session`, which says the key's scopes.
//! - Hearth: `GET /v1/hearth/status`.
//! - `OpenTranscribe` engine: what it lists over gRPC, its HTTP secret check and the shared folder.
//! - `OpenSpeakers`: `GET /api/models`, then its voices. It has no keys of its own; one is sent for a proxy in front.

mod cache;
mod engine;
mod openprocessor;
mod others;
#[cfg(test)]
mod tests;

use std::fmt::Write as _;
use std::time::Duration;

use cutroom_core::net::Clients;
use cutroom_core::{Settings, SuiteConnection, SuiteService};
use cutroom_suite::audio::AbilityState;
use serde::Serialize;

pub use cache::Cache;

/// Longest a check takes, so no page waits longer for it.
const DEADLINE: Duration = Duration::from_secs(5);

/// The services, in the order they are shown.
pub const SERVICES: [SuiteService; 4] =
    [SuiteService::Openprocessor, SuiteService::Transcribe, SuiteService::Hearth, SuiteService::Openspeakers];

/// How much of a service works.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, utoipa::ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum Readiness {
    /// Everything it is needed for.
    Ready,
    /// Some of it; each missing ability says why.
    Partly,
    /// Nothing.
    Off,
}

/// One thing a service is used for, as the page and the report show it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, utoipa::ToSchema)]
pub struct Ability {
    /// Its id (`words`, `library`, `narration`, ...).
    pub name: String,
    /// Its name on screen.
    pub label: String,
    /// It works now.
    pub ready: bool,
    /// Why it does not.
    pub reason: Option<String>,
}

impl From<AbilityState> for Ability {
    fn from(state: AbilityState) -> Self {
        let label = label(state.name).to_owned();
        Self { name: state.name.to_owned(), label, ready: state.ready, reason: state.reason }
    }
}

/// The name an ability has on screen.
fn label(name: &str) -> &str {
    match name {
        "library" => "Library",
        "people" => "People and memories",
        "films" => "Finished films into the library",
        "write" => "Writing to the library",
        "image" => "Pictures",
        "video" => "Video clips",
        "sound" => "Music and sound effects",
        "narration" => "Narration",
        "words" => "Words",
        "word_times" => "Word times",
        "speakers" => "Speakers",
        "clean" => "Noise removal",
        "separate" => "Voice and music separation",
        "loudness" => "Loudness",
        "events" => "Sound events",
        "noise" => "Noise level",
        "delivery" => "Pace and pauses",
        "sound_spans" => "Stretches of sound",
        "emotion" => "Emotion",
        other => other,
    }
}

/// The folder sound goes through to the audio engine.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, utoipa::ToSchema)]
pub struct SharedFolder {
    /// This app can write into it.
    pub writable_here: bool,
    /// The engine read a file written into it; `None` when that could not be tried.
    pub readable_there: Option<bool>,
    /// How it is, in a sentence.
    pub message: String,
}

/// One suite service as a check found it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, utoipa::ToSchema)]
pub struct ServiceStatus {
    /// An address is set.
    pub configured: bool,
    /// How much of it works.
    pub state: Readiness,
    /// That in the words the page shows.
    pub state_label: String,
    /// One sentence: what is so, and what to do about it.
    pub message: String,
    /// The address checked.
    pub address: Option<String>,
    /// Something answered there.
    pub reached: bool,
    /// Whether it took the key; `None` when that is not known.
    pub key_accepted: Option<bool>,
    /// Its version, when it says one.
    pub version: Option<String>,
    /// What the key may do (`OpenProcessor`).
    pub scopes: Vec<String>,
    /// Every ability the app uses, ready or missing with the reason.
    pub abilities: Vec<Ability>,
    /// The models it has installed, where it says.
    pub models: Vec<String>,
    /// The folder shared with it (audio engine only).
    pub shared_folder: Option<SharedFolder>,
}

/// What a service's own check found; [`finish`] turns it into a [`ServiceStatus`].
#[derive(Debug, Default)]
struct Found {
    reached: bool,
    key_accepted: Option<bool>,
    version: Option<String>,
    scopes: Vec<String>,
    abilities: Vec<AbilityState>,
    models: Vec<String>,
    shared_folder: Option<SharedFolder>,
    /// Why nothing works, when the service as a whole is the reason.
    problem: Option<String>,
    /// Abilities that may be missing without the service counting as partly ready.
    optional: Vec<&'static str>,
}

impl Found {
    /// The service as a whole does not work, so none of its `abilities` does.
    fn broken(abilities: &[&'static str], problem: impl Into<String>) -> Self {
        let problem = problem.into();
        let abilities = abilities.iter().map(|name| AbilityState::missing(name, problem.clone())).collect();
        Self { abilities, problem: Some(problem), ..Self::default() }
    }

    fn reached(mut self, key_accepted: Option<bool>) -> Self {
        self.reached = true;
        self.key_accepted = key_accepted;
        self
    }
}

/// The sentence for a key that was not accepted.
fn refused(sent_one: bool) -> &'static str {
    if sent_one {
        "It did not accept the key. Make a new key there and save it here."
    } else {
        "It wants a key. Add one here, or run ./setup-opencutroom.sh."
    }
}

const NOTHING_ANSWERS: &str = "Nothing answers at that address. Start the service, or correct the address.";
const TOO_SLOW: &str = "It did not answer in time. Check that the service is running.";

/// `saved` and `url` are one address. A secret that is not typed goes only to the address it belongs to.
fn same_address(saved: Option<&str>, url: &str) -> bool {
    saved.is_some_and(|saved| saved.trim().trim_end_matches('/') == url.trim().trim_end_matches('/'))
}

fn finish(url: String, found: Found) -> ServiceStatus {
    let required = |ability: &&AbilityState| !found.optional.contains(&ability.name);
    let missing = found.abilities.iter().filter(required).find(|ability| !ability.ready);
    let any_ready = found.abilities.iter().any(|ability| ability.ready);
    let (state, message) = match (&found.problem, any_ready, missing) {
        (Some(problem), ..) => (Readiness::Off, problem.clone()),
        (None, true, None) => (Readiness::Ready, "Ready.".to_owned()),
        (None, any_ready, missing) => {
            let why = missing.or_else(|| found.abilities.iter().find(|ability| !ability.ready));
            let why = why.and_then(|ability| ability.reason.as_deref()).unwrap_or("It offers nothing this app uses.");
            if any_ready {
                (Readiness::Partly, format!("Partly ready. {why}"))
            } else {
                (Readiness::Off, why.to_owned())
            }
        }
    };
    ServiceStatus {
        configured: true,
        state,
        state_label: state_label(state).to_owned(),
        message,
        address: Some(url),
        reached: found.reached,
        key_accepted: found.key_accepted,
        version: found.version,
        scopes: found.scopes,
        abilities: found.abilities.into_iter().map(Ability::from).collect(),
        models: found.models,
        shared_folder: found.shared_folder,
    }
}

fn state_label(state: Readiness) -> &'static str {
    match state {
        Readiness::Ready => "Ready",
        Readiness::Partly => "Partly ready",
        Readiness::Off => "Off",
    }
}

fn not_set_up() -> ServiceStatus {
    ServiceStatus {
        configured: false,
        state: Readiness::Off,
        state_label: "Not set up".into(),
        message: "Not set up. Give its address here, or run ./setup-opencutroom.sh.".into(),
        address: None,
        reached: false,
        key_accepted: None,
        version: None,
        scopes: Vec::new(),
        abilities: Vec::new(),
        models: Vec::new(),
        shared_folder: None,
    }
}

/// Checks `service` over `connection`. `settings` gives what is not typed on the card: the second key, the engine's
/// client and the shared folder. They are used only for the address they are saved with.
pub async fn check(
    http: &Clients,
    settings: &Settings,
    service: SuiteService,
    connection: SuiteConnection,
) -> ServiceStatus {
    let Some(url) = connection.url.clone() else { return not_set_up() };
    let probe = async {
        match service {
            SuiteService::Openprocessor => openprocessor::probe(settings, &url, connection.key).await,
            SuiteService::Hearth => others::hearth(&url, connection.key).await,
            SuiteService::Transcribe => engine::probe(http, settings, &url, connection.key).await,
            SuiteService::Openspeakers => others::openspeakers(&url, connection.key).await,
        }
    };
    let found = tokio::time::timeout(DEADLINE, probe).await.unwrap_or_else(|_| Found::broken(&[], TOO_SLOW));
    finish(url, found)
}

/// [`check`] with what is saved.
pub async fn check_saved(http: &Clients, settings: &Settings, service: SuiteService) -> ServiceStatus {
    // Without typed values the connection is the saved one, which cannot be refused.
    match settings.connection(service, None, None) {
        Ok(connection) => check(http, settings, service, connection).await,
        Err(error) => ServiceStatus {
            configured: true,
            state_label: state_label(Readiness::Off).to_owned(),
            message: error.to_string(),
            ..not_set_up()
        },
    }
}

/// The name a service has in the report.
fn name(service: SuiteService) -> &'static str {
    match service {
        SuiteService::Openprocessor => "OpenProcessor (photo and video library)",
        SuiteService::Transcribe => "OpenTranscribe engine (sound)",
        SuiteService::Hearth => "Hearth (generation)",
        SuiteService::Openspeakers => "OpenSpeakers (narration)",
    }
}

/// A service as lines of text for a terminal: its state, then each ability.
#[must_use]
pub fn report(service: SuiteService, status: &ServiceStatus) -> String {
    let (label, message) = (&status.state_label, &status.message);
    // A "Ready." or "Partly ready." message already says it.
    let mut text = if message.starts_with(label.as_str()) {
        format!("{}: {message}\n", name(service))
    } else {
        format!("{}: {label}. {message}\n", name(service))
    };
    for ability in &status.abilities {
        // Writing to a String cannot fail.
        let _ = match &ability.reason {
            None => writeln!(text, "  ready    {}", ability.label),
            Some(reason) => writeln!(text, "  missing  {}: {reason}", ability.label),
        };
    }
    text
}
