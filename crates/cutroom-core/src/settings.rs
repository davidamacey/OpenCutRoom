//! `cutroom`'s own settings: suite addresses and keys, the Final Cut path map, the films folder, the audio services.
//!
//! Values start from the environment ([`crate::config::SeedSettings`]); a saved value wins, and a saved `null` clears
//! one. A key stays with its address: changing the address without sending the key again removes the key. Keys are
//! write-only: [`SettingsView`] says only whether one is set. The assistant's models (the local model
//! among them) are not here: `cutroom_engine::providers` keeps them, seeded from the same environment.

use std::collections::BTreeMap;
use std::path::PathBuf;

use serde::{Deserialize, Deserializer, Serialize};

use crate::config::{Config, Secret};
use crate::id::safe_dotted_segment;
use crate::{Error, Result, Store};

/// The stored settings, keys included. Never sent to the browser; see [`SettingsView`].
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// `OpenProcessor` base URL.
    pub openprocessor_url: Option<String>,
    /// A person's `op_` key (reads need `library.read` and `curation.read`; ingest `curation.write`).
    pub openprocessor_key: Option<Secret>,
    /// A second `op_` key for what only a button press sends to the library (`library.write`, `curation.write`).
    /// Without it nothing can write; the key above never stands in for it.
    pub openprocessor_write_key: Option<Secret>,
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
    /// The name this app has as a client of a shared `OpenTranscribe` engine; `None` for an engine of its own, which
    /// takes `transcribe_key`.
    pub transcribe_client: Option<String>,
    /// The file with that client's secret. Set on the server only: a change over the API could send any file's content
    /// to any address.
    pub transcribe_client_secret_file: Option<String>,
    /// Final Cut handoff: the server path prefix to replace.
    pub fcp_path_from: Option<String>,
    /// Final Cut handoff: what the Mac sees instead (for example `/Volumes/...`).
    pub fcp_path_to: Option<String>,
    /// Where finished films go; `None` means the configured `CUTROOM_FILMS_DIR`.
    pub films_dir: Option<String>,
    /// The `OpenProcessor` library (project slug) finished films are ingested into.
    pub op_project: Option<String>,
    /// The films folder as `OpenProcessor` sees it; without it, films are left for the library's own scan.
    pub op_films_dir: Option<String>,
    /// `OpenSpeakers` base URL (voices and narration).
    pub openspeakers_url: Option<String>,
    /// `OpenSpeakers` key.
    pub openspeakers_key: Option<Secret>,
    /// The mask service's base URL (AI masks); without it they are off.
    pub masks_url: Option<String>,
    /// The audio engine's gRPC address; `None` means the transcribe host on port 8711.
    pub audio_grpc_url: Option<String>,
    /// A folder shared with the audio engine, as cutroom sees it.
    pub audio_share_dir: Option<String>,
    /// The same folder as the audio engine sees it.
    pub audio_engine_share_dir: Option<String>,
    /// The `OpenTranscribe` backend (not its engine): voice context for editing cues.
    pub transcribe_backend_url: Option<String>,
    /// An `OpenTranscribe` service token (`otst_...`) with `media:read`.
    pub transcribe_backend_token: Option<Secret>,
    /// Editing cues from `OpenTranscribe`'s voice context; off by default.
    pub cues_enabled: bool,
    /// Whether cues include emotion (a guess about a person); off by default.
    pub cues_emotion: bool,
}

/// The settings as the browser may see them: no key, only whether one is set.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, utoipa::ToSchema)]
#[expect(clippy::struct_excessive_bools, reason = "one `*_key_set` flag per write-only key is the API's shape")]
pub struct SettingsView {
    /// `OpenProcessor` base URL.
    pub openprocessor_url: Option<String>,
    /// Whether an `OpenProcessor` key is saved.
    pub openprocessor_key_set: bool,
    /// Whether the key for writing to the library is saved.
    pub openprocessor_write_key_set: bool,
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
    /// This app's name as a client of a shared engine (set on the server only).
    pub transcribe_client: Option<String>,
    /// Whether that client's secret file is named (set on the server only).
    pub transcribe_client_secret_set: bool,
    /// Final Cut path map: from.
    pub fcp_path_from: Option<String>,
    /// Final Cut path map: to.
    pub fcp_path_to: Option<String>,
    /// The films folder in effect.
    pub films_dir: String,
    /// The `OpenProcessor` library films are ingested into.
    pub op_project: Option<String>,
    /// The films folder as `OpenProcessor` sees it.
    pub op_films_dir: Option<String>,
    /// `OpenSpeakers` base URL.
    pub openspeakers_url: Option<String>,
    /// Whether an `OpenSpeakers` key is saved.
    pub openspeakers_key_set: bool,
    /// The mask service's base URL (AI masks).
    pub masks_url: Option<String>,
    /// The audio engine's gRPC address.
    pub audio_grpc_url: Option<String>,
    /// The folder shared with the audio engine, as cutroom sees it.
    pub audio_share_dir: Option<String>,
    /// The same folder as the audio engine sees it.
    pub audio_engine_share_dir: Option<String>,
    /// The `OpenTranscribe` backend's base URL.
    pub transcribe_backend_url: Option<String>,
    /// Whether an `OpenTranscribe` service token is saved.
    pub transcribe_backend_token_set: bool,
    /// Editing cues on.
    pub cues_enabled: bool,
    /// Emotion among the cues.
    pub cues_emotion: bool,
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
    /// `OpenProcessor` key for writing to the library (write-only).
    #[serde(deserialize_with = "some")]
    #[schema(value_type = Option<String>)]
    pub openprocessor_write_key: Option<Option<String>>,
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
    /// The `OpenProcessor` library films are ingested into (its slug).
    #[serde(deserialize_with = "some")]
    #[schema(value_type = Option<String>)]
    pub op_project: Option<Option<String>>,
    /// The films folder as `OpenProcessor` sees it (absolute).
    #[serde(deserialize_with = "some")]
    #[schema(value_type = Option<String>)]
    pub op_films_dir: Option<Option<String>>,
    /// `OpenSpeakers` base URL.
    #[serde(deserialize_with = "some")]
    #[schema(value_type = Option<String>)]
    pub openspeakers_url: Option<Option<String>>,
    /// `OpenSpeakers` key (write-only).
    #[serde(deserialize_with = "some")]
    #[schema(value_type = Option<String>)]
    pub openspeakers_key: Option<Option<String>>,
    /// The mask service's base URL (AI masks).
    #[serde(deserialize_with = "some")]
    #[schema(value_type = Option<String>)]
    pub masks_url: Option<Option<String>>,
    /// The audio engine's gRPC address.
    #[serde(deserialize_with = "some")]
    #[schema(value_type = Option<String>)]
    pub audio_grpc_url: Option<Option<String>>,
    /// The folder shared with the audio engine, as cutroom sees it (absolute).
    #[serde(deserialize_with = "some")]
    #[schema(value_type = Option<String>)]
    pub audio_share_dir: Option<Option<String>>,
    /// The same folder as the audio engine sees it (absolute).
    #[serde(deserialize_with = "some")]
    #[schema(value_type = Option<String>)]
    pub audio_engine_share_dir: Option<Option<String>>,
    /// The `OpenTranscribe` backend's base URL.
    #[serde(deserialize_with = "some")]
    #[schema(value_type = Option<String>)]
    pub transcribe_backend_url: Option<Option<String>>,
    /// An `OpenTranscribe` service token (write-only).
    #[serde(deserialize_with = "some")]
    #[schema(value_type = Option<String>)]
    pub transcribe_backend_token: Option<Option<String>>,
    /// Editing cues on or off.
    pub cues_enabled: Option<bool>,
    /// Emotion among the cues on or off.
    pub cues_emotion: Option<bool>,
}

/// Tells "absent" (outer `None`, via `#[serde(default)]`) from "null" (`Some(None)`).
#[expect(clippy::option_option, reason = "a JSON merge patch has three cases: absent, null and a value")]
fn some<'de, D: Deserializer<'de>, T: Deserialize<'de>>(d: D) -> std::result::Result<Option<Option<T>>, D::Error> {
    Option::<T>::deserialize(d).map(Some)
}

/// A suite service whose connection the settings page can test.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, utoipa::ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum SuiteService {
    /// `OpenProcessor`.
    Openprocessor,
    /// Hearth.
    Hearth,
    /// The `OpenTranscribe` engine.
    Transcribe,
    /// `OpenSpeakers`.
    Openspeakers,
}

/// Where a test of a suite service goes, and with which key.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SuiteConnection {
    /// The address; `None` when none is typed or saved.
    pub url: Option<String>,
    /// The key, when there is one to send.
    pub key: Option<Secret>,
}

/// Every address a key is sent to, with that key or the file that holds it. The audio engine's gRPC address takes the
/// transcription keys too.
const KEYED_ADDRESSES: [(&str, &str); 9] = [
    ("openprocessor_url", "openprocessor_key"),
    ("openprocessor_url", "openprocessor_write_key"),
    ("hearth_url", "hearth_key"),
    ("transcribe_url", "transcribe_key"),
    ("audio_grpc_url", "transcribe_key"),
    ("transcribe_url", "transcribe_client_secret_file"),
    ("audio_grpc_url", "transcribe_client_secret_file"),
    ("openspeakers_url", "openspeakers_key"),
    ("transcribe_backend_url", "transcribe_backend_token"),
];

/// An address as two of them are compared: without spaces around it or a trailing slash, which change nothing.
fn tidy(address: &str) -> String {
    address.trim().trim_end_matches('/').to_owned()
}

/// The keys `changes` would leave behind at an address they were not saved with: each one in effect (`now`) whose
/// address changes while no key comes with it, as a change that removes it. A saved key must not follow a new address.
fn orphaned_keys(now: &serde_json::Value, changes: &[(String, serde_json::Value)]) -> Vec<(String, serde_json::Value)> {
    let address_of = |value: &serde_json::Value| value.as_str().map(tidy);
    let moves = |address: &str| changes.iter().any(|(k, v)| k == address && address_of(v) != address_of(&now[address]));
    KEYED_ADDRESSES
        .into_iter()
        .filter(|(address, key)| !now[*key].is_null() && !changes.iter().any(|(k, _)| k == key) && moves(address))
        .map(|(_, key)| (key.to_owned(), serde_json::Value::Null))
        .collect()
}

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
            openprocessor_write_key: seed.openprocessor_write_key.clone(),
            hearth_url: seed.hearth_url.clone(),
            hearth_key: seed.hearth_key.clone(),
            transcribe_url: seed.transcribe_url.clone(),
            transcribe_key: seed.transcribe_key.clone(),
            transcribe_client: seed.transcribe_client.clone(),
            transcribe_client_secret_file: seed.transcribe_client_secret_file.clone(),
            op_project: seed.op_project.clone(),
            op_films_dir: seed.op_films_dir.clone(),
            openspeakers_url: seed.openspeakers_url.clone(),
            openspeakers_key: seed.openspeakers_key.clone(),
            masks_url: seed.masks_url.clone(),
            audio_grpc_url: seed.audio_grpc_url.clone(),
            audio_share_dir: seed.audio_share_dir.clone(),
            audio_engine_share_dir: seed.audio_engine_share_dir.clone(),
            transcribe_backend_url: seed.transcribe_backend_url.clone(),
            transcribe_backend_token: seed.transcribe_backend_token.clone(),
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

    /// Checks and saves a change, then returns the settings in effect. An address that changes without its key takes
    /// the key in effect with it, the environment's included. It reads, then writes: the caller makes one change at a
    /// time, or a key could stay beside an address another change saves meanwhile.
    ///
    /// # Errors
    /// [`Error::Invalid`] for a bad URL or path; [`Error::Db`].
    pub async fn apply(store: &Store, config: &Config, patch: SettingsPatch) -> Result<Self> {
        let mut changes = patch.into_changes()?;
        if !changes.is_empty() {
            let now = serde_json::to_value(Self::load(store, config).await?)?;
            changes.extend(orphaned_keys(&now, &changes));
            store.write_settings(changes).await?;
        }
        Self::load(store, config).await
    }

    /// The connection a test of `service` uses: the typed address and key where given (`""` means none), else the
    /// saved ones.
    ///
    /// # Errors
    /// [`Error::Invalid`] for a bad address, or a new address that would get the saved key.
    pub fn connection(&self, service: SuiteService, url: Option<&str>, key: Option<&str>) -> Result<SuiteConnection> {
        let (saved_url, saved_key, field) = match service {
            SuiteService::Openprocessor => (&self.openprocessor_url, &self.openprocessor_key, "openprocessor_url"),
            SuiteService::Hearth => (&self.hearth_url, &self.hearth_key, "hearth_url"),
            SuiteService::Transcribe => (&self.transcribe_url, &self.transcribe_key, "transcribe_url"),
            SuiteService::Openspeakers => (&self.openspeakers_url, &self.openspeakers_key, "openspeakers_url"),
        };
        // The same comparison a save makes.
        let saved_url = saved_url.as_deref().map(tidy);
        let url = match url {
            Some(typed) => Some(tidy(typed)).filter(|u| !u.is_empty()),
            None => saved_url.clone(),
        };
        if let Some(url) = &url {
            check_url(field, url)?;
        }
        let key = match key {
            Some(typed) => Some(typed.trim()).filter(|k| !k.is_empty()).map(Secret::new),
            None if url.is_none() => None,
            None if url == saved_url => saved_key.clone(),
            None if saved_key.is_none() => None,
            None => {
                return Err(Error::Invalid(
                    "Type the key again to test a new address. A saved key is sent only to the address it was saved \
                     with."
                        .to_owned(),
                ));
            }
        };
        Ok(SuiteConnection { url, key })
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
            openprocessor_write_key_set: self.openprocessor_write_key.is_some(),
            hearth_url: self.hearth_url.clone(),
            hearth_key_set: self.hearth_key.is_some(),
            transcribe_url: self.transcribe_url.clone(),
            transcribe_key_set: self.transcribe_key.is_some(),
            transcribe_model: self.transcribe_model.clone().unwrap_or_else(|| DEFAULT_TRANSCRIBE_MODEL.to_owned()),
            transcribe_client: self.transcribe_client.clone(),
            transcribe_client_secret_set: self.transcribe_client_secret_file.is_some(),
            fcp_path_from: self.fcp_path_from.clone(),
            fcp_path_to: self.fcp_path_to.clone(),
            films_dir: self.films_dir(config).display().to_string(),
            op_project: self.op_project.clone(),
            op_films_dir: self.op_films_dir.clone(),
            openspeakers_url: self.openspeakers_url.clone(),
            openspeakers_key_set: self.openspeakers_key.is_some(),
            masks_url: self.masks_url.clone(),
            audio_grpc_url: self.audio_grpc_url.clone(),
            audio_share_dir: self.audio_share_dir.clone(),
            audio_engine_share_dir: self.audio_engine_share_dir.clone(),
            transcribe_backend_url: self.transcribe_backend_url.clone(),
            transcribe_backend_token_set: self.transcribe_backend_token.is_some(),
            cues_enabled: self.cues_enabled,
            cues_emotion: self.cues_emotion,
        }
    }
}

impl SettingsPatch {
    fn into_changes(self) -> Result<Vec<(String, serde_json::Value)>> {
        let fields: [Field; 21] = [
            ("openprocessor_url", self.openprocessor_url, Some(check_url)),
            ("openprocessor_key", self.openprocessor_key, None),
            ("openprocessor_write_key", self.openprocessor_write_key, None),
            ("hearth_url", self.hearth_url, Some(check_url)),
            ("hearth_key", self.hearth_key, None),
            ("transcribe_url", self.transcribe_url, Some(check_url)),
            ("transcribe_key", self.transcribe_key, None),
            ("transcribe_model", self.transcribe_model, None),
            ("fcp_path_from", self.fcp_path_from, Some(check_absolute)),
            ("fcp_path_to", self.fcp_path_to, Some(check_absolute)),
            ("films_dir", self.films_dir, Some(check_absolute)),
            ("op_project", self.op_project, Some(check_slug)),
            ("op_films_dir", self.op_films_dir, Some(check_absolute)),
            ("openspeakers_url", self.openspeakers_url, Some(check_url)),
            ("openspeakers_key", self.openspeakers_key, None),
            ("masks_url", self.masks_url, Some(check_url)),
            ("audio_grpc_url", self.audio_grpc_url, Some(check_url)),
            ("audio_share_dir", self.audio_share_dir, Some(check_absolute)),
            ("audio_engine_share_dir", self.audio_engine_share_dir, Some(check_absolute)),
            ("transcribe_backend_url", self.transcribe_backend_url, Some(check_url)),
            ("transcribe_backend_token", self.transcribe_backend_token, None),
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
        let switches = [("cues_enabled", self.cues_enabled), ("cues_emotion", self.cues_emotion)];
        out.extend(switches.into_iter().filter_map(|(key, on)| Some((key.to_owned(), serde_json::Value::Bool(on?)))));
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

fn check_slug(key: &str, value: &str) -> Result<()> {
    if safe_dotted_segment(value) {
        Ok(())
    } else {
        Err(Error::Invalid(format!("{key} must be a library id (letters, digits, - _ .)")))
    }
}

fn check_absolute(key: &str, value: &str) -> Result<()> {
    let bytes = value.as_bytes();
    // A Windows desktop's folders are `C:\...` (or `C:/...`).
    let drive =
        bytes.len() >= 3 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':' && matches!(bytes[2], b'\\' | b'/');
    if (value.starts_with('/') || drive) && !value.split(['/', '\\']).any(|part| part == "..") {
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
        assert!(bad(r#"{"op_project": "../x"}"#));
        let slug = |value: &str| !bad(&format!(r#"{{"op_project": "{value}"}}"#));
        for fine in ["a.b_c-9", &"a".repeat(128)] {
            assert!(slug(fine), "{fine}");
        }
        for refused in [".", "..", ".hidden", "a/b", "é", &"a".repeat(129)] {
            assert!(!slug(refused), "{refused}");
        }
        assert!(bad(r#"{"openspeakers_url": "speakers"}"#));
        assert!(!bad(r#"{"op_project": "family", "op_films_dir": "/library/films", "openspeakers_key": "k"}"#));
        assert!(!bad(r#"{"films_dir": "C:\\Users\\o\\Videos\\OpenCutRoom"}"#));
        assert!(bad(r#"{"films_dir": "C:\\a\\..\\b"}"#));
    }

    #[test]
    fn a_test_of_a_connection_takes_the_typed_values() {
        let saved = Settings {
            hearth_url: Some("http://hearth:8000".into()),
            hearth_key: Some(Secret::new("saved")),
            ..Settings::default()
        };
        let got = |url, key| saved.connection(SuiteService::Hearth, url, key);
        let with = |url: &str, key: Option<&str>| SuiteConnection { url: Some(url.into()), key: key.map(Secret::new) };

        assert_eq!(got(None, None).unwrap(), with("http://hearth:8000", Some("saved")));
        assert_eq!(got(Some(" http://hearth:8000/ "), None).unwrap(), with("http://hearth:8000", Some("saved")));
        assert_eq!(got(Some("http://other:1"), Some(" typed ")).unwrap(), with("http://other:1", Some("typed")));
        assert_eq!(got(None, Some("")).unwrap(), with("http://hearth:8000", None));
        assert_eq!(got(Some(""), None).unwrap(), SuiteConnection::default());
        // A saved key goes only to the address it was saved with.
        let moved = got(Some("http://elsewhere:1"), None).unwrap_err().to_string();
        assert!(moved.contains("Type the key again"), "{moved}");
        assert!(got(Some("ftp://x"), Some("k")).is_err());
        // Nothing saved: a typed address needs no key.
        let fresh = Settings::default().connection(SuiteService::Transcribe, Some("http://t:1"), None);
        assert_eq!(fresh.unwrap(), with("http://t:1", None));
        let speakers = Settings { openspeakers_url: Some("http://s:1".into()), ..Settings::default() };
        let speakers = speakers.connection(SuiteService::Openspeakers, None, None);
        assert_eq!(speakers.unwrap(), with("http://s:1", None));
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
    async fn a_saved_key_does_not_follow_a_new_address() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(&dir.path().join("s.sqlite")).await.unwrap();
        let config = config();
        let apply = async |change: serde_json::Value| {
            let patch: SettingsPatch = serde_json::from_value(change).unwrap();
            serde_json::to_value(Settings::apply(&store, &config, patch).await.unwrap()).unwrap()
        };
        // The key from the environment does not follow an address saved here either.
        let moved = apply(serde_json::json!({ "hearth_url": "http://elsewhere:1" })).await;
        assert!(moved["hearth_key"].is_null(), "{moved}");

        // Every address a key is sent to, with the key it takes there.
        for (address, key) in [
            ("openprocessor_url", "openprocessor_key"),
            ("openprocessor_url", "openprocessor_write_key"),
            ("hearth_url", "hearth_key"),
            ("transcribe_url", "transcribe_key"),
            ("audio_grpc_url", "transcribe_key"),
            ("openspeakers_url", "openspeakers_key"),
            ("transcribe_backend_url", "transcribe_backend_token"),
        ] {
            let set = serde_json::json!({ address: "http://a:1", key: "k" });
            assert_eq!(apply(set.clone()).await[key], "k", "{address}: set together");
            let same = apply(serde_json::json!({ address: " http://a:1/ " })).await;
            assert_eq!(same[key], "k", "{address}: the same address");
            let other = apply(serde_json::json!({ "films_dir": "/films" })).await;
            assert_eq!(other[key], "k", "{address}: another setting");
            assert!(apply(serde_json::json!({ address: "http://b:1" })).await[key].is_null(), "{address}: moved");
            let again = apply(serde_json::json!({ address: "http://c:1", key: "k2" })).await;
            assert_eq!(again[key], "k2", "{address}: moved with its key");
            // Removing the address first must not carry the key to the next one.
            assert!(apply(serde_json::json!({ address: null })).await[key].is_null(), "{address}: removed");
            apply(serde_json::json!({ key: "k" })).await;
            assert!(apply(serde_json::json!({ address: "http://d:1" })).await[key].is_null(), "{address}: added");
        }
    }

    #[tokio::test]
    async fn a_shared_engines_secret_file_does_not_follow_a_new_address() {
        let dir = tempfile::tempdir().unwrap();
        for address in ["transcribe_url", "audio_grpc_url"] {
            let store = Store::open(&dir.path().join(format!("{address}.sqlite"))).await.unwrap();
            let config = Config::from_lookup(|key| match key {
                "CUTROOM_ACCESS_TOKEN" => Some("t".into()),
                "CUTROOM_TRANSCRIBE_URL" => Some("http://ot-engine:8710".into()),
                "CUTROOM_TRANSCRIBE_CLIENT" => Some("opencutroom".into()),
                "CUTROOM_TRANSCRIBE_CLIENT_SECRET_FILE" => Some("/run/secrets/engine".into()),
                _ => None,
            })
            .unwrap();
            let before = Settings::load(&store, &config).await.unwrap();
            assert_eq!(before.transcribe_client.as_deref(), Some("opencutroom"));
            assert_eq!(before.transcribe_client_secret_file.as_deref(), Some("/run/secrets/engine"));
            let patch = serde_json::from_value(serde_json::json!({ address: "http://elsewhere:1" })).unwrap();
            let after = Settings::apply(&store, &config, patch).await.unwrap();
            assert_eq!(after.transcribe_client_secret_file, None, "{address}");
        }
    }

    #[tokio::test]
    async fn the_write_key_and_the_engine_client_are_shown_only_as_set_and_stay_with_their_address() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(&dir.path().join("s.sqlite")).await.unwrap();
        let config = Config::from_lookup(|key| match key {
            "CUTROOM_ACCESS_TOKEN" => Some("t".into()),
            "CUTROOM_OPENPROCESSOR_URL" => Some("http://op:8000".into()),
            "CUTROOM_OPENPROCESSOR_WRITE_KEY" => Some("op_write".into()),
            "CUTROOM_TRANSCRIBE_CLIENT" => Some("opencutroom".into()),
            "CUTROOM_TRANSCRIBE_CLIENT_SECRET_FILE" => Some("/run/secrets/engine".into()),
            _ => None,
        })
        .unwrap();
        let view = Settings::load(&store, &config).await.unwrap().view(&config);
        assert!(view.openprocessor_write_key_set && view.transcribe_client_secret_set);
        assert_eq!(view.transcribe_client.as_deref(), Some("opencutroom"));
        let shown = serde_json::to_string(&view).unwrap();
        assert!(!shown.contains("op_write") && !shown.contains("/run/secrets/engine"), "{shown}");
        let patch = serde_json::from_value(serde_json::json!({ "openprocessor_url": "http://elsewhere:1" })).unwrap();
        let after = Settings::apply(&store, &config, patch).await.unwrap();
        assert_eq!(after.openprocessor_write_key, None);
    }

    #[tokio::test]
    async fn the_mask_services_address_comes_from_the_environment_and_can_be_changed() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(&dir.path().join("s.sqlite")).await.unwrap();
        let config = Config::from_lookup(|key| match key {
            "CUTROOM_ACCESS_TOKEN" => Some("t".into()),
            "CUTROOM_MASKS_URL" => Some("http://masks:8000".into()),
            _ => None,
        })
        .unwrap();
        let change =
            |value: serde_json::Value| serde_json::from_value(serde_json::json!({ "masks_url": value })).unwrap();
        let first = Settings::load(&store, &config).await.unwrap().view(&config);
        assert_eq!(first.masks_url.as_deref(), Some("http://masks:8000"));
        assert!(Settings::apply(&store, &config, change("masks".into())).await.is_err());
        let moved = Settings::apply(&store, &config, change("http://elsewhere:1".into())).await.unwrap();
        assert_eq!(moved.masks_url.as_deref(), Some("http://elsewhere:1"));
        let off = Settings::apply(&store, &config, change(serde_json::Value::Null)).await.unwrap();
        assert_eq!(off.masks_url, None);
    }

    #[tokio::test]
    async fn cues_are_off_until_switched_on_and_the_token_stays_hidden() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(&dir.path().join("s.sqlite")).await.unwrap();
        let config = config();
        let first = Settings::load(&store, &config).await.unwrap();
        assert!(!first.cues_enabled && !first.cues_emotion);
        let patch: SettingsPatch = serde_json::from_str(
            r#"{"cues_enabled": true, "transcribe_backend_url": "http://ot:8080", "transcribe_backend_token": "otst_x"}"#,
        )
        .unwrap();
        let after = Settings::apply(&store, &config, patch).await.unwrap();
        assert!(after.cues_enabled && !after.cues_emotion);
        let view = after.view(&config);
        assert!(view.transcribe_backend_token_set);
        assert!(!serde_json::to_string(&view).unwrap().contains("otst_x"));
        let off: SettingsPatch = serde_json::from_str(r#"{"cues_enabled": false}"#).unwrap();
        assert!(!Settings::apply(&store, &config, off).await.unwrap().cues_enabled);
        assert!(serde_json::from_str::<SettingsPatch>(r#"{"cues_enabled": "yes"}"#).is_err());
    }
}
