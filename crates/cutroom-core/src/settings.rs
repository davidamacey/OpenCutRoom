//! `cutroom`'s own settings: suite addresses and keys, the Final Cut path map, the films folder, the local model.
//!
//! Values start from the environment ([`crate::config::SeedSettings`]); a saved value wins, and a saved `null` clears
//! one. Keys are write-only: [`SettingsView`] says only whether one is set. The local model is changed through the
//! assistant route ([`Settings::set_local_model`]), because changing it restarts the assistant host.

use std::collections::BTreeMap;
use std::path::PathBuf;

use serde::{Deserialize, Deserializer, Serialize};

use crate::config::{Config, Secret};
use crate::{Error, Result, Store};

/// The stored settings, keys included. Never sent to the browser; see [`SettingsView`].
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// `OpenProcessor` base URL.
    pub openprocessor_url: Option<String>,
    /// A person's `op_` key (reads need `library.read` and `curation.read`; ingest `curation.write`).
    pub openprocessor_key: Option<Secret>,
    /// Hearth gateway base URL.
    pub hearth_url: Option<String>,
    /// Hearth key.
    pub hearth_key: Option<Secret>,
    /// `OpenTranscribe` engine base URL.
    pub transcribe_url: Option<String>,
    /// `OpenTranscribe` engine internal secret.
    pub transcribe_key: Option<Secret>,
    /// The transcription model id (default `whisper-1`, the engine's default).
    pub transcribe_model: Option<String>,
    /// Final Cut handoff: the server path prefix to replace.
    pub fcp_path_from: Option<String>,
    /// Final Cut handoff: what the Mac sees instead (for example `/Volumes/...`).
    pub fcp_path_to: Option<String>,
    /// Where finished films go; `None` means the configured `CUTROOM_FILMS_DIR`.
    pub films_dir: Option<String>,
    /// Anthropic-style local model (vLLM) for the assistant.
    pub local_model_url: Option<String>,
    /// What the local model takes: `text`, `image`.
    pub local_model_inputs: Vec<String>,
}

/// The settings as the browser may see them: no key, only whether one is set.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, utoipa::ToSchema)]
pub struct SettingsView {
    /// `OpenProcessor` base URL.
    pub openprocessor_url: Option<String>,
    /// Whether an `OpenProcessor` key is saved.
    pub openprocessor_key_set: bool,
    /// Hearth base URL.
    pub hearth_url: Option<String>,
    /// Whether a Hearth key is saved.
    pub hearth_key_set: bool,
    /// `OpenTranscribe` engine base URL.
    pub transcribe_url: Option<String>,
    /// Whether an `OpenTranscribe` key is saved.
    pub transcribe_key_set: bool,
    /// Transcription model id.
    pub transcribe_model: String,
    /// Final Cut path map: from.
    pub fcp_path_from: Option<String>,
    /// Final Cut path map: to.
    pub fcp_path_to: Option<String>,
    /// The films folder in effect.
    pub films_dir: String,
}

/// A change to the settings. A missing field is left alone; `null` or `""` clears it; a value sets it.
#[derive(Clone, Debug, Default, PartialEq, Deserialize, utoipa::ToSchema)]
#[serde(default, deny_unknown_fields)]
pub struct SettingsPatch {
    /// `OpenProcessor` base URL.
    #[serde(deserialize_with = "some")]
    #[schema(value_type = Option<String>)]
    pub openprocessor_url: Option<Option<String>>,
    /// `OpenProcessor` key (write-only).
    #[serde(deserialize_with = "some")]
    #[schema(value_type = Option<String>)]
    pub openprocessor_key: Option<Option<String>>,
    /// Hearth base URL.
    #[serde(deserialize_with = "some")]
    #[schema(value_type = Option<String>)]
    pub hearth_url: Option<Option<String>>,
    /// Hearth key (write-only).
    #[serde(deserialize_with = "some")]
    #[schema(value_type = Option<String>)]
    pub hearth_key: Option<Option<String>>,
    /// `OpenTranscribe` engine base URL.
    #[serde(deserialize_with = "some")]
    #[schema(value_type = Option<String>)]
    pub transcribe_url: Option<Option<String>>,
    /// `OpenTranscribe` key (write-only).
    #[serde(deserialize_with = "some")]
    #[schema(value_type = Option<String>)]
    pub transcribe_key: Option<Option<String>>,
    /// Transcription model id.
    #[serde(deserialize_with = "some")]
    #[schema(value_type = Option<String>)]
    pub transcribe_model: Option<Option<String>>,
    /// Final Cut path map: from (an absolute server path).
    #[serde(deserialize_with = "some")]
    #[schema(value_type = Option<String>)]
    pub fcp_path_from: Option<Option<String>>,
    /// Final Cut path map: to (an absolute path on the Mac).
    #[serde(deserialize_with = "some")]
    #[schema(value_type = Option<String>)]
    pub fcp_path_to: Option<Option<String>>,
    /// Films folder (absolute).
    #[serde(deserialize_with = "some")]
    #[schema(value_type = Option<String>)]
    pub films_dir: Option<Option<String>>,
}

/// Tells "absent" (outer `None`, via `#[serde(default)]`) from "null" (`Some(None)`).
#[expect(clippy::option_option, reason = "a JSON merge patch has three cases: absent, null and a value")]
fn some<'de, D: Deserializer<'de>, T: Deserialize<'de>>(d: D) -> std::result::Result<Option<Option<T>>, D::Error> {
    Option::<T>::deserialize(d).map(Some)
}

/// What a local model may say it takes (`serve.mjs`: `SCARLET_LOCAL_INPUTS`).
pub const MODEL_INPUTS: [&str; 2] = ["text", "image"];
/// The `OpenTranscribe` engine's default model id.
pub const DEFAULT_TRANSCRIBE_MODEL: &str = "whisper-1";

impl Settings {
    /// The settings from the environment alone.
    #[must_use]
    pub fn seeded(config: &Config) -> Self {
        let seed = &config.seed;
        Self {
            openprocessor_url: seed.openprocessor_url.clone(),
            openprocessor_key: seed.openprocessor_key.clone(),
            hearth_url: seed.hearth_url.clone(),
            hearth_key: seed.hearth_key.clone(),
            transcribe_url: seed.transcribe_url.clone(),
            transcribe_key: seed.transcribe_key.clone(),
            local_model_url: seed.local_model_url.clone(),
            local_model_inputs: seed.local_model_inputs.clone(),
            ..Self::default()
        }
    }

    /// The settings in effect: the environment, overlaid by what was saved.
    ///
    /// # Errors
    /// [`Error::Db`] or [`Error::Json`].
    pub async fn load(store: &Store, config: &Config) -> Result<Self> {
        Self::overlay(Self::seeded(config), store.settings_rows().await?)
    }

    fn overlay(base: Self, rows: BTreeMap<String, serde_json::Value>) -> Result<Self> {
        let mut value = serde_json::to_value(base)?;
        if let Some(map) = value.as_object_mut() {
            for (key, saved) in rows {
                if map.contains_key(&key) {
                    map.insert(key, saved);
                }
            }
        }
        Ok(serde_json::from_value(value)?)
    }

    /// Checks and saves a change, then returns the settings in effect.
    ///
    /// # Errors
    /// [`Error::Invalid`] for a bad URL or path; [`Error::Db`].
    pub async fn apply(store: &Store, config: &Config, patch: SettingsPatch) -> Result<Self> {
        let changes = patch.into_changes()?;
        if !changes.is_empty() {
            store.write_settings(changes).await?;
        }
        Self::load(store, config).await
    }

    /// Saves the local model (`url` `None` or empty removes it) and returns the settings in effect.
    ///
    /// # Errors
    /// [`Error::Invalid`] for a bad URL or an input other than `text` and `image`; [`Error::Db`].
    pub async fn set_local_model(
        store: &Store,
        config: &Config,
        url: Option<String>,
        inputs: Option<Vec<String>>,
    ) -> Result<Self> {
        let mut changes = Vec::new();
        if let Some(url) = url.map(|u| u.trim().to_owned()) {
            if url.is_empty() {
                changes.push(("local_model_url".to_owned(), serde_json::Value::Null));
            } else {
                check_url("local url", &url)?;
                changes.push(("local_model_url".to_owned(), serde_json::Value::String(url)));
            }
        }
        if let Some(inputs) = inputs {
            if !inputs.iter().any(|i| i == "text") || inputs.iter().any(|i| !MODEL_INPUTS.contains(&i.as_str())) {
                return Err(Error::Invalid("inputs are [\"text\"] or [\"text\", \"image\"]".into()));
            }
            changes.push(("local_model_inputs".to_owned(), serde_json::to_value(inputs)?));
        }
        if !changes.is_empty() {
            store.write_settings(changes).await?;
        }
        Self::load(store, config).await
    }

    /// The films folder in effect.
    #[must_use]
    pub fn films_dir(&self, config: &Config) -> PathBuf {
        self.films_dir.as_ref().map_or_else(|| config.films_dir.clone(), PathBuf::from)
    }

    /// What the browser may see.
    #[must_use]
    pub fn view(&self, config: &Config) -> SettingsView {
        SettingsView {
            openprocessor_url: self.openprocessor_url.clone(),
            openprocessor_key_set: self.openprocessor_key.is_some(),
            hearth_url: self.hearth_url.clone(),
            hearth_key_set: self.hearth_key.is_some(),
            transcribe_url: self.transcribe_url.clone(),
            transcribe_key_set: self.transcribe_key.is_some(),
            transcribe_model: self.transcribe_model.clone().unwrap_or_else(|| DEFAULT_TRANSCRIBE_MODEL.to_owned()),
            fcp_path_from: self.fcp_path_from.clone(),
            fcp_path_to: self.fcp_path_to.clone(),
            films_dir: self.films_dir(config).display().to_string(),
        }
    }
}

impl SettingsPatch {
    fn into_changes(self) -> Result<Vec<(String, serde_json::Value)>> {
        let fields: [Field; 10] = [
            ("openprocessor_url", self.openprocessor_url, Some(check_url)),
            ("openprocessor_key", self.openprocessor_key, None),
            ("hearth_url", self.hearth_url, Some(check_url)),
            ("hearth_key", self.hearth_key, None),
            ("transcribe_url", self.transcribe_url, Some(check_url)),
            ("transcribe_key", self.transcribe_key, None),
            ("transcribe_model", self.transcribe_model, None),
            ("fcp_path_from", self.fcp_path_from, Some(check_absolute)),
            ("fcp_path_to", self.fcp_path_to, Some(check_absolute)),
            ("films_dir", self.films_dir, Some(check_absolute)),
        ];
        let mut out = Vec::new();
        for (key, value, check) in fields {
            let Some(value) = value else { continue };
            let value = value.map(|v| v.trim().to_owned()).filter(|v| !v.is_empty());
            if let (Some(v), Some(check)) = (&value, check) {
                check(key, v)?;
            }
            out.push((key.to_owned(), value.map_or(serde_json::Value::Null, serde_json::Value::String)));
        }
        Ok(out)
    }
}

/// One patch field: its key, its change, and the check its new value must pass.
type Field = (&'static str, Change, Option<fn(&str, &str) -> Result<()>>);
type Change = Option<Option<String>>;

fn check_url(key: &str, value: &str) -> Result<()> {
    let rest = value.strip_prefix("http://").or_else(|| value.strip_prefix("https://"));
    match rest {
        Some(host) if !host.is_empty() && !value.chars().any(char::is_whitespace) => Ok(()),
        _ => Err(Error::Invalid(format!("{key} must be an http:// or https:// address"))),
    }
}

fn check_absolute(key: &str, value: &str) -> Result<()> {
    if value.starts_with('/') && !value.split('/').any(|part| part == "..") {
        Ok(())
    } else {
        Err(Error::Invalid(format!("{key} must be an absolute path without ..")))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn config() -> Config {
        Config::from_lookup(|k| match k {
            "CUTROOM_PASSWORD" => Some("long enough pw".into()),
            "CUTROOM_HEARTH_URL" => Some("http://hearth:8080".into()),
            "CUTROOM_HEARTH_KEY" => Some("hk".into()),
            _ => None,
        })
        .unwrap()
    }

    #[test]
    fn patch_tells_absent_from_null() {
        let patch: SettingsPatch =
            serde_json::from_str(r#"{"hearth_url": null, "fcp_path_to": "/Volumes/x"}"#).unwrap();
        assert_eq!(patch.hearth_url, Some(None));
        assert_eq!(patch.hearth_key, None);
        assert_eq!(patch.fcp_path_to, Some(Some("/Volumes/x".into())));
        assert!(serde_json::from_str::<SettingsPatch>(r#"{"nope": 1}"#).is_err());
    }

    #[test]
    fn patch_checks_values() {
        let bad = |json: &str| serde_json::from_str::<SettingsPatch>(json).unwrap().into_changes().is_err();
        assert!(bad(r#"{"hearth_url": "ftp://x"}"#));
        assert!(bad(r#"{"films_dir": "relative"}"#));
        assert!(bad(r#"{"films_dir": "/a/../b"}"#));
        assert!(!bad(r#"{"hearth_url": "https://h", "hearth_key": ""}"#));
    }

    #[tokio::test]
    async fn saved_values_win_and_empty_clears_a_seed() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(&dir.path().join("s.sqlite")).await.unwrap();
        let config = config();
        let first = Settings::load(&store, &config).await.unwrap();
        assert_eq!(first.hearth_url.as_deref(), Some("http://hearth:8080"));
        let patch: SettingsPatch =
            serde_json::from_str(r#"{"hearth_key": "", "openprocessor_key": "op_x", "films_dir": "/films"}"#).unwrap();
        let after = Settings::apply(&store, &config, patch).await.unwrap();
        assert_eq!(after.hearth_key, None);
        assert_eq!(after.hearth_url.as_deref(), Some("http://hearth:8080"));
        let view = after.view(&config);
        assert!(view.openprocessor_key_set);
        assert!(!view.hearth_key_set);
        assert_eq!(view.films_dir, "/films");
        assert!(!serde_json::to_string(&view).unwrap().contains("op_x"));
    }

    #[tokio::test]
    async fn local_model_inputs_must_include_text() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(&dir.path().join("s.sqlite")).await.unwrap();
        let config = config();
        let image_only = Settings::set_local_model(&store, &config, None, Some(vec!["image".into()])).await;
        assert!(matches!(image_only, Err(Error::Invalid(_))));
        let set = Settings::set_local_model(
            &store,
            &config,
            Some("http://vllm:8000".into()),
            Some(vec!["text".into(), "image".into()]),
        )
        .await
        .unwrap();
        assert_eq!(set.local_model_url.as_deref(), Some("http://vllm:8000"));
        let cleared = Settings::set_local_model(&store, &config, Some(String::new()), None).await.unwrap();
        assert_eq!(cleared.local_model_url, None);
        assert_eq!(cleared.local_model_inputs, vec!["text", "image"]);
    }
}
