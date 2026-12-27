//! `OpenProcessor`: `GET /curation/auth/session` answers a key with its own scopes, so a key that is missing one is
//! named as such instead of failing at first use. Without a key, a server that lets anyone read is asked for its
//! libraries.

use cutroom_core::{Secret, Settings};
use cutroom_suite::audio::AbilityState;
use cutroom_suite::op::Page;
use cutroom_suite::{OpClient, OpConfig, SuiteError};
use serde::Deserialize;

use super::{Found, NOTHING_ANSWERS, TOO_SLOW, refused, same_address};

/// Browsing, searching and pulling.
const LIBRARY: &str = "library";
/// People, places and memories.
const PEOPLE: &str = "people";
/// Finished films into the library, with the key above.
const FILMS: &str = "films";
/// What a button press sends, with the write key.
const WRITE: &str = "write";
const ALL: [&str; 4] = [LIBRARY, PEOPLE, FILMS, WRITE];

const NOT_OPENPROCESSOR: &str = "Something else answers there, or an OpenProcessor older than 0.7.0. Give the address \
                                 of OpenProcessor.";

#[derive(Deserialize)]
struct Session {
    scopes: Vec<String>,
}

#[derive(Deserialize)]
struct Health {
    #[serde(default)]
    version: Option<String>,
}

fn client(url: &str, key: Option<&Secret>) -> Result<OpClient, SuiteError> {
    OpClient::new(&OpConfig { base_url: url.to_owned(), api_key: key.map(|key| key.expose().to_owned()) })
}

/// Why a call to the server did not work, as a sentence.
fn problem(error: &SuiteError, sent_one: bool) -> (bool, Option<bool>, String) {
    match error {
        SuiteError::Upstream { status: 401, .. } => (true, Some(false), refused(sent_one).to_owned()),
        SuiteError::Upstream { status: 403, .. } => {
            let message = "This key acts for no person, or lacks curation.read. Make an API key for a person there.";
            (true, Some(false), message.to_owned())
        }
        SuiteError::Upstream { status: 404, .. } | SuiteError::Decode(_) => (true, None, NOT_OPENPROCESSOR.to_owned()),
        SuiteError::Transport(error) if error.is_timeout() => (false, None, TOO_SLOW.to_owned()),
        SuiteError::Transport(_) => (false, None, NOTHING_ANSWERS.to_owned()),
        other => (true, None, other.to_string()),
    }
}

fn broken(error: &SuiteError, sent_one: bool) -> Found {
    let (reached, key_accepted, message) = problem(error, sent_one);
    let found = Found::broken(&ALL, message);
    if reached { found.reached(key_accepted) } else { found }
}

/// An ability that needs `needed` of the key's `scopes`.
fn scoped(name: &'static str, scopes: &[String], needed: &[&str]) -> AbilityState {
    let lacking: Vec<&str> = needed.iter().copied().filter(|n| !scopes.iter().any(|s| s == n)).collect();
    if lacking.is_empty() {
        AbilityState::ready(name)
    } else {
        let lacking = lacking.join(" and ");
        AbilityState::missing(name, format!("The key does not have the {lacking} scope. Make a key that does."))
    }
}

async fn session(url: &str, key: &Secret) -> Result<Session, SuiteError> {
    client(url, Some(key))?.get_json("/curation/auth/session", &[]).await
}

/// What the write key can do.
async fn write(url: &str, key: Option<&Secret>) -> AbilityState {
    let Some(key) = key else {
        return AbilityState::missing(
            WRITE,
            "No write key is set, so nothing is written to the library. Run ./setup-opencutroom.sh to add one.",
        );
    };
    match session(url, key).await {
        Ok(session) => scoped(WRITE, &session.scopes, &["library.write", "curation.write"]),
        Err(SuiteError::Upstream { status: 401, .. }) => {
            AbilityState::missing(WRITE, "The write key was not accepted.")
        }
        Err(error) => AbilityState::missing(WRITE, problem(&error, true).2),
    }
}

pub(super) async fn probe(settings: &Settings, url: &str, key: Option<Secret>) -> Found {
    // The write key is not typed on the card: it goes only to the saved address.
    let write_key =
        settings.openprocessor_write_key.as_ref().filter(|_| same_address(settings.openprocessor_url.as_deref(), url));
    let Some(key) = key else { return anonymous(url).await };
    let found = match session(url, &key).await {
        Ok(found) => found,
        Err(error) => return broken(&error, true),
    };
    let version = match client(url, Some(&key)) {
        Ok(client) => client.get_json::<Health>("/curation/health", &[]).await.ok().and_then(|h| h.version),
        Err(_) => None,
    };
    let abilities = vec![
        scoped(LIBRARY, &found.scopes, &["library.read"]),
        scoped(PEOPLE, &found.scopes, &["curation.read"]),
        scoped(FILMS, &found.scopes, &["curation.write"]),
        write(url, write_key).await,
    ];
    // A write key that was given has to work.
    let optional = if write_key.is_some() { vec![FILMS] } else { vec![FILMS, WRITE] };
    Found { version, scopes: found.scopes, abilities, optional, ..Found::default() }.reached(Some(true))
}

async fn anonymous(url: &str) -> Found {
    let listed = match client(url, None) {
        Ok(client) => client.projects(&Page { cursor: None, limit: 1 }).await,
        Err(error) => Err(error),
    };
    if let Err(error) = listed {
        return broken(&error, false);
    }
    let needs_key = |name| AbilityState::missing(name, "This needs a key. Add one here.");
    let abilities = vec![AbilityState::ready(LIBRARY), AbilityState::ready(PEOPLE), needs_key(FILMS), needs_key(WRITE)];
    Found { abilities, optional: vec![FILMS, WRITE], ..Found::default() }.reached(None)
}
