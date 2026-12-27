//! The assistant's models: a Claude subscription, an Anthropic API key, `OpenRouter`, a local model, Ollama and a
//! custom endpoint, set up from the settings page in the web build and the desktop app alike.
//!
//! [`Providers`] keeps the settings in `<data>/ai/providers.json` (0600; keys never leave it except to their own
//! provider), composes what Scarlet's assistant host is given ([`Providers::host_env`] and `agent.json`), runs the
//! Claude sign-in, tests each provider, and picks the default model by the privacy rule.
//!
//! Wiring in `cutroom-server` (the server lane owns it):
//!
//! ```text
//! let providers = Providers::open(ProvidersOptions { .. }).await?;
//! providers.write_agent_json().await?;                 // before the host first starts
//! launch.env_remove.extend(HOST_ENV_REMOVE.map(Into::into));
//! let (agent, _) = agent::spawn(launch, engine, providers.host_env(), shutdown);
//! let mut changes = providers.subscribe();             // one task: on each change
//! while changes.changed().await.is_ok() { agent.set_env(providers.host_env()); agent.restart(); }
//! ```
//!
//! Routes (bodies are this module's types; errors map by [`ProviderError::status`]):
//! `GET /api/assistant[?refresh=true]` → [`AssistantView`]; `PATCH /api/assistant` [`AssistantPatch`] →
//! [`AssistantView`]; `POST /api/assistant/check` [`CheckRequest`] → [`ProviderCheck`];
//! `POST /api/assistant/claude-login` [`LoginAction`] → `LoginView | null`.

mod check;
mod compose;
mod config;
mod detect;
mod files;
mod local;
mod login;
mod privacy;
mod proxy;
mod view;

use std::collections::BTreeMap;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use cutroom_core::net::Clients;
use serde_json::Value;
use tokio::sync::watch;

pub use check::MAX_MODELS;
pub use compose::HOST_ENV_REMOVE;
pub use config::{AgentId, ClaudeAuth, HaikuCompaction, ModelChoice, ModelInput, Seed};
pub use detect::{CliId, SignInKind};
pub use login::{LoginAction, LoginState, LoginView};
pub use privacy::DefaultReason;
pub use proxy::model_proxy;
pub use view::{
    AssistantPatch, AssistantView, CheckRequest, ClaudePatch, ClaudeView, CliView, CustomPatch, CustomView,
    DefaultOption, DefaultView, KeyPatch, KeyView, KeyedPatch, LocalModelPatch, LocalModelSettings, LocalPatch,
    LocalView, ModelInfo, OllamaView, OpenRouterView, ProviderCheck, ProviderId, UrlPatch,
};

use check::Endpoints;
use compose::ClaudeHome;
use config::AiConfig;
use detect::{ClaudeStatus, Found, Search};
use local::LocalConfig;
use login::{ClaudeLogin, LoginCommand};

/// Where npm puts a global program in the image (Dockerfile, `CLAUDE_CODE_VERSION`).
const IMAGE_GLOBAL_BIN: &str = "/usr/local/";

/// How long a found program list stays fresh.
const DETECT_FRESH: Duration = Duration::from_secs(30);

/// What went wrong with a provider setting or action.
#[derive(Debug, thiserror::Error)]
pub enum ProviderError {
    /// The change or request is not acceptable (HTTP 400); the message says why, in plain words.
    #[error("{0}")]
    Invalid(String),
    /// Not now: no sign-in is waiting for a code (HTTP 409).
    #[error("{0}")]
    Conflict(String),
    /// A program or service is missing or did not answer (HTTP 503).
    #[error("{0}")]
    Unavailable(String),
    /// A settings file could not be read or written (HTTP 500). The path is for the log, not the page.
    #[error("{path}: {source}")]
    Io {
        /// The file.
        path: PathBuf,
        /// The cause.
        #[source]
        source: std::io::Error,
    },
}

impl ProviderError {
    /// The HTTP status for this error.
    #[must_use]
    pub fn status(&self) -> u16 {
        match self {
            Self::Invalid(_) => 400,
            Self::Conflict(_) => 409,
            Self::Unavailable(_) => 503,
            Self::Io { .. } => 500,
        }
    }

    /// The error code for `{"error":{"code","message"}}`.
    #[must_use]
    pub fn code(&self) -> &'static str {
        match self {
            Self::Invalid(_) => "invalid",
            Self::Conflict(_) => "conflict",
            Self::Unavailable(_) => "unavailable",
            Self::Io { .. } => "storage",
        }
    }

    /// The message for the page: never a path.
    #[must_use]
    pub fn public_message(&self) -> String {
        match self {
            Self::Io { .. } => "The assistant settings could not be saved or read.".into(),
            other => other.to_string(),
        }
    }
}

/// Which build this is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    /// The Docker web app: Claude Code's sign-in lives in `<dir>/claude`.
    Web,
    /// The Tauri app: the owner's own Claude Code sign-in and programs.
    Desktop,
}

/// Where things are.
#[derive(Clone, Debug)]

pub struct ProvidersOptions {
    /// The folder for `providers.json` (and, in the web build, Claude Code's sign-in): `<data>/ai`.
    pub dir: PathBuf,
    /// Scarlet's `agent.json` (`$SCARLET_HOME/agent.json`).
    pub agent_json: PathBuf,
    /// Claude Code (a name on `PATH` or a path; `CUTROOM_CLAUDE`).
    pub claude_program: PathBuf,
    /// Web or desktop.
    pub mode: Mode,
    /// First values from the environment.
    pub seed: Seed,
    /// Where the host reaches the local model: the modalities proxy's loopback address, if one runs.
    pub local_proxy: Option<String>,
    /// `PATH` to find programs on; `None` uses cutroom's own. The desktop app passes the login shell's.
    pub search_path: Option<OsString>,
    /// The owner's home folder (for `~/.opencode/bin`).
    pub home: Option<PathBuf>,
}

/// The local model the modalities proxy forwards to.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LocalModelTarget {
    /// The server's address, without `/v1`.
    pub url: String,
    /// What to list as a model's `input_modalities` when it lists none and has none of its own.
    pub inputs: Vec<ModelInput>,
    /// The context of a model without a size of its own, when the owner gave one.
    pub context_tokens: Option<u32>,
    /// The models with settings of their own, by id.
    pub models: BTreeMap<String, LocalModelSettings>,
}

struct Detected {
    at: Instant,
    revision: u64,
    clis: Vec<Found>,
    claude: ClaudeStatus,
}

struct Inner {
    options: ProvidersOptions,
    file: PathBuf,
    claude_dir: PathBuf,
    config: Mutex<AiConfig>,
    writes: tokio::sync::Mutex<()>,
    detected: tokio::sync::Mutex<Option<Detected>>,
    http: Clients,
    endpoints: Endpoints,
    login: ClaudeLogin,
    revision: Arc<watch::Sender<u64>>,
}

/// The assistant's providers. Cheap to clone.
#[derive(Clone)]
pub struct Providers(Arc<Inner>);

async fn blocking<T: Send + 'static>(
    path: &Path,
    work: impl FnOnce() -> Result<T, ProviderError> + Send + 'static,
) -> Result<T, ProviderError> {
    tokio::task::spawn_blocking(work)
        .await
        .map_err(|e| ProviderError::Io { path: path.to_path_buf(), source: std::io::Error::other(e.to_string()) })?
}

fn parse<T: serde::de::DeserializeOwned>(path: &Path, bytes: &[u8]) -> Result<T, ProviderError> {
    serde_json::from_slice(bytes).map_err(|e| ProviderError::Io {
        path: path.to_path_buf(),
        source: std::io::Error::new(std::io::ErrorKind::InvalidData, e),
    })
}

impl Providers {
    /// Reads the saved settings (or starts from `options.seed`).
    ///
    /// # Errors
    /// [`ProviderError::Io`] when the file can't be read or is not valid; [`ProviderError::Unavailable`] when the
    /// HTTP client can't be built.
    pub async fn open(options: ProvidersOptions) -> Result<Self, ProviderError> {
        let file = options.dir.join("providers.json");
        let seed = options.seed.clone();
        let path = file.clone();
        let config = blocking(&file, move || match files::read(&path)? {
            Some(bytes) => Ok(parse::<AiConfig>(&path, &bytes)?.with_environment(&seed)),
            None => Ok(AiConfig::seeded(&seed)),
        })
        .await?;
        let http = check::clients().map_err(|_| ProviderError::Unavailable("No HTTP client.".into()))?;
        let (revision, _) = watch::channel(0);
        let revision = Arc::new(revision);
        Ok(Self(Arc::new(Inner {
            claude_dir: options.dir.join("claude"),
            options,
            file,
            config: Mutex::new(config),
            writes: tokio::sync::Mutex::new(()),
            detected: tokio::sync::Mutex::new(None),
            http,
            endpoints: Endpoints::default(),
            login: ClaudeLogin::new(Arc::clone(&revision)),
            revision,
        })))
    }

    fn config(&self) -> AiConfig {
        self.0.config.lock().unwrap_or_else(PoisonError::into_inner).clone()
    }

    fn claude_home(&self) -> ClaudeHome<'_> {
        match self.0.options.mode {
            Mode::Web => ClaudeHome::Data(&self.0.claude_dir),
            Mode::Desktop => ClaudeHome::Own,
        }
    }

    fn search(&self) -> Search {
        Search {
            path: self.0.options.search_path.clone().or_else(|| std::env::var_os("PATH")).unwrap_or_default(),
            home: self.0.options.home.clone(),
            claude: self.0.options.claude_program.clone(),
        }
    }

    fn bump(&self) {
        self.0.revision.send_modify(|r| *r = r.wrapping_add(1));
    }

    /// Changes each time the assistant host must restart to see the settings (a save, a sign-in, a sign-out).
    #[must_use]
    pub fn subscribe(&self) -> watch::Receiver<u64> {
        self.0.revision.subscribe()
    }

    /// The assistant host's extra environment (give it to the host launcher; never log it: it holds a key).
    #[must_use]
    pub fn host_env(&self) -> Vec<(String, String)> {
        let mut env = compose::host_env(&self.config(), &self.claude_home());
        env.extend(self.path_with_claude().map(|path| ("PATH".to_owned(), path)));
        env
    }

    /// The host's search path with the folder of a `claude` named by its path put first: the host looks the program
    /// up by name, and a mounted one (`/opt/claude/claude`) is on no path. `None` leaves the path as it is.
    fn path_with_claude(&self) -> Option<String> {
        let program = &self.0.options.claude_program;
        let folder = program.parent().filter(|_| program.is_absolute())?;
        let search = self.search().path;
        if std::env::split_paths(&search).any(|entry| entry == folder) {
            return None;
        }
        let entries = std::iter::once(folder.to_path_buf()).chain(std::env::split_paths(&search));
        std::env::join_paths(entries).ok()?.into_string().ok()
    }

    /// The local model the modalities proxy forwards to, when one is set up and on.
    #[must_use]
    pub fn local_model(&self) -> Option<LocalModelTarget> {
        let config = self.config();
        let url = config.local.url.filter(|_| config.local.enabled)?;
        let LocalConfig { inputs, context_tokens, models, .. } = config.local;
        Some(LocalModelTarget { url, inputs, context_tokens, models })
    }

    /// Writes our `providers` and `models` into `agent.json`, keeping the host's own fields.
    ///
    /// # Errors
    /// [`ProviderError::Io`] when the file can't be read, isn't a JSON object, or can't be written.
    pub async fn write_agent_json(&self) -> Result<(), ProviderError> {
        let _turn = self.0.writes.lock().await;
        self.write_agent_json_for(self.config()).await
    }

    async fn write_agent_json_for(&self, config: AiConfig) -> Result<(), ProviderError> {
        let path = self.0.options.agent_json.clone();
        let proxy = self.0.options.local_proxy.clone();
        let target = path.clone();
        blocking(&path, move || {
            let existing = match files::read(&target)? {
                Some(bytes) => parse::<Value>(&target, &bytes)?,
                None => Value::Null,
            };
            let file = compose::agent_json(existing, &config, proxy.as_deref())?;
            let mut text = serde_json::to_vec_pretty(&file).unwrap_or_default();
            text.push(b'\n');
            files::write(&target, &text)
        })
        .await
    }

    /// Saves a change, rewrites `agent.json`, and asks for a host restart.
    ///
    /// # Errors
    /// [`ProviderError::Invalid`] for a change that breaks a rule (nothing is saved then); [`ProviderError::Io`]
    /// when a file can't be written.
    pub async fn update(&self, patch: AssistantPatch) -> Result<AssistantView, ProviderError> {
        let turn = self.0.writes.lock().await;
        let current = self.config();
        let next = current.patched(patch)?;
        if next != current {
            let file = self.0.file.clone();
            let mut bytes = serde_json::to_vec_pretty(&next).unwrap_or_default();
            bytes.push(b'\n');
            let target = file.clone();
            // First what can fail for the file's own content; a start writes it again from the saved settings.
            self.write_agent_json_for(next.clone()).await?;
            blocking(&file, move || files::write(&target, &bytes)).await?;
            *self.0.config.lock().unwrap_or_else(PoisonError::into_inner) = next;
            self.bump();
        }
        drop(turn);
        Ok(self.view(false).await)
    }

    /// Programs and Claude Code's sign-in, asked again when stale, after a change, or on `refresh`.
    async fn detected(&self, refresh: bool) -> (Vec<Found>, ClaudeStatus) {
        let mut slot = self.0.detected.lock().await;
        let revision = *self.0.revision.borrow();
        if let Some(d) = slot.as_ref().filter(|d| !refresh && d.revision == revision && d.at.elapsed() < DETECT_FRESH) {
            return (d.clis.clone(), d.claude.clone());
        }
        let search = self.search();
        let clis = detect::find_all(&search, &compose::plain_env()).await;
        let claude_program = clis.iter().find(|f| f.id == CliId::Claude).and_then(|f| f.program.clone());
        let claude = match &claude_program {
            Some(program) => {
                detect::claude_status(program, &compose::status_env(&self.config(), &self.claude_home())).await
            }
            None => ClaudeStatus::default(),
        };
        *slot = Some(Detected { at: Instant::now(), revision, clis: clis.clone(), claude: claude.clone() });
        (clis, claude)
    }

    /// What the settings page shows.
    pub async fn view(&self, refresh: bool) -> AssistantView {
        let (clis, claude) = self.detected(refresh).await;
        let config = self.config();
        let found = |id: CliId| clis.iter().find(|f| f.id == id);
        let claude_found = found(CliId::Claude);
        let installed = claude_found.is_some_and(|f| f.program.is_some());
        let ready = privacy::claude_ready(&config, installed, claude.signed_in);
        let (choice, reason) = privacy::default_model(&config, ready);
        let desktop = self.0.options.mode == Mode::Desktop;
        AssistantView {
            claude: ClaudeView {
                installed,
                version: claude_found.and_then(|f| f.version.clone()),
                signed_in: claude.signed_in,
                signed_in_with: claude.kind,
                plan: claude.plan,
                uses: config.claude.uses,
                token_set: config.claude.token.is_some(),
                compact_tokens: config.claude.compact_tokens,
                haiku_compaction: config.claude.haiku_compaction,
                login: self.0.login.view(),
            },
            anthropic: KeyView {
                key_set: config.anthropic_key().is_some(),
                from_env: config.saved_anthropic_key.is_none() && config.env_anthropic_key.is_some(),
            },
            openrouter: OpenRouterView { key_set: config.openrouter.key.is_some(), enabled: config.openrouter.enabled },
            local: LocalView {
                url: config.local.url.clone(),
                model: config.local.model.clone(),
                inputs: config.local.inputs.clone(),
                enabled: config.local.enabled,
                context_tokens: config.local.context_tokens,
                compact_tokens: config.local.compact_tokens,
                models: config.local.models.clone(),
            },
            ollama: OllamaView { url: config.ollama.url.clone(), enabled: config.ollama.enabled },
            custom: CustomView {
                url: config.custom.url.clone(),
                key_set: config.custom.key.is_some(),
                enabled: config.custom.enabled,
            },
            clis: CliId::ALL
                .iter()
                .map(|&id| CliView {
                    id,
                    installed: found(id).is_some_and(|f| f.program.is_some()),
                    version: found(id).and_then(|f| f.version.clone()),
                    // Built into the image only when the image was built with it (CLAUDE_CODE_VERSION); the
                    // published image has none, and a mounted one (docker-compose.claude.yml) is the user's own.
                    bundled: id == CliId::Claude
                        && !desktop
                        && found(id)
                            .and_then(|f| f.program.as_deref())
                            .is_some_and(|p| p.starts_with(IMAGE_GLOBAL_BIN)),
                })
                .collect(),
            default_model: DefaultView {
                local: choice.as_ref().is_some_and(|c| privacy::is_local(c.agent, &config)),
                choice,
                reason,
                owner_choice: config.default_model.clone(),
                options: privacy::options(&config, ready),
            },
            desktop,
        }
    }

    /// Tests one provider with the request's typed values, else what is saved. Saves nothing.
    ///
    /// # Errors
    /// [`ProviderError::Invalid`] for typed values a save would refuse.
    pub async fn check(&self, request: CheckRequest) -> Result<ProviderCheck, ProviderError> {
        let provider = request.provider;
        let config = self.config().candidate(&request)?;
        if provider == ProviderId::Claude {
            let (clis, status) = self.detected(true).await;
            let installed = clis.iter().any(|f| f.id == CliId::Claude && f.program.is_some());
            let ready = privacy::claude_ready(&config, installed, status.signed_in);
            let message = if !installed {
                Some("Claude Code is not installed.".to_owned())
            } else if !ready {
                Some(match config.claude.uses {
                    ClaudeAuth::Subscription => "Claude Code is not signed in.".to_owned(),
                    ClaudeAuth::ApiKey => "No API key is saved.".to_owned(),
                })
            } else {
                None
            };
            return Ok(ProviderCheck {
                provider,
                configured: installed,
                reachable: installed,
                signed_in: installed.then_some(ready),
                models: Vec::new(),
                message,
            });
        }
        Ok(check::check(&self.0.http, &self.0.endpoints, &config, provider).await)
    }

    /// Runs a Claude sign-in action; answers the sign-in as it is now (`None` after a sign-out).
    ///
    /// # Errors
    /// [`ProviderError::Unavailable`] when Claude Code is missing or could not sign out; [`ProviderError::Conflict`]
    /// for a code with no sign-in waiting; [`ProviderError::Invalid`] for an empty code.
    pub async fn login(&self, action: LoginAction) -> Result<Option<LoginView>, ProviderError> {
        let program = self
            .search()
            .locate(CliId::Claude)
            .await
            .ok_or_else(|| ProviderError::Unavailable("Claude Code is not installed.".into()))?;
        let home = self.claude_home();
        match action {
            LoginAction::Start => {
                if let ClaudeHome::Data(dir) = &home {
                    let dir = dir.to_path_buf();
                    let target = dir.clone();
                    blocking(&dir, move || {
                        std::fs::create_dir_all(&target)
                            .map_err(|source| ProviderError::Io { path: target.clone(), source })
                    })
                    .await?;
                }
                let command = LoginCommand {
                    program,
                    sign_in_env: compose::sign_in_env(&home),
                    status_env: compose::status_env(&self.config(), &home),
                };
                self.0.login.start(&command).map(Some)
            }
            LoginAction::Code { code } => self.0.login.code(&code).await.map(Some),
            LoginAction::Cancel => Ok(self.0.login.cancel()),
            LoginAction::SignOut => {
                self.0.login.sign_out(&program, &compose::sign_in_env(&home)).await?;
                Ok(None)
            }
        }
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use cutroom_core::Secret;
    use serde_json::json;
    use std::os::unix::fs::PermissionsExt;

    async fn open(dir: &Path, mode: Mode) -> Providers {
        open_seeded(dir, mode, Seed::default()).await
    }

    #[expect(clippy::unwrap_used, reason = "a test fixture")]
    async fn open_with(dir: &Path, claude_program: PathBuf, search_path: &str) -> Providers {
        Providers::open(ProvidersOptions {
            dir: dir.join("ai"),
            agent_json: dir.join("agent").join("agent.json"),
            claude_program,
            mode: Mode::Web,
            seed: Seed::default(),
            local_proxy: None,
            search_path: Some(search_path.into()),
            home: None,
        })
        .await
        .unwrap()
    }

    #[expect(clippy::unwrap_used, reason = "a test fixture")]
    async fn open_seeded(dir: &Path, mode: Mode, seed: Seed) -> Providers {
        Providers::open(ProvidersOptions {
            dir: dir.join("ai"),
            agent_json: dir.join("agent").join("agent.json"),
            claude_program: dir.join("bin").join("claude"),
            mode,
            seed,
            local_proxy: Some("http://127.0.0.1:4002".into()),
            search_path: Some(dir.join("bin").into_os_string()),
            home: None,
        })
        .await
        .unwrap()
    }

    /// The host looks `claude` up by name, so a program named by its path must be on the path it searches.
    #[tokio::test]
    async fn the_host_searches_the_folder_of_a_claude_named_by_its_path() {
        let dir = tempfile::tempdir().unwrap();
        let path = |providers: &Providers| providers.host_env().into_iter().find(|(name, _)| name == "PATH");

        let mounted = open_with(dir.path(), dir.path().join("mounted/claude"), "/usr/bin:/bin").await;
        let wanted = format!("{}:/usr/bin:/bin", dir.path().join("mounted").display());
        assert_eq!(path(&mounted).map(|(_, value)| value), Some(wanted));

        // A plain name is looked up on the path as it is, and a folder already there is not added again.
        assert_eq!(path(&open_with(dir.path(), "claude".into(), "/usr/bin").await), None);
        assert_eq!(path(&open_with(dir.path(), "/usr/bin/claude".into(), "/usr/bin:/bin").await), None);
    }

    #[tokio::test]
    async fn a_saved_key_is_never_in_the_view_and_the_files_are_private() {
        let dir = tempfile::tempdir().unwrap();
        let providers = open(dir.path(), Mode::Web).await;
        let mut changes = providers.subscribe();
        let patch: AssistantPatch = serde_json::from_value(json!({
            "openrouter": {"key": "sk-or-v1-secret"},
            "anthropic": {"key": "sk-ant-secret"},
            "local": {"url": "http://gpu:8000/v1", "model": "glimmer"}
        }))
        .unwrap();
        let view = providers.update(patch).await.unwrap();
        let text = serde_json::to_string(&view).unwrap();
        assert!(!text.contains("secret"), "{text}");
        assert!(view.openrouter.key_set && view.anthropic.key_set);
        assert_eq!(view.default_model.reason, DefaultReason::Local);
        assert!(view.default_model.local);
        assert!(changes.has_changed().unwrap());
        changes.borrow_and_update();

        for file in [dir.path().join("ai/providers.json"), dir.path().join("agent/agent.json")] {
            assert_eq!(std::fs::metadata(&file).unwrap().permissions().mode() & 0o777, 0o600, "{file:?}");
        }
        let agent: Value =
            serde_json::from_slice(&std::fs::read(dir.path().join("agent/agent.json")).unwrap()).unwrap();
        assert_eq!(agent["providers"]["lmstudio"]["url"], "http://127.0.0.1:4002");
        assert_eq!(agent["providers"]["openrouter"]["apiKey"], "sk-or-v1-secret");
        assert_eq!(
            providers.local_model(),
            Some(LocalModelTarget {
                url: "http://gpu:8000".into(),
                inputs: vec![ModelInput::Text],
                ..LocalModelTarget::default()
            })
        );

        // Nothing changed: no restart.
        providers.update(AssistantPatch::default()).await.unwrap();
        assert!(!changes.has_changed().unwrap());

        // A new start reads what was saved.
        let again = open(dir.path(), Mode::Web).await;
        assert!(again.view(false).await.openrouter.key_set);
    }

    /// Looking along `PATH` reads the disk, so it belongs on the blocking pool: with that pool's one thread taken, a
    /// sign-in action has to wait for it.
    #[test]
    fn looking_for_claude_is_done_off_the_async_threads() {
        let runtime =
            tokio::runtime::Builder::new_current_thread().enable_all().max_blocking_threads(1).build().unwrap();
        runtime.block_on(async {
            let dir = tempfile::tempdir().unwrap();
            let program = dir.path().join("bin/claude");
            std::fs::create_dir_all(dir.path().join("bin")).unwrap();
            std::fs::write(&program, "#!/bin/sh\n").unwrap();
            std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755)).unwrap();
            let providers = open(dir.path(), Mode::Web).await;
            let (release, held) = std::sync::mpsc::channel::<()>();
            let busy = tokio::task::spawn_blocking(move || held.recv());
            let mut login = std::pin::pin!(providers.login(LoginAction::Cancel));
            let finished = tokio::select! {
                biased;
                _ = &mut login => true,
                () = std::future::ready(()) => false,
            };
            assert!(!finished, "the program was looked for on the async thread");
            release.send(()).unwrap();
            busy.await.unwrap().unwrap();
            login.await.unwrap();
        });
    }

    #[tokio::test]
    async fn a_refused_change_saves_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let providers = open(dir.path(), Mode::Web).await;
        let patch: AssistantPatch =
            serde_json::from_value(json!({"custom": {"url": "http://gpu:8000", "key": "k"}})).unwrap();
        let err = providers.update(patch).await.unwrap_err();
        assert_eq!(err.status(), 400);
        assert!(!dir.path().join("ai/providers.json").exists());
    }

    #[tokio::test]
    async fn the_web_build_keeps_claudes_sign_in_in_its_data_and_the_desktop_does_not() {
        let dir = tempfile::tempdir().unwrap();
        let web = open(dir.path(), Mode::Web).await;
        let claude_dir = dir.path().join("ai/claude").to_string_lossy().into_owned();
        assert!(web.host_env().contains(&("CLAUDE_CONFIG_DIR".into(), claude_dir)));
        let desktop = open(dir.path(), Mode::Desktop).await;
        assert!(desktop.host_env().iter().all(|(k, _)| k != "CLAUDE_CONFIG_DIR"));
        let view = desktop.view(false).await;
        assert!(view.desktop && !view.claude.installed);
        assert!(view.clis.iter().all(|c| !c.bundled));
    }

    #[tokio::test]
    async fn a_claude_outside_the_images_own_folder_is_not_called_included() {
        let dir = tempfile::tempdir().unwrap();
        let web = open(dir.path(), Mode::Web).await;
        let view = web.view(false).await;
        assert!(!view.desktop);
        assert!(view.clis.iter().all(|c| !c.bundled), "{:?}", view.clis);
    }

    #[tokio::test]
    async fn an_agent_json_that_is_not_an_object_is_left_alone() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("agent")).unwrap();
        std::fs::write(dir.path().join("agent/agent.json"), "[1]").unwrap();
        let providers = open(dir.path(), Mode::Web).await;
        assert!(providers.write_agent_json().await.is_err());
        assert_eq!(std::fs::read_to_string(dir.path().join("agent/agent.json")).unwrap(), "[1]");
    }

    /// What cannot reach the assistant host is not kept either, so saving the same values again does the work again.
    #[tokio::test]
    async fn a_save_that_could_not_reach_the_host_is_done_when_it_is_saved_again() {
        let dir = tempfile::tempdir().unwrap();
        let agent_json = dir.path().join("agent/agent.json");
        std::fs::create_dir_all(dir.path().join("agent")).unwrap();
        std::fs::write(&agent_json, "[1]").unwrap();
        let providers = open(dir.path(), Mode::Web).await;
        let mut changes = providers.subscribe();
        let patch: AssistantPatch = serde_json::from_value(json!({"openrouter": {"key": "sk-or-new"}})).unwrap();
        providers.update(patch.clone()).await.unwrap_err();

        std::fs::write(&agent_json, "{}").unwrap();
        providers.update(patch).await.unwrap();
        let agent: Value = serde_json::from_slice(&std::fs::read(&agent_json).unwrap()).unwrap();
        assert_eq!(agent["providers"]["openrouter"]["apiKey"], "sk-or-new");
        assert!(changes.has_changed().unwrap(), "the assistant host was not told to restart");
        changes.borrow_and_update();
    }

    /// Settings saved without a key, then `ANTHROPIC_API_KEY` added and the app restarted (the live stack).
    #[tokio::test]
    async fn the_environments_key_is_used_while_none_is_saved() {
        let dir = tempfile::tempdir().unwrap();
        let first = open(dir.path(), Mode::Web).await;
        let patch = serde_json::from_value(json!({"claude": {"uses": "api_key"}})).unwrap();
        first.update(patch).await.unwrap();

        let seed = Seed { anthropic_key: Some(Secret::new("sk-ant-env")), ..Seed::default() };
        let again = open_seeded(dir.path(), Mode::Web, seed).await;
        let view = serde_json::to_value(again.view(false).await).unwrap();
        assert_eq!(view["anthropic"], json!({"key_set": true, "from_env": true}));
        assert!(again.host_env().contains(&("ANTHROPIC_API_KEY".into(), "sk-ant-env".into())));
        let saved = std::fs::read_to_string(dir.path().join("ai/providers.json")).unwrap();
        assert!(!saved.contains("sk-ant-env"), "the environment's key is never written down");

        // A saved key wins, and removing it goes back to the environment's.
        let patch = serde_json::from_value(json!({"anthropic": {"key": "sk-ant-saved"}})).unwrap();
        let view = again.update(patch).await.unwrap();
        assert!(view.anthropic.key_set && !view.anthropic.from_env);
        assert!(again.host_env().contains(&("ANTHROPIC_API_KEY".into(), "sk-ant-saved".into())));
        let patch = serde_json::from_value(json!({"anthropic": {"key": ""}})).unwrap();
        assert!(again.update(patch).await.unwrap().anthropic.from_env);
    }

    /// An endpoint that lists a model to anyone, recording the credential each request carried.
    #[expect(clippy::unwrap_used, reason = "a test fixture")]
    async fn gateway() -> (String, Arc<Mutex<Vec<String>>>) {
        let seen = Arc::new(Mutex::new(Vec::new()));
        let asked = Arc::clone(&seen);
        let app = axum::Router::new().route(
            "/v1/models",
            axum::routing::get(move |headers: axum::http::HeaderMap| {
                let asked = Arc::clone(&asked);
                async move {
                    let key = headers.get("authorization").and_then(|v| v.to_str().ok()).unwrap_or("").to_owned();
                    asked.lock().unwrap().push(key);
                    axum::Json(json!({"data": [{"id": "m1"}]}))
                }
            }),
        );
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        (url, seen)
    }

    fn typed(provider: ProviderId, url: Option<&str>, key: Option<&str>) -> CheckRequest {
        CheckRequest { provider, url: url.map(str::to_owned), key: key.map(Secret::new) }
    }

    #[tokio::test]
    async fn a_test_takes_the_typed_values_and_saves_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let providers = open(dir.path(), Mode::Web).await;
        let (url, seen) = gateway().await;

        let found = providers.check(typed(ProviderId::Custom, Some(&url), Some("typed"))).await.unwrap();
        assert!(found.configured && found.reachable, "{found:?}");
        assert_eq!(found.signed_in, Some(true));
        assert_eq!(*seen.lock().unwrap(), ["Bearer typed"]);
        assert!(!dir.path().join("ai/providers.json").exists(), "a test saves nothing");
        assert_eq!(providers.view(false).await.custom.url, None);

        // A saved key goes only to the address it was saved with.
        let patch = json!({"custom": {"url": "http://127.0.0.1:9", "key": "saved"}});
        providers.update(serde_json::from_value(patch).unwrap()).await.unwrap();
        let err = providers.check(typed(ProviderId::Custom, Some(&url), None)).await.unwrap_err();
        assert_eq!(err.status(), 400);
        assert!(err.to_string().contains("Type the key again"), "{err}");
        assert_eq!(seen.lock().unwrap().len(), 1, "the saved key never left");

        // A new address saved without the key leaves the key behind; saved with it, the key is sent there.
        let patch = json!({"custom": {"url": url}});
        providers.update(serde_json::from_value(patch).unwrap()).await.unwrap();
        assert!(!providers.view(false).await.custom.key_set, "the key did not follow the address");
        let patch = json!({"custom": {"key": "saved"}});
        providers.update(serde_json::from_value(patch).unwrap()).await.unwrap();
        providers.check(typed(ProviderId::Custom, Some(&format!("{url}/v1/")), None)).await.unwrap();
        assert_eq!(seen.lock().unwrap().last().map(String::as_str), Some("Bearer saved"));
    }

    #[tokio::test]
    async fn a_typed_value_a_save_would_refuse_is_refused_by_the_test_too() {
        let dir = tempfile::tempdir().unwrap();
        let providers = open(dir.path(), Mode::Web).await;
        for request in [
            typed(ProviderId::Local, Some("ftp://gpu"), None),
            typed(ProviderId::Custom, Some("http://gpu:8000"), Some("k")),
            typed(ProviderId::Claude, None, Some("sk-ant-oat01-x")),
        ] {
            let err = providers.check(request.clone()).await.unwrap_err();
            assert_eq!(err.status(), 400, "{request:?}");
        }
    }

    #[tokio::test]
    async fn sign_in_needs_claude_code() {
        let dir = tempfile::tempdir().unwrap();
        let providers = open(dir.path(), Mode::Web).await;
        let err = providers.login(LoginAction::Start).await.unwrap_err();
        assert_eq!(err.status(), 503);
        assert_eq!(providers.check(ProviderId::Claude.into()).await.unwrap().signed_in, None);
    }
}
