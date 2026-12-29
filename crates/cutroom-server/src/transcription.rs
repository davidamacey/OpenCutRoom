//! Points the engine's transcription at the `OpenTranscribe` engine through `cutroom transcribe` (build plan C7).
//!
//! The engine has no transcription URL setting; it runs a whisper.cpp-style adapter chosen in its settings
//! (`transcription.provider = "whispercpp"`, `localModel = "custom"`, `whisperCppPath`, `whisperModelPath`; Scarlet
//! `docs/transcription-models.md`, `apps/server/src/transcribe/localRuntime.ts:70-97`). `cutroom` sets the adapter to
//! its own binary and the "model file" to a 0600 JSON file with the address, key and model, which the adapter reads
//! from `-m`, so the key never goes through an environment variable or a command line.
//!
//! The engine is only switched when the `OpenTranscribe` engine answers; until then its own transcription (whisper.cpp
//! in the desktop build) is left as it is, and `background::follow_engine_settings` asks again. Clearing the address takes
//! it back: the file is removed and an engine still on the adapter returns to its own transcription.

use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::time::Duration;

use cutroom_core::net::Clients;
use cutroom_core::{Config, Settings};
use cutroom_engine::EngineClient;
use cutroom_engine::transcribe::{self, AdapterConfig};
use cutroom_suite::audio::EngineConfig;
use reqwest::Method;
use serde_json::{Value, json};

use crate::private_file;

/// Longest wait for the engine to say what its settings are.
const SETTINGS_TIMEOUT: Duration = Duration::from_secs(30);

/// How far [`configure_engine`] got.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[must_use]
pub enum Outcome {
    /// The engine is set as the settings say, or cannot be.
    Done,
    /// A service or the engine did not answer; the same call may work later.
    TryAgain,
}

/// Where the adapter's config lives.
#[must_use]
pub fn adapter_config_path(config: &Config) -> PathBuf {
    config.runtime_dir().join("transcribe.json")
}

fn adapter_config(settings: &Settings) -> Option<AdapterConfig> {
    let named = EngineConfig::from_settings(settings).filter(|engine| engine.client.is_some());
    // A client's key belongs to the named engine alone, not to the HTTP route.
    let key = settings.transcribe_key.as_ref().filter(|_| named.is_none());
    Some(AdapterConfig {
        url: settings.transcribe_url.clone()?,
        key: key.map(|k| k.expose().to_owned()),
        model: settings.transcribe_model.clone(),
        named,
    })
}

/// Writes (or refreshes) the adapter's config file when a transcription address is set, so a running engine
/// already pointed at the adapter picks up a new key or model.
pub async fn write_adapter_config(config: &Config, settings: &Settings) {
    let Some(adapter) = adapter_config(settings) else { return };
    let Ok(bytes) = serde_json::to_vec_pretty(&adapter) else { return };
    private_file::write_logged(adapter_config_path(config), bytes, "transcription adapter config").await;
}

/// Whether the engine's transcription settings point at the adapter: at its config file (which keeps its path across
/// updates) or at this program.
fn uses_adapter(transcription: &Value, config_path: &Path) -> bool {
    let is = |key: &str, path: &Path| transcription[key].as_str().is_some_and(|set| Path::new(set) == path);
    is("whisperModelPath", config_path) || std::env::current_exe().is_ok_and(|exe| is("whisperCppPath", &exe))
}

/// With no address: removes the adapter's config, which holds the last address and key, and gives an engine that still
/// transcribes through the adapter its own transcription back.
async fn release_engine(config: &Config, engine: &EngineClient) -> Outcome {
    let config_file = adapter_config_path(config);
    // First: without the file the adapter sends nothing, even if the engine cannot be told now.
    match tokio::fs::remove_file(&config_file).await {
        Ok(()) => {}
        Err(e) if e.kind() == ErrorKind::NotFound => {}
        Err(e) => {
            tracing::error!(path = %config_file.display(), error = %e, "could not remove the transcription adapter config");
        }
    }
    let answer: Value = match engine.call(Method::GET, "/settings", None, SETTINGS_TIMEOUT).await {
        Ok(answer) => answer,
        Err(e) => {
            tracing::warn!(error = %e, "could not read the engine's transcription settings");
            return Outcome::TryAgain;
        }
    };
    if !uses_adapter(&answer["settings"]["transcription"], &config_file) {
        return Outcome::Done;
    }
    // `null` clears a field, so its default applies again (Scarlet `apps/server/src/repo/settings.ts`, `deepMerge`).
    let patch = json!({
        "transcription": { "provider": null, "localModel": null, "whisperCppPath": null, "whisperModelPath": null }
    });
    match engine.update_settings(&patch).await {
        Ok(_) => {
            tracing::info!("the engine transcribes by itself again");
            Outcome::Done
        }
        Err(e) => {
            tracing::warn!(error = %e, "could not take the engine's transcription off OpenTranscribe");
            Outcome::TryAgain
        }
    }
}

/// Tells the engine to transcribe through `cutroom transcribe` when an address is set and that engine answers; takes
/// that back when no address is set.
pub async fn configure_engine(config: &Config, settings: &Settings, engine: &EngineClient, http: &Clients) -> Outcome {
    let Some(adapter) = adapter_config(settings) else {
        return release_engine(config, engine).await;
    };
    // Before the check: an engine already on the adapter must not go on sending audio to an earlier address.
    write_adapter_config(config, settings).await;
    if !transcribe::healthy(http, &adapter).await {
        tracing::info!("the OpenTranscribe engine is not reachable; the engine is not switched to it");
        return Outcome::TryAgain;
    }
    let exe = match std::env::current_exe() {
        Ok(exe) => exe,
        Err(e) => {
            tracing::error!(error = %e, "cannot name this program for the engine's transcription adapter");
            return Outcome::Done;
        }
    };
    let patch = json!({
        "transcription": {
            "provider": "whispercpp",
            "localModel": "custom",
            "whisperCppPath": exe.display().to_string(),
            "whisperModelPath": adapter_config_path(config).display().to_string(),
        }
    });
    match engine.update_settings(&patch).await {
        Ok(_) => {
            tracing::info!("the engine transcribes through the OpenTranscribe engine");
            Outcome::Done
        }
        Err(e) => {
            tracing::warn!(error = %e, "could not point the engine's transcription at OpenTranscribe");
            Outcome::TryAgain
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};

    use axum::routing::get;
    use axum::{Json, Router};
    use cutroom_core::Secret;
    use cutroom_engine::{EngineHandle, EngineReady, EngineStatus};
    use serde_json::Value;
    use tokio::sync::watch;

    use super::*;

    /// A stand-in for the engine (its settings, and every change sent to it) and for an `OpenTranscribe` that answers.
    struct Fake {
        dir: tempfile::TempDir,
        config: Config,
        url: String,
        engine: EngineClient,
        patches: Arc<Mutex<Vec<Value>>>,
        http: Clients,
        _status: watch::Sender<EngineStatus>,
    }

    impl Fake {
        /// `transcription` is what the engine's settings hold, given the path of `cutroom`'s adapter config.
        async fn new(transcription: impl FnOnce(&Path) -> Value) -> Self {
            let dir = tempfile::tempdir().unwrap();
            let data = dir.path().display().to_string();
            let config = Config::from_lookup(|key| match key {
                "CUTROOM_DATA" => Some(data.clone()),
                "CUTROOM_PASSWORD" => Some("a long enough password".into()),
                _ => None,
            })
            .unwrap();
            let settings = json!({ "settings": { "transcription": transcription(&adapter_config_path(&config)) } });
            let patches: Arc<Mutex<Vec<Value>>> = Arc::default();
            let sent = patches.clone();
            let app = Router::new()
                .route(
                    "/api/settings",
                    get(move || async move { Json(settings) }).patch(move |Json(body): Json<Value>| async move {
                        sent.lock().unwrap().push(body);
                        Json(json!({}))
                    }),
                )
                .route("/v1/models", get(|| async { "{}" }));
            let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
            let port = listener.local_addr().unwrap().port();
            tokio::spawn(async move { axum::serve(listener, app).await });
            let ready = EngineReady { port, editor_token: Secret::new("editor"), version: None };
            let (status, rx) = watch::channel(EngineStatus::Ready(ready));
            let http = Clients::build(|builder| builder).unwrap();
            let engine = EngineClient::new(EngineHandle::from_receiver(rx), http.direct().clone());
            let url = format!("http://127.0.0.1:{port}");
            Self { dir, config, url, engine, patches, http, _status: status }
        }

        async fn configure(&self, url: Option<&str>) -> Outcome {
            let settings = Settings { transcribe_url: url.map(str::to_owned), ..Settings::default() };
            configure_engine(&self.config, &settings, &self.engine, &self.http).await
        }

        /// The adapter's config as an earlier address left it.
        fn leave_old_config(&self) {
            let path = adapter_config_path(&self.config);
            assert!(path.starts_with(self.dir.path()));
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, r#"{"url":"http://old.invalid","key":"old-key","model":null}"#).unwrap();
        }

        fn patches(&self) -> Vec<Value> {
            self.patches.lock().unwrap().clone()
        }
    }

    #[test]
    fn a_named_clients_secret_stays_in_its_file() {
        let settings = Settings {
            transcribe_url: Some("http://ot-engine:8710".into()),
            transcribe_key: Some(Secret::new("internal")),
            ..Settings::default()
        };
        let own = adapter_config(&settings).unwrap();
        assert_eq!((own.key.as_deref(), own.named), (Some("internal"), None));
        let settings = Settings {
            transcribe_client: Some("opencutroom".into()),
            transcribe_client_secret_file: Some("/run/engine-client".into()),
            transcribe_key: None,
            ..settings
        };
        let client = adapter_config(&settings).unwrap();
        let named = client.named.unwrap();
        assert_eq!((client.key, named.key), (None, None));
        assert_eq!(named.secret_file, Some("/run/engine-client".into()));
    }

    fn on_adapter(program: &str, model: &Path) -> Value {
        json!({ "provider": "whispercpp", "localModel": "custom", "whisperCppPath": program, "whisperModelPath": model })
    }

    fn revert() -> Value {
        json!({ "transcription": {
            "provider": null, "localModel": null, "whisperCppPath": null, "whisperModelPath": null,
        } })
    }

    #[tokio::test]
    async fn clearing_the_address_takes_the_engine_off_the_adapter() {
        // After an update the program's path differs and the config file's does not; either one marks the adapter.
        let after_update = Fake::new(|config| on_adapter("/old/place/cutroom", config)).await;
        let this_program = std::env::current_exe().unwrap().display().to_string();
        let other_data = Fake::new(|_| on_adapter(&this_program, Path::new("/old/data/transcribe.json"))).await;
        for fake in [after_update, other_data] {
            fake.leave_old_config();
            assert_eq!(fake.configure(None).await, Outcome::Done);
            assert!(!adapter_config_path(&fake.config).exists(), "the old address and key are still on disk");
            assert_eq!(fake.patches(), [revert()]);
        }
    }

    #[tokio::test]
    async fn with_no_address_an_engine_that_is_not_on_the_adapter_is_left_alone() {
        let own = |_: &Path| on_adapter("/usr/bin/whisper-cli", Path::new("/models/ggml.bin"));
        for fake in [Fake::new(own).await, Fake::new(|_| json!({ "provider": "whispercpp" })).await] {
            assert_eq!(fake.configure(None).await, Outcome::Done);
            assert_eq!(fake.patches(), [] as [Value; 0]);
        }
    }

    #[tokio::test]
    async fn the_old_config_goes_even_when_the_engine_cannot_be_told() {
        let fake = Fake::new(|_| json!({})).await;
        fake.leave_old_config();
        let (_status, starting) = watch::channel(EngineStatus::Starting);
        let engine = EngineClient::new(EngineHandle::from_receiver(starting), fake.http.direct().clone());
        let outcome = configure_engine(&fake.config, &Settings::default(), &engine, &fake.http).await;
        assert_eq!(outcome, Outcome::TryAgain);
        assert!(!adapter_config_path(&fake.config).exists());
    }

    #[tokio::test]
    async fn an_address_that_answers_puts_the_engine_on_the_adapter() {
        let fake = Fake::new(|config| on_adapter("/old/place/cutroom", config)).await;
        assert_eq!(fake.configure(Some(&fake.url)).await, Outcome::Done);
        let this_program = std::env::current_exe().unwrap().display().to_string();
        let expected = json!({ "transcription": on_adapter(&this_program, &adapter_config_path(&fake.config)) });
        assert_eq!(fake.patches(), [expected]);
        assert!(adapter_config_path(&fake.config).exists());
    }

    #[tokio::test]
    async fn a_new_address_that_does_not_answer_still_replaces_the_old_one() {
        let fake = Fake::new(|config| on_adapter("/old/place/cutroom", config)).await;
        fake.leave_old_config();
        // Port 1 refuses the connection.
        assert_eq!(fake.configure(Some("http://127.0.0.1:1")).await, Outcome::TryAgain);
        let config = std::fs::read_to_string(adapter_config_path(&fake.config)).unwrap();
        assert!(config.contains("http://127.0.0.1:1") && !config.contains("old"), "{config}");
        assert_eq!(fake.patches(), [] as [Value; 0]);
    }
}
