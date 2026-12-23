//! Points the engine's transcription at the `OpenTranscribe` engine through `cutroom transcribe` (build plan C7).
//!
//! The engine has no transcription URL setting; it runs a whisper.cpp-style adapter chosen in its settings
//! (`transcription.provider = "whispercpp"`, `localModel = "custom"`, `whisperCppPath`, `whisperModelPath`; Scarlet
//! `docs/transcription-models.md`, `apps/server/src/transcribe/localRuntime.ts:70-97`). `cutroom` sets the adapter to
//! its own binary and the "model file" to a 0600 JSON file with the address, key and model, which the adapter reads
//! from `-m`, so the key never goes through an environment variable or a command line.
//!
//! The engine is only switched when the `OpenTranscribe` engine answers; otherwise its own transcription (whisper.cpp
//! in the desktop build) is left as it is.

use std::path::PathBuf;

use cutroom_core::{Config, Settings};
use cutroom_engine::EngineClient;
use cutroom_engine::transcribe::{self, AdapterConfig};
use serde_json::json;

use crate::private_file;

/// Where the adapter's config lives.
#[must_use]
pub fn adapter_config_path(config: &Config) -> PathBuf {
    config.runtime_dir().join("transcribe.json")
}

fn adapter_config(settings: &Settings) -> Option<AdapterConfig> {
    Some(AdapterConfig {
        url: settings.transcribe_url.clone()?,
        key: settings.transcribe_key.as_ref().map(|k| k.expose().to_owned()),
        model: settings.transcribe_model.clone(),
    })
}

/// Writes (or refreshes) the adapter's config file when a transcription address is set, so a running engine
/// already pointed at the adapter picks up a new key or model.
pub async fn write_adapter_config(config: &Config, settings: &Settings) {
    let Some(adapter) = adapter_config(settings) else { return };
    let Ok(bytes) = serde_json::to_vec_pretty(&adapter) else { return };
    private_file::write_logged(adapter_config_path(config), bytes, "transcription adapter config").await;
}

/// Tells the engine to transcribe through `cutroom transcribe` when an address is set and that engine answers.
pub async fn configure_engine(config: &Config, settings: &Settings, engine: &EngineClient, http: &reqwest::Client) {
    let Some(adapter) = adapter_config(settings) else { return };
    if !transcribe::healthy(http, &adapter).await {
        tracing::info!("the OpenTranscribe engine is not reachable; the engine keeps its own transcription");
        return;
    }
    write_adapter_config(config, settings).await;
    let exe = match std::env::current_exe() {
        Ok(exe) => exe,
        Err(e) => {
            tracing::error!(error = %e, "cannot name this program for the engine's transcription adapter");
            return;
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
        Ok(_) => tracing::info!("the engine transcribes through the OpenTranscribe engine"),
        Err(e) => tracing::warn!(error = %e, "could not point the engine's transcription at OpenTranscribe"),
    }
}
