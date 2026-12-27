//! The audio engine: what it lists over gRPC, whether its HTTP address takes the secret (the way words and speakers
//! go without a named client), whether the shared folder works from both sides, and which models are installed.

use std::path::{Path, PathBuf};
use std::time::Duration;

use cutroom_core::net::Clients;
use cutroom_core::{Secret, Settings};
use cutroom_engine::transcribe::{self, AdapterConfig};
use cutroom_suite::audio::{self, Ability, AbilityState, Engine, EngineConfig, EngineError, Share};
use tokio_util::sync::CancellationToken;

use super::{Found, SharedFolder, refused, same_address};

/// Longest the engine takes to say what it offers, and the longest each further question takes.
const CONNECT: Duration = Duration::from_secs(3);
const ASK: Duration = Duration::from_millis(1500);
const CLIENT_REFUSED: &str =
    "It did not accept this app's client secret. Check the client's name and secret with the engine's operator.";
const NOT_AN_ENGINE: &str = "Something else answers there. Give the address of the OpenTranscribe engine.";

/// How to reach the engine at `url`: the saved gRPC address and client only for the saved address.
fn config(settings: &Settings, url: &str, key: Option<Secret>) -> EngineConfig {
    let saved = same_address(settings.transcribe_url.as_deref(), url);
    let share = settings.audio_share_dir.as_ref().zip(settings.audio_engine_share_dir.clone());
    EngineConfig {
        http_url: url.to_owned(),
        grpc_url: settings.audio_grpc_url.clone().filter(|_| saved),
        client: settings.transcribe_client.clone().filter(|_| saved),
        key,
        secret_file: settings.transcribe_client_secret_file.as_ref().filter(|_| saved).map(PathBuf::from),
        share: share.map(|(local, engine)| Share { local: PathBuf::from(local), engine }),
    }
}

/// Every ability an engine that says nothing lacks, and why.
fn off(reason: &str) -> Vec<AbilityState> {
    Ability::ALL.map(|ability| AbilityState::missing(ability.name(), reason)).into()
}

/// Makes each of `names` missing for this reason, keeping a reason it already has.
fn withdraw(abilities: &mut [AbilityState], names: &[Ability], reason: &str) {
    for ability in abilities.iter_mut() {
        if ability.ready && names.iter().any(|name| name.name() == ability.name) {
            *ability = AbilityState::missing(ability.name, reason);
        }
    }
}

/// Words and speakers go over HTTP with the engine's own secret: the one thing gRPC does not show.
const OVER_HTTP: [Ability; 2] = [Ability::Words, Ability::Speakers];

pub(super) async fn probe(http: &Clients, settings: &Settings, url: &str, key: Option<Secret>) -> Found {
    let config = config(settings, url, key);
    let named = config.client.is_some();
    let adapter = AdapterConfig { url: url.to_owned(), key: config.key.as_ref().map(secret), model: None, named: None };
    let connect = async {
        let connected = tokio::time::timeout(CONNECT, Engine::connect(&config)).await;
        connected.unwrap_or_else(|_| Err(EngineError::Failed("it did not say what it offers in time.".into())))
    };
    let http_check = async {
        if named {
            return Http::NotAsked;
        }
        match tokio::time::timeout(ASK, transcribe::models_status(http, &adapter)).await {
            Ok(Ok(status)) => Http::Status(status),
            Ok(Err(_)) | Err(_) => Http::Silent,
        }
    };
    let (connected, answered) = tokio::join!(connect, http_check);

    if let Http::Status(status) = answered
        && matches!(status.as_u16(), 401 | 403)
    {
        let message = refused(config.key.is_some());
        return Found { abilities: off(message), problem: Some(message.to_owned()), ..Found::default() }
            .reached(Some(false));
    }
    let engine = match connected {
        Ok(engine) => engine,
        Err(error) => return unconnected(&error, answered, named),
    };

    let state = engine.state();
    let mut found = Found {
        version: state.version,
        abilities: state.abilities,
        // Off unless the editor turns emotion cues on.
        optional: vec![Ability::Emotion.name()],
        ..Found::default()
    }
    .reached(state.key_accepted);
    match answered {
        Http::Status(status) if status.is_success() => found.key_accepted = found.key_accepted.or(Some(true)),
        Http::Status(status) => {
            let reason = format!("Its HTTP address answers {}. Correct the address.", status.as_u16());
            withdraw(&mut found.abilities, &OVER_HTTP, &reason);
        }
        Http::Silent => withdraw(&mut found.abilities, &OVER_HTTP, "Its HTTP address does not answer."),
        Http::NotAsked => {}
    }
    // Together, so both fit in the time a check has.
    let folder = async {
        match &config.share {
            Some(share) => Some(shared_folder(&engine, share).await),
            None => None,
        }
    };
    let (folder, models) = tokio::join!(folder, tokio::time::timeout(ASK, engine.installed_models()));
    if let Some(folder) = folder {
        if !folder.writable_here || folder.readable_there == Some(false) {
            let through_the_folder: Vec<Ability> =
                Ability::ALL.into_iter().filter(|a| named || !OVER_HTTP.contains(a)).collect();
            withdraw(&mut found.abilities, &through_the_folder, &folder.message);
        }
        found.shared_folder = Some(folder);
    }
    if let Ok(Ok(models)) = models {
        found.models = models;
    }
    found
}

fn secret(key: &Secret) -> String {
    key.expose().to_owned()
}

/// What the engine's HTTP address did.
#[derive(Clone, Copy)]
enum Http {
    /// A named client does not use it.
    NotAsked,
    Silent,
    Status(reqwest::StatusCode),
}

/// What to say when no connection was made.
fn unconnected(error: &EngineError, answered: Http, named: bool) -> Found {
    let something_there = matches!(answered, Http::Status(_));
    let (reached, key_accepted, message) = match error {
        EngineError::KeyRefused if named => (true, Some(false), CLIENT_REFUSED.to_owned()),
        EngineError::KeyRefused => (true, Some(false), refused(true).to_owned()),
        EngineError::Unreachable(_) if something_there => (true, None, NOT_AN_ENGINE.to_owned()),
        EngineError::Unreachable(_) | EngineError::NotConfigured => {
            (false, None, "The audio engine does not answer. Start it, or correct its address.".to_owned())
        }
        other => (matches!(other, EngineError::Failed(_)), None, other.to_string()),
    };
    let found = Found { abilities: off(&message), problem: Some(message), ..Found::default() };
    if reached { found.reached(key_accepted) } else { found }
}

/// Writes into the folder here, and has the engine read a half second of silence from it.
async fn shared_folder(engine: &Engine, share: &Share) -> SharedFolder {
    let local = share.local.clone();
    let written = tokio::task::spawn_blocking(move || writable(&local)).await;
    if !matches!(written, Ok(Ok(()))) {
        let message = "The shared folder is not there or cannot be written. Mount it, writable by user 1000.".into();
        return SharedFolder { writable_here: false, readable_there: None, message };
    }
    let found = |readable_there, message: &str| SharedFolder {
        writable_here: true,
        readable_there,
        message: message.to_owned(),
    };
    if engine.missing(Ability::Loudness).is_some() {
        return found(None, "This engine does not measure loudness, so reading from its side was not tried.");
    }
    let probe = tokio::task::spawn_blocking(silence).await;
    let Ok(Ok(probe)) = probe else { return found(None, "The test sound could not be written.") };
    match tokio::time::timeout(ASK, engine.loudness(&probe, &CancellationToken::new())).await {
        Ok(Ok(_)) => found(Some(true), "Works from both sides."),
        Ok(Err(audio::EngineError::Busy)) | Err(_) => {
            found(None, "The engine was busy, so reading from its side was not tried.")
        }
        Ok(Err(error)) => {
            found(Some(false), &format!("The engine could not read the shared folder. Check the two paths. ({error})"))
        }
    }
}

fn writable(folder: &Path) -> std::io::Result<()> {
    if !folder.is_dir() {
        return Err(std::io::ErrorKind::NotFound.into());
    }
    tempfile::tempfile_in(folder).map(drop)
}

/// Half a second of silence as a 16 kHz mono WAV.
fn silence() -> std::io::Result<tempfile::TempPath> {
    const RATE: u32 = 16_000;
    const BYTES: u32 = RATE;
    let mut wav = Vec::with_capacity(44 + BYTES as usize);
    for part in [
        &b"RIFF"[..],
        &(36 + BYTES).to_le_bytes(),
        b"WAVEfmt ",
        &16_u32.to_le_bytes(),
        &1_u16.to_le_bytes(),
        &1_u16.to_le_bytes(),
        &RATE.to_le_bytes(),
        &(RATE * 2).to_le_bytes(),
        &2_u16.to_le_bytes(),
        &16_u16.to_le_bytes(),
        b"data",
        &BYTES.to_le_bytes(),
    ] {
        wav.extend_from_slice(part);
    }
    wav.resize(44 + BYTES as usize, 0);
    let file = tempfile::Builder::new().suffix(".wav").tempfile()?.into_temp_path();
    std::fs::write(&file, wav)?;
    Ok(file)
}
