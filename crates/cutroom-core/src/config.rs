//! `Config`: everything `cutroom` reads from its environment, once, at start.
//!
//! The names are the ones `docker-compose.yml`, `.env.example` and the `Dockerfile` set. Values that the settings page
//! can change later (suite addresses and keys, the local model) are only the first values here: [`crate::Settings`]
//! stored in the database wins once saved.

use std::fmt;
use std::path::{Path, PathBuf};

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

/// The `PostgreSQL` database an install keeps its own data in, in place of the `SQLite` files.
#[derive(Clone, Debug)]
pub struct DatabaseConfig {
    /// `CUTROOM_DB_HOST`: a name, an address, or the folder of a Unix socket.
    pub host: String,
    /// `CUTROOM_DB_PORT` (default 5432).
    pub port: u16,
    /// `CUTROOM_DB_NAME` (default `opencutroom`).
    pub name: String,
    /// `CUTROOM_DB_USER` (default `opencutroom`).
    pub user: String,
    /// `CUTROOM_DB_PASSWORD_FILE`: where the password was read from. The assistant must not read it.
    pub password_file: PathBuf,
    /// What that file holds.
    pub password: Secret,
}

impl DatabaseConfig {
    /// `None` without a host. The password comes from a file only, so it is in no environment.
    fn from_lookup(get: impl Fn(&str) -> Option<String>) -> Result<Option<Self>> {
        let Some(host) = get("CUTROOM_DB_HOST") else { return Ok(None) };
        let port = match get("CUTROOM_DB_PORT") {
            Some(p) => p.parse().map_err(|_| Error::Config(format!("CUTROOM_DB_PORT is not a port: {p}")))?,
            None => 5432,
        };
        let password_file = get("CUTROOM_DB_PASSWORD_FILE").map(PathBuf::from).ok_or_else(|| {
            Error::Config(
                "CUTROOM_DB_HOST needs CUTROOM_DB_PASSWORD_FILE, the file with the database password; \
                 ./setup-opencutroom.sh --database postgres makes both"
                    .into(),
            )
        })?;
        let password = read_secret_file(&password_file)
            .map_err(|e| Error::Config(format!("CUTROOM_DB_PASSWORD_FILE could not be read: {e}")))?;
        if password.is_empty() {
            return Err(Error::Config("the file CUTROOM_DB_PASSWORD_FILE names is empty".into()));
        }
        Ok(Some(Self {
            host,
            port,
            name: get("CUTROOM_DB_NAME").unwrap_or_else(|| "opencutroom".to_owned()),
            user: get("CUTROOM_DB_USER").unwrap_or_else(|| "opencutroom".to_owned()),
            password_file,
            password: Secret::new(password),
        }))
    }
}

/// What `cutroom` reads from its environment.
#[derive(Clone, Debug)]
pub struct Config {
    /// Address the web build listens on (`CUTROOM_BIND`, default `0.0.0.0:5673`).
    pub bind: String,
    /// Writable data folder (`CUTROOM_DATA`, default `/data`): our database, the engine's library, the agent home.
    pub data_dir: PathBuf,
    /// Where our own data is kept; `None` for `SQLite` files in the data folder.
    pub database: Option<DatabaseConfig>,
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
    /// `ffmpeg` for the sound jobs (`CUTROOM_FFMPEG`, default `ffmpeg` on `PATH`).
    pub ffmpeg: PathBuf,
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
    /// `CUTROOM_LOCAL_MODEL_INPUTS`: `text`, with `image` or `audio` after a comma.
    pub local_model_inputs: Vec<String>,
    /// `CUTROOM_OPENPROCESSOR_URL`.
    pub openprocessor_url: Option<String>,
    /// `CUTROOM_OPENPROCESSOR_KEY`.
    pub openprocessor_key: Option<Secret>,
    /// `CUTROOM_OPENPROCESSOR_WRITE_KEY`.
    pub openprocessor_write_key: Option<Secret>,
    /// `CUTROOM_HEARTH_URL`.
    pub hearth_url: Option<String>,
    /// `CUTROOM_HEARTH_KEY`.
    pub hearth_key: Option<Secret>,
    /// `CUTROOM_TRANSCRIBE_URL`: the `OpenTranscribe` engine.
    pub transcribe_url: Option<String>,
    /// `CUTROOM_TRANSCRIBE_KEY`.
    pub transcribe_key: Option<Secret>,
    /// `CUTROOM_TRANSCRIBE_CLIENT`: the name this app has as a client of a shared engine.
    pub transcribe_client: Option<String>,
    /// `CUTROOM_TRANSCRIBE_CLIENT_SECRET_FILE`: the file with that client's secret.
    pub transcribe_client_secret_file: Option<String>,
    /// `CUTROOM_TRANSCRIBE_BACKEND_URL`: the `OpenTranscribe` backend (voice context for editing cues).
    pub transcribe_backend_url: Option<String>,
    /// `CUTROOM_TRANSCRIBE_BACKEND_TOKEN`: an `OpenTranscribe` service token with `media:read`.
    pub transcribe_backend_token: Option<Secret>,
    /// `CUTROOM_OP_PROJECT`: the `OpenProcessor` library (project slug) finished films are ingested into.
    pub op_project: Option<String>,
    /// `CUTROOM_OP_FILMS_DIR`: the films folder as `OpenProcessor` sees it.
    pub op_films_dir: Option<String>,
    /// `CUTROOM_OPENSPEAKERS_URL`.
    pub openspeakers_url: Option<String>,
    /// `CUTROOM_OPENSPEAKERS_KEY`.
    pub openspeakers_key: Option<Secret>,
    /// `CUTROOM_MASKS_URL`: the service that finds and follows a subject (AI masks).
    pub masks_url: Option<String>,
    /// `CUTROOM_AUDIO_GRPC_URL`: the audio engine's gRPC address (default: the transcribe host, port 8711).
    pub audio_grpc_url: Option<String>,
    /// `CUTROOM_AUDIO_SHARE_DIR`: a folder shared with the audio engine, as cutroom sees it.
    pub audio_share_dir: Option<String>,
    /// `CUTROOM_AUDIO_ENGINE_SHARE_DIR`: the same folder as the audio engine sees it.
    pub audio_engine_share_dir: Option<String>,
    /// `ANTHROPIC_API_KEY`: the assistant's Anthropic key, first value only (web build).
    pub anthropic_key: Option<Secret>,
}

const MIN_PASSWORD: usize = 12;
/// Largest secret file read.
const MAX_SECRET_FILE: u64 = 64 * 1024;

/// Variables that may come from a `<NAME>_FILE` instead.
pub const SECRET_VARS: [&str; 9] = [
    "CUTROOM_PASSWORD",
    "CUTROOM_ACCESS_TOKEN",
    "CUTROOM_OPENPROCESSOR_KEY",
    "CUTROOM_OPENPROCESSOR_WRITE_KEY",
    "CUTROOM_HEARTH_KEY",
    "CUTROOM_TRANSCRIBE_KEY",
    "CUTROOM_TRANSCRIBE_BACKEND_TOKEN",
    "CUTROOM_OPENSPEAKERS_KEY",
    "ANTHROPIC_API_KEY",
];

/// A secret file's content, trimmed. The file must be a small regular file.
///
/// # Errors
/// When it is not, or cannot be read. The error never holds the content.
pub fn read_secret_file(path: &Path) -> std::io::Result<String> {
    let meta = std::fs::metadata(path)?;
    if !meta.is_file() || meta.len() > MAX_SECRET_FILE {
        return Err(std::io::Error::new(std::io::ErrorKind::InvalidData, "not a small regular file"));
    }
    Ok(std::fs::read_to_string(path)?.trim().to_owned())
}

impl Config {
    /// Reads the process environment. A secret can come from a file instead (Docker secrets): `<NAME>_FILE` holds
    /// the path of a file whose content is the value, so keys need not sit in the environment (review B12).
    ///
    /// # Errors
    /// [`Error::Config`] when neither a password nor an access token is set, the password is too short, or a
    /// `<NAME>_FILE` cannot be read.
    pub fn from_env() -> Result<Self> {
        let mut files = Vec::new();
        for name in SECRET_VARS {
            if let Some(path) = std::env::var_os(format!("{name}_FILE")) {
                let value = read_secret_file(Path::new(&path))
                    .map_err(|e| Error::Config(format!("{name}_FILE could not be read: {e}")))?;
                files.push((name, value));
            }
        }
        Self::from_lookup(|key| {
            files.iter().find(|(name, _)| *name == key).map(|(_, v)| v.clone()).or_else(|| std::env::var(key).ok())
        })
    }

    /// Reads configuration through `lookup`, so tests need not touch the process environment. With a database host it
    /// also reads the password file.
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
            database: DatabaseConfig::from_lookup(get)?,
            bind: get("CUTROOM_BIND").unwrap_or_else(|| "0.0.0.0:5673".to_owned()),
            static_dir: path_or("CUTROOM_STATIC", PathBuf::from("/app/static")),
            engine,
            engine_port,
            node,
            ffmpeg: path_or("CUTROOM_FFMPEG", PathBuf::from("ffmpeg")),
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
                openprocessor_write_key: get("CUTROOM_OPENPROCESSOR_WRITE_KEY").map(Secret::new),
                hearth_url: get("CUTROOM_HEARTH_URL"),
                hearth_key: get("CUTROOM_HEARTH_KEY").map(Secret::new),
                transcribe_url: get("CUTROOM_TRANSCRIBE_URL"),
                transcribe_key: get("CUTROOM_TRANSCRIBE_KEY").map(Secret::new),
                transcribe_client: get("CUTROOM_TRANSCRIBE_CLIENT"),
                transcribe_client_secret_file: get("CUTROOM_TRANSCRIBE_CLIENT_SECRET_FILE"),
                transcribe_backend_url: get("CUTROOM_TRANSCRIBE_BACKEND_URL"),
                transcribe_backend_token: get("CUTROOM_TRANSCRIBE_BACKEND_TOKEN").map(Secret::new),
                op_project: get("CUTROOM_OP_PROJECT"),
                op_films_dir: get("CUTROOM_OP_FILMS_DIR"),
                openspeakers_url: get("CUTROOM_OPENSPEAKERS_URL"),
                openspeakers_key: get("CUTROOM_OPENSPEAKERS_KEY").map(Secret::new),
                masks_url: get("CUTROOM_MASKS_URL"),
                audio_grpc_url: get("CUTROOM_AUDIO_GRPC_URL"),
                audio_share_dir: get("CUTROOM_AUDIO_SHARE_DIR"),
                audio_engine_share_dir: get("CUTROOM_AUDIO_ENGINE_SHARE_DIR"),
                anthropic_key: get("ANTHROPIC_API_KEY").map(Secret::new),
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

    /// The licence, NOTICE and third-party licence files, served at `/licenses`: the `licenses` folder beside the page
    /// (`/app/licenses` in the image, `resources/licenses` in the desktop app).
    #[must_use]
    pub fn licenses_dir(&self) -> PathBuf {
        self.static_dir.parent().unwrap_or(Path::new("/")).join("licenses")
    }

    /// `cutroom`'s own database file, when it keeps its data in `SQLite`.
    #[must_use]
    pub fn database_path(&self) -> PathBuf {
        self.data_dir.join("cutroom.sqlite")
    }

    /// The tool server's key file, when it keeps its keys in `SQLite`.
    #[must_use]
    pub fn tool_keys_path(&self) -> PathBuf {
        self.data_dir.join("tool_keys.sqlite")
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
    fn a_secret_file_is_read_trimmed_and_must_be_small() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("op_key");
        std::fs::write(&file, "op_secret\n").unwrap();
        assert_eq!(read_secret_file(&file).unwrap(), "op_secret");
        assert!(read_secret_file(dir.path()).is_err());
        std::fs::write(&file, vec![b'x'; 70 * 1024]).unwrap();
        assert!(read_secret_file(&file).is_err());
    }

    #[test]
    fn a_database_host_needs_its_password_in_a_file() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("db_password");
        std::fs::write(&file, "hidden from the log\n").unwrap();
        let file = file.to_str().unwrap();
        let with = |more: &[(&str, &str)]| config(&[&[("CUTROOM_ACCESS_TOKEN", "t")], more].concat());

        assert!(with(&[("CUTROOM_DB_PASSWORD_FILE", file)]).unwrap().database.is_none(), "no host is SQLite");
        let read = with(&[("CUTROOM_DB_HOST", "postgres"), ("CUTROOM_DB_PASSWORD_FILE", file)]).unwrap();
        assert!(!format!("{read:?}").contains("hidden from the log"));
        let database = read.database.unwrap();
        let DatabaseConfig { host, port, name, user, password, .. } = &database;
        assert_eq!(
            (host.as_str(), *port, name.as_str(), user.as_str()),
            ("postgres", 5432, "opencutroom", "opencutroom")
        );
        assert_eq!(password.expose(), "hidden from the log");

        // The plain form is not read, so the password is never in the environment by mistake.
        let plain = with(&[("CUTROOM_DB_HOST", "postgres"), ("CUTROOM_DB_PASSWORD", "in the open")]);
        assert!(plain.unwrap_err().to_string().contains("./setup-opencutroom.sh --database postgres"));
        std::fs::write(file, "\n").unwrap();
        let host = ("CUTROOM_DB_HOST", "postgres");
        for wrong in [
            [host, ("CUTROOM_DB_PASSWORD_FILE", file)],
            [host, ("CUTROOM_DB_PASSWORD_FILE", "/nowhere/db_password")],
            [host, ("CUTROOM_DB_PORT", "x")],
        ] {
            assert!(matches!(with(&wrong), Err(Error::Config(_))), "{wrong:?}");
        }
    }

    #[test]
    fn suite_and_assistant_seeds_are_read() {
        let c = config(&[
            ("CUTROOM_ACCESS_TOKEN", "t"),
            ("CUTROOM_OP_PROJECT", "family"),
            ("CUTROOM_OPENSPEAKERS_URL", "http://speakers:8000"),
            ("ANTHROPIC_API_KEY", "sk-ant-x"),
        ])
        .unwrap();
        assert_eq!(c.seed.op_project.as_deref(), Some("family"));
        assert_eq!(c.seed.openspeakers_url.as_deref(), Some("http://speakers:8000"));
        assert_eq!(c.seed.anthropic_key.as_ref().map(Secret::expose), Some("sk-ant-x"));
        assert!(!format!("{c:?}").contains("sk-ant-x"));
    }

    #[test]
    fn secrets_never_print() {
        let c = config(&[("CUTROOM_PASSWORD", "a secret password")]).unwrap();
        assert!(!format!("{c:?}").contains("a secret password"));
    }
}
