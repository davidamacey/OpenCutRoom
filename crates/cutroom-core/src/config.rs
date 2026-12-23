//! `Config`: everything `cutroom` reads from its environment, once, at start.
//!
//! The names are the ones `docker-compose.yml`, `.env.example` and the `Dockerfile` set. Values that the settings page
//! can change later (suite addresses and keys, the local model) are only the first values here: [`crate::Settings`]
//! stored in the database wins once saved.

use std::fmt;
use std::path::PathBuf;

use crate::{Error, Result};

/// A value that must never reach a log: `Debug` and `Display` print `[hidden]`.
#[derive(Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(transparent)]
pub struct Secret(String);

impl Secret {
    /// Wraps a secret value.
    #[must_use]
    pub fn new(value: impl Into<String>) -> Self {
        Self(value.into())
    }

    /// The value itself, for the one place that sends it.
    #[must_use]
    pub fn expose(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for Secret {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("[hidden]")
    }
}

/// How the engine program is started.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EngineProgram {
    /// The source build: `node <scarlet>/apps/server/dist/cli.js`, run from the Scarlet tree (web build).
    Source {
        /// The Node binary.
        node: PathBuf,
        /// The Scarlet source tree at the pinned tag (`engine/.scarlet`).
        scarlet: PathBuf,
    },
    /// One self-contained program (Scarlet's SEA build, the desktop sidecar).
    Binary(PathBuf),
}

/// What `cutroom` reads from its environment.
#[derive(Clone, Debug)]
pub struct Config {
    /// Address the web build listens on (`CUTROOM_BIND`, default `0.0.0.0:5673`).
    pub bind: String,
    /// Writable data folder (`CUTROOM_DATA`, default `/data`): our database, the engine's library, the agent home.
    pub data_dir: PathBuf,
    /// The built Svelte page (`CUTROOM_STATIC`).
    pub static_dir: PathBuf,
    /// The engine program.
    pub engine: EngineProgram,
    /// The engine's loopback port (`CUTROOM_ENGINE_PORT`, default 4000; 0 picks a free one at start). A port that
    /// stays the same across engine restarts keeps the assistant host's pairing.
    pub engine_port: u16,
    /// The Scarlet source tree (`CUTROOM_SCARLET`), also used for the agent host and the stock skills.
    pub scarlet_dir: PathBuf,
    /// Node for the agent host (`CUTROOM_NODE`, default `node`).
    pub node: PathBuf,
    /// `cutroom-mcp`'s built entry (`CUTROOM_MCP`), given to the agent host as `SCARLET_MCP_CLI`.
    pub mcp_cli: Option<PathBuf>,
    /// Our skills folder (`CUTROOM_SKILLS`), merged with Scarlet's at start.
    pub skills_dir: Option<PathBuf>,
    /// Scarlet's sample project (`SCARLET_SAMPLE_DIR`, else the one in the Scarlet tree).
    pub sample_dir: PathBuf,
    /// The agent host's home (`SCARLET_HOME`, default `<data>/agent`).
    pub agent_home: PathBuf,
    /// Whether to run the assistant host (`CUTROOM_AGENT=off` turns it off).
    pub agent_enabled: bool,
    /// The Claude Code program (`CUTROOM_CLAUDE`, default `claude`).
    pub claude_bin: PathBuf,
    /// The one login password of the web build (`CUTROOM_PASSWORD`, at least 12 characters).
    pub password: Option<Secret>,
    /// Desktop build: a one-time token in the first URL replaces the login (`CUTROOM_ACCESS_TOKEN`).
    pub access_token: Option<Secret>,
    /// Folders the file browser may show, read-only (`CUTROOM_MEDIA_ROOTS`, comma separated).
    pub media_roots: Vec<PathBuf>,
    /// Finished films (`CUTROOM_FILMS_DIR`, default `<data>/films`). Never a photo folder.
    pub films_dir: PathBuf,
    /// Final Cut handoff folders (`CUTROOM_EXPORTS_DIR`, default `<data>/exports`).
    pub exports_dir: PathBuf,
    /// First values of the settings the page can change.
    pub seed: SeedSettings,
}

/// First values for [`crate::Settings`], from the environment.
#[derive(Clone, Debug, Default)]
pub struct SeedSettings {
    /// `CUTROOM_LOCAL_MODEL_URL`: an Anthropic-style local model (vLLM).
    pub local_model_url: Option<String>,
    /// `CUTROOM_LOCAL_MODEL_INPUTS`: `text` or `text,image`.
    pub local_model_inputs: Vec<String>,
    /// `CUTROOM_OPENPROCESSOR_URL`.
    pub openprocessor_url: Option<String>,
    /// `CUTROOM_OPENPROCESSOR_KEY`.
    pub openprocessor_key: Option<Secret>,
    /// `CUTROOM_HEARTH_URL`.
    pub hearth_url: Option<String>,
    /// `CUTROOM_HEARTH_KEY`.
    pub hearth_key: Option<Secret>,
    /// `CUTROOM_TRANSCRIBE_URL`: the `OpenTranscribe` engine.
    pub transcribe_url: Option<String>,
    /// `CUTROOM_TRANSCRIBE_KEY`.
    pub transcribe_key: Option<Secret>,
}

const MIN_PASSWORD: usize = 12;

impl Config {
    /// Reads the process environment.
    ///
    /// # Errors
    /// [`Error::Config`] when neither a password nor an access token is set, or the password is too short.
    pub fn from_env() -> Result<Self> {
        Self::from_lookup(|key| std::env::var(key).ok())
    }

    /// Reads configuration through `lookup`, so tests need not touch the process environment.
    ///
    /// # Errors
    /// As [`Config::from_env`].
    pub fn from_lookup(lookup: impl Fn(&str) -> Option<String>) -> Result<Self> {
        let get = |key: &str| lookup(key).map(|v| v.trim().to_owned()).filter(|v| !v.is_empty());
        let path_or = |key: &str, default: PathBuf| get(key).map_or(default, PathBuf::from);
        let data_dir = path_or("CUTROOM_DATA", PathBuf::from("/data"));
        let scarlet_dir = path_or("CUTROOM_SCARLET", PathBuf::from("/app/engine/.scarlet"));
        let node = path_or("CUTROOM_NODE", PathBuf::from("node"));
        let engine = match get("CUTROOM_ENGINE_BIN") {
            Some(bin) => EngineProgram::Binary(bin.into()),
            None => EngineProgram::Source { node: node.clone(), scarlet: scarlet_dir.clone() },
        };
        let engine_port = match get("CUTROOM_ENGINE_PORT") {
            Some(p) => p.parse().map_err(|_| Error::Config(format!("CUTROOM_ENGINE_PORT is not a port: {p}")))?,
            None => 4000,
        };
        let password = get("CUTROOM_PASSWORD").map(Secret::new);
        let access_token = get("CUTROOM_ACCESS_TOKEN").map(Secret::new);
        let config = Self {
            bind: get("CUTROOM_BIND").unwrap_or_else(|| "0.0.0.0:5673".to_owned()),
            static_dir: path_or("CUTROOM_STATIC", PathBuf::from("/app/static")),
            engine,
            engine_port,
            node,
            mcp_cli: get("CUTROOM_MCP").map(PathBuf::from),
            skills_dir: get("CUTROOM_SKILLS").map(PathBuf::from),
            sample_dir: path_or("SCARLET_SAMPLE_DIR", scarlet_dir.join("samples/first-project")),
            agent_home: path_or("SCARLET_HOME", data_dir.join("agent")),
            agent_enabled: get("CUTROOM_AGENT").is_none_or(|v| !matches!(v.as_str(), "off" | "0" | "false" | "no")),
            claude_bin: path_or("CUTROOM_CLAUDE", PathBuf::from("claude")),
            password,
            access_token,
            media_roots: get("CUTROOM_MEDIA_ROOTS")
                .map(|v| v.split(',').map(str::trim).filter(|s| !s.is_empty()).map(PathBuf::from).collect())
                .unwrap_or_default(),
            films_dir: path_or("CUTROOM_FILMS_DIR", data_dir.join("films")),
            exports_dir: path_or("CUTROOM_EXPORTS_DIR", data_dir.join("exports")),
            seed: SeedSettings {
                local_model_url: get("CUTROOM_LOCAL_MODEL_URL"),
                local_model_inputs: split_list(&get("CUTROOM_LOCAL_MODEL_INPUTS").unwrap_or_else(|| "text".to_owned())),
                openprocessor_url: get("CUTROOM_OPENPROCESSOR_URL"),
                openprocessor_key: get("CUTROOM_OPENPROCESSOR_KEY").map(Secret::new),
                hearth_url: get("CUTROOM_HEARTH_URL"),
                hearth_key: get("CUTROOM_HEARTH_KEY").map(Secret::new),
                transcribe_url: get("CUTROOM_TRANSCRIBE_URL"),
                transcribe_key: get("CUTROOM_TRANSCRIBE_KEY").map(Secret::new),
            },
            scarlet_dir,
            data_dir,
        };
        config.validate()?;
        Ok(config)
    }

    fn validate(&self) -> Result<()> {
        match (&self.password, &self.access_token) {
            (None, None) => Err(Error::Config("set CUTROOM_PASSWORD (web) or CUTROOM_ACCESS_TOKEN (desktop)".into())),
            (Some(p), _) if p.expose().chars().count() < MIN_PASSWORD => {
                Err(Error::Config(format!("CUTROOM_PASSWORD must be at least {MIN_PASSWORD} characters")))
            }
            _ => Ok(()),
        }
    }

    /// `cutroom`'s own database file.
    #[must_use]
    pub fn database_path(&self) -> PathBuf {
        self.data_dir.join("cutroom.sqlite")
    }

    /// The engine's data folder (`--data`): projects, media, renders, and its `access-token`.
    #[must_use]
    pub fn engine_data_dir(&self) -> PathBuf {
        self.data_dir.join("library")
    }

    /// Folder for files `cutroom` builds at start (merged skills, the transcribe adapter config).
    #[must_use]
    pub fn runtime_dir(&self) -> PathBuf {
        self.data_dir.join("cutroom")
    }
}

/// Splits `a, b,c` into trimmed, non-empty parts.
#[must_use]
pub fn split_list(value: &str) -> Vec<String> {
    value.split(',').map(str::trim).filter(|s| !s.is_empty()).map(str::to_owned).collect()
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use super::*;

    fn config(pairs: &[(&str, &str)]) -> Result<Config> {
        let map: HashMap<String, String> = pairs.iter().map(|(k, v)| ((*k).to_owned(), (*v).to_owned())).collect();
        Config::from_lookup(|k| map.get(k).cloned())
    }

    #[test]
    fn needs_a_password_or_an_access_token() {
        assert!(matches!(config(&[]), Err(Error::Config(_))));
        assert!(matches!(config(&[("CUTROOM_PASSWORD", "short")]), Err(Error::Config(_))));
        assert!(matches!(
            config(&[("CUTROOM_ACCESS_TOKEN", "t"), ("CUTROOM_ENGINE_PORT", "x")]),
            Err(Error::Config(_))
        ));
        assert!(config(&[("CUTROOM_PASSWORD", "twelve chars!")]).is_ok());
        assert!(config(&[("CUTROOM_ACCESS_TOKEN", "t")]).is_ok());
    }

    #[test]
    fn defaults_follow_the_data_folder() {
        let c = config(&[("CUTROOM_PASSWORD", "long enough pw"), ("CUTROOM_DATA", "/d")]).unwrap();
        assert_eq!(c.films_dir, PathBuf::from("/d/films"));
        assert_eq!(c.agent_home, PathBuf::from("/d/agent"));
        assert_eq!(c.engine_data_dir(), PathBuf::from("/d/library"));
        assert_eq!(c.seed.local_model_inputs, vec!["text"]);
        assert_eq!(c.engine_port, 4000);
        assert!(c.agent_enabled);
        assert!(matches!(c.engine, EngineProgram::Source { .. }));
    }

    #[test]
    fn reads_lists_and_switches() {
        let c = config(&[
            ("CUTROOM_ACCESS_TOKEN", "t"),
            ("CUTROOM_MEDIA_ROOTS", "/media, /more ,"),
            ("CUTROOM_LOCAL_MODEL_INPUTS", "text,image"),
            ("CUTROOM_AGENT", "off"),
            ("CUTROOM_ENGINE_BIN", "/bin/scarlet-engine"),
        ])
        .unwrap();
        assert_eq!(c.media_roots, vec![PathBuf::from("/media"), PathBuf::from("/more")]);
        assert_eq!(c.seed.local_model_inputs, vec!["text", "image"]);
        assert!(!c.agent_enabled);
        assert_eq!(c.engine, EngineProgram::Binary("/bin/scarlet-engine".into()));
    }

    #[test]
    fn secrets_never_print() {
        let c = config(&[("CUTROOM_PASSWORD", "a secret password")]).unwrap();
        assert!(!format!("{c:?}").contains("a secret password"));
    }
}
