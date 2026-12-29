//! The axum server: login, static page, engine and `WebSocket` proxy with token injection, the /api routes and the
//! `OpenAPI` contract. `serve(config, listener, shutdown)` is shared by the web and desktop builds.
//!
//! - [`serve`] starts everything (store, jobs, engine, assistant host, background tasks) and serves until shutdown.
//! - [`app::build`] is the router; domain crates are merged there (see [`app`] and [`state`]).
//! - [`app::openapi`] is the contract the frontend's types are generated from.

#![forbid(unsafe_code)]

pub mod api;
pub mod app;
#[cfg(test)]
mod app_tests;
pub mod assistant;
pub mod auth;
mod background;
#[cfg(feature = "postgres")]
pub mod database_move;
mod delivery;
pub mod error;
pub mod files;
pub mod https;
mod image_generation;
mod import_guard;
pub mod licenses;
pub mod login_slots;
mod private_file;
pub mod proxy;
mod scopes;
mod security;
mod speakers;
pub mod state;
mod suite_check;
mod trace;
pub mod transcription;
pub mod wire;

use std::future::Future;
use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

use axum::serve::{Listener, ListenerExt};
use cutroom_core::net::Clients;
use cutroom_core::{Config, Instance, Jobs, Secret, Settings, Store};
use cutroom_engine::providers::{Mode, Providers, ProvidersOptions, Seed, model_proxy};
use cutroom_engine::{AgentHandle, EngineClient, launch, skills};
use tokio::net::TcpListener;
use tokio_util::sync::CancellationToken;
use tokio_util::task::TaskTracker;

pub use state::AppState;

/// Most jobs queued or running at once.
const MAX_PENDING_JOBS: usize = 256;
/// How long open requests get to finish at shutdown, and jobs to record how they ended.
const DRAIN_GRACE: Duration = Duration::from_secs(10);

/// Why the server could not start or stopped with an error.
#[derive(Debug, thiserror::Error)]
pub enum ServeError {
    /// The database or job runner could not start.
    #[error("{0}")]
    Core(#[from] cutroom_core::Error),
    /// An HTTP client could not be built.
    #[error("HTTP client: {0}")]
    Client(#[from] reqwest::Error),
    /// The operating system gave no randomness for the API token.
    #[error("random token: {0}")]
    Random(String),
    /// The listener failed.
    #[error("server: {0}")]
    Io(#[from] std::io::Error),
    /// The assistant's provider settings could not be read.
    #[error("assistant settings: {0}")]
    Providers(#[from] cutroom_engine::providers::ProviderError),
    /// The tool server's key database could not be opened.
    #[error("tool server: {0}")]
    Tools(#[from] cutroom_tools::ToolError),
    /// The generation client could not be built.
    #[error("generation client: {0}")]
    Gen(#[from] cutroom_gen::error::GenError),
}

/// Content of `$SCARLET_HOME/cutroom-mcp.json`, how `cutroom-mcp` finds `/api` (build plan C5).
#[derive(serde::Serialize)]
struct McpConfig<'a> {
    url: &'a str,
    token: &'a str,
}

/// Writes [`McpConfig`] where `cutroom-mcp` looks for it.
async fn write_mcp_config(config: &Config, url: &str, token: &Secret) {
    let mcp = serde_json::to_vec(&McpConfig { url, token: token.expose() }).unwrap_or_default();
    private_file::write_logged(config.agent_home.join("cutroom-mcp.json"), mcp, "cutroom-mcp config").await;
}

/// Clients for ordinary calls, and for those that stay open.
fn clients() -> Result<(Clients, Clients), reqwest::Error> {
    let http = Clients::build(|b| b.connect_timeout(Duration::from_secs(5)).timeout(Duration::from_secs(120)))?;
    // Render waits and media uploads keep a request open; the read timeout bounds silence, not length.
    let long = Clients::build(|b| b.connect_timeout(Duration::from_secs(5)).read_timeout(Duration::from_secs(3600)))?;
    Ok((http, long))
}

async fn skills_seed(config: &Config) -> Option<std::path::PathBuf> {
    let scarlet = launch::scarlet_skills(config);
    let ours = config.skills_dir.clone();
    let out = launch::skills_seed_dir(config);
    let target = out.clone();
    let built = tokio::task::spawn_blocking(move || skills::build_seed(&scarlet, ours.as_deref(), &target)).await;
    match built {
        Ok(Ok(())) => Some(out),
        Ok(Err(e)) => {
            tracing::warn!(error = %e, "could not build the merged skills folder; the engine uses its own");
            None
        }
        Err(e) => {
            tracing::warn!(error = %e, "could not build the merged skills folder; the engine uses its own");
            None
        }
    }
}

/// Which build this is: the desktop app sets an access token and no password.
fn mode(config: &Config) -> Mode {
    if config.access_token.is_some() && config.password.is_none() { Mode::Desktop } else { Mode::Web }
}

/// Opens the providers, with the modalities proxy listening on loopback in front of the local model.
async fn providers(
    config: &Config,
    http: &Clients,
    tasks: &TaskTracker,
    stop: &CancellationToken,
) -> Result<Providers, ServeError> {
    let proxy = TcpListener::bind(("127.0.0.1", 0)).await?;
    let mode = mode(config);
    let seed = Seed {
        local_url: config.seed.local_model_url.clone(),
        local_inputs: config.seed.local_model_inputs.clone(),
        // The owner's test key reaches the web build's assistant only; the desktop uses the owner's own sign-in.
        anthropic_key: (mode == Mode::Web).then(|| config.seed.anthropic_key.clone()).flatten(),
    };
    let providers = Providers::open(ProvidersOptions {
        dir: config.data_dir.join("ai"),
        agent_json: config.agent_home.join("agent.json"),
        claude_program: config.claude_bin.clone(),
        mode,
        seed,
        local_proxy: Some(format!("http://127.0.0.1:{}", proxy.local_addr()?.port())),
        search_path: None,
        home: std::env::var_os("HOME").map(Into::into),
    })
    .await?;
    let app = model_proxy(providers.clone(), http.clone());
    let stopping = stop.clone();
    tasks.spawn(async move {
        let served = axum::serve(proxy, app).with_graceful_shutdown(async move { stopping.cancelled().await }).await;
        if let Err(e) = served {
            tracing::warn!(error = %e, "the local model proxy stopped");
        }
    });
    if let Err(e) = providers.write_agent_json().await {
        tracing::warn!(error = %e, "could not write the assistant host's settings");
    }
    Ok(providers)
}

/// What each suite service can do now, as text for `./opencutroom.sh health`: the environment and what was saved, as
/// the running server has them.
///
/// # Errors
/// [`ServeError`] when the settings or the clients cannot be had.
pub async fn services_report() -> Result<String, ServeError> {
    let config = tokio::task::spawn_blocking(Config::from_env)
        .await
        .unwrap_or_else(|e| Err(cutroom_core::Error::Config(format!("reading the configuration stopped: {e}"))))?;
    // Beside the running server, so without its claim on the install.
    let store = Store::connect(&config).await?;
    let settings = Settings::load(&store, &config).await?;
    let (http, _) = clients()?;
    let check = |service| suite_check::check_saved(&http, &settings, service);
    let [a, b, c, d] = suite_check::SERVICES;
    let statuses = tokio::join!(check(a), check(b), check(c), check(d));
    let statuses = [statuses.0, statuses.1, statuses.2, statuses.3];
    let lines = suite_check::SERVICES.iter().zip(&statuses).map(|(s, status)| suite_check::report(*s, status));
    Ok(lines.collect())
}

/// Serves `app` until `shutdown` resolves, then gives the open requests and the jobs `grace` to end.
async fn serve_until(
    listener: impl Listener<Addr = SocketAddr>,
    app: axum::Router,
    jobs: &Jobs,
    shutdown: impl Future<Output = ()> + Send + 'static,
    grace: Duration,
) -> std::io::Result<()> {
    let stop = CancellationToken::new();
    // The peer's address, for the gate's log line. axum tells it of any listener only through `tap_io`.
    let http = axum::serve(listener.tap_io(|_| {}), app.into_make_service_with_connect_info::<SocketAddr>())
        .with_graceful_shutdown(stop.clone().cancelled_owned())
        .into_future();
    tokio::pin!(http);
    let ended = tokio::select! {
        served = &mut http => Some(served),
        () = shutdown => None,
    };
    tracing::info!("shutting down");
    stop.cancel();
    let drain = async {
        match ended {
            Some(served) => served,
            None => tokio::time::timeout(grace, http).await.unwrap_or_else(|_| {
                tracing::warn!("some requests were still open and are cut off");
                Ok(())
            }),
        }
    };
    let (served, ()) = tokio::join!(drain, jobs.shutdown(grace));
    served
}

/// Runs `cutroom` on `listener` until `shutdown` resolves: the store and jobs, the engine and the assistant host, and
/// the HTTP server. Then stops in order: open requests and jobs (together, up to 10 s), assistant host,
/// engine.
///
/// The web build calls it from `main` with the configured address; the desktop build calls it in-process on a
/// loopback listener with `CUTROOM_ACCESS_TOKEN` set in `config`.
///
/// # Errors
/// [`ServeError`] when the store, the clients or the listener fail.
pub async fn serve(
    config: Config,
    listener: TcpListener,
    shutdown: impl Future<Output = ()> + Send + 'static,
) -> Result<(), ServeError> {
    serve_web(config, None, None, listener, shutdown).await
}

/// [`serve`] for the web build, which may sit behind a home gate and answer HTTPS too. The desktop build has no way to
/// ask for either.
///
/// # Errors
/// As [`serve`].
pub async fn serve_web(
    config: Config,
    gate: Option<auth::Gate>,
    https: Option<https::Https>,
    listener: TcpListener,
    shutdown: impl Future<Output = ()> + Send + 'static,
) -> Result<(), ServeError> {
    // Before the store: opening it changes the schema, and starting the jobs fails the unfinished ones.
    let instance = Instance::claim(&config).await?;
    let lost = instance.lost();
    run(config, gate, https, listener, shutdown, &lost).await?;
    // Held until here, so that the next server starts when this one is done.
    if lost.is_cancelled() {
        return Err(cutroom_core::Error::Conflict(
            "stopped: another OpenCutRoom server took this database while this one could not reach it".into(),
        )
        .into());
    }
    Ok(())
}

/// What a start has at hand before it runs the engine.
struct Ready {
    store: Store,
    jobs: Jobs,
    http: Clients,
    long_http: Clients,
    settings: Settings,
    api_token: Secret,
    api_url: String,
    providers: Providers,
    tools: cutroom_tools::Tools,
    seed: Option<std::path::PathBuf>,
}

/// Opens the stores, ends the jobs of the run before and reads the settings. `port` is where this server listens.
async fn get_ready(
    config: &Config,
    port: u16,
    tasks: &TaskTracker,
    stop: &CancellationToken,
) -> Result<Ready, ServeError> {
    let store = Store::connect(config).await?;
    cutroom_core::sweep::sweep(&config.data_dir).await;
    let jobs = Jobs::start(store.clone(), MAX_PENDING_JOBS).await?;
    wire::register_jobs(&jobs);
    let (http, long_http) = clients()?;
    let api_token = Secret::new(auth::new_token().map_err(|e| ServeError::Random(e.to_string()))?);
    let api_url = format!("http://127.0.0.1:{port}");
    let settings = Settings::load(&store, config).await?;
    write_mcp_config(config, &api_url, &api_token).await;
    let providers = providers(config, &long_http, tasks, stop).await?;
    let tools = cutroom_tools::Tools::open(config, cutroom_tools::public_url_from_env()).await?;
    let seed = skills_seed(config).await;
    Ok(Ready { store, jobs, http, long_http, settings, api_token, api_url, providers, tools, seed })
}

/// [`get_ready`], or `None` when `lost` is cancelled first. The tasks of a start that does not go on are ended.
///
/// The loss is looked at first each time the start goes on. So the jobs of the server that took the install, which the
/// start would mark failed, are left alone.
async fn ready_unless_lost(
    config: &Config,
    port: u16,
    tasks: &TaskTracker,
    stop: &CancellationToken,
    lost: &CancellationToken,
) -> Result<Option<Ready>, ServeError> {
    let ready = tokio::select! {
        biased;
        () = lost.cancelled() => Ok(None),
        ready = get_ready(config, port, tasks, stop) => ready.map(Some),
    };
    if !matches!(ready, Ok(Some(_))) {
        stop.cancel();
        tasks.close();
        tasks.wait().await;
    }
    ready
}

/// [`serve_web`] on an install that is this server's until `lost` is cancelled, which stops it like `shutdown`.
async fn run(
    config: Config,
    gate: Option<auth::Gate>,
    https: Option<https::Https>,
    listener: TcpListener,
    shutdown: impl Future<Output = ()> + Send + 'static,
    lost: &CancellationToken,
) -> Result<(), ServeError> {
    let config = Arc::new(config);
    let stop = CancellationToken::new();
    let engine_stop = CancellationToken::new();
    let tasks = TaskTracker::new();
    let port = listener.local_addr()?.port();
    let ready = ready_unless_lost(&config, port, &tasks, &stop, lost).await?;
    let Some(Ready { store, jobs, http, long_http, settings, api_token, api_url, providers, tools, seed }) = ready
    else {
        return Ok(());
    };

    // Read once: Scarlet takes it at its start. Turns that come without it still replace Scarlet's own.
    let speakers_from_outside = settings.transcribe_url.is_some();
    let launch = launch::engine(&config, seed, speakers_from_outside);
    let (engine, engine_task) = cutroom_engine::supervisor::spawn(launch, engine_stop.clone());

    let mut state = AppState {
        config: Arc::clone(&config),
        store,
        jobs: jobs.clone(),
        engine: engine.clone(),
        agent: AgentHandle::off(),
        engine_client: EngineClient::new(engine.clone(), http.direct().clone()),
        gen_engine: wire::generation::engine(engine.clone())?,
        sound_previews: cutroom_gen::library::preview::Previews::new()?,
        http,
        engine_http: long_http.direct().clone(),
        api_token,
        api_url,
        gate: gate.map(Arc::new),
        login_slots: login_slots::LoginSlots::default(),
        ws_slots: Arc::new(tokio::sync::Semaphore::new(proxy::WS_MAX)),
        settings_changed: Arc::new(tokio::sync::Notify::new()),
        settings: state::SettingsCache::new(settings),
        providers,
        tools,
        suite_checks: Arc::default(),
    };
    let agent_task = if config.agent_enabled {
        let preload = match cutroom_engine::agent::write_exit_on_eof(launch::exit_on_eof_path(&config)).await {
            Ok(path) => Some(path),
            Err(e) => {
                tracing::warn!(error = %e, "the assistant host runs without its exit watch");
                None
            }
        };
        let launch = launch::agent(&config, preload);
        let (agent, task) =
            cutroom_engine::agent::spawn(launch, engine, assistant::agent_env(&state), stop.child_token());
        state.agent = agent.clone();
        tasks.spawn(assistant::follow_providers(state.clone(), agent, stop.child_token()));
        Some(task)
    } else {
        None
    };
    tasks.spawn(background::follow_engine_settings(state.clone(), stop.child_token()));
    tasks.spawn(speakers::follow(state.clone(), speakers_from_outside, stop.child_token()));
    tasks.spawn(background::purge_sessions(state.clone(), stop.child_token()));

    let shutdown = until_either(shutdown, lost.clone().cancelled_owned());
    let app = app::build(state);
    let served = match https {
        Some(https) => serve_until(https.listen(listener), app, &jobs, shutdown, DRAIN_GRACE).await,
        None => serve_until(listener, app, &jobs, shutdown, DRAIN_GRACE).await,
    };
    stop.cancel();
    if let Some(task) = agent_task
        && let Err(e) = task.await
    {
        tracing::warn!(error = %e, "assistant host supervisor ended badly");
    }
    // The assistant host talks to the engine until its last moment.
    engine_stop.cancel();
    if let Err(e) = engine_task.await {
        tracing::warn!(error = %e, "engine supervisor ended badly");
    }
    tasks.close();
    tasks.wait().await;
    Ok(served?)
}

/// Resolves when one of the two does.
async fn until_either(a: impl Future<Output = ()>, b: impl Future<Output = ()>) {
    tokio::select! {
        () = a => {}
        () = b => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cutroom_core::jobs::{JobContext, JobKind};
    use serde_json::json;
    use std::path::Path;

    /// A preview render or a large download can keep a request open for as long as it likes.
    #[tokio::test]
    async fn a_request_that_stays_open_does_not_hold_up_the_stop() {
        let dir = tempfile::tempdir().unwrap();
        let jobs = Jobs::start(Store::open(&dir.path().join("t.sqlite")).await.unwrap(), 4).await.unwrap();
        jobs.register(JobKind { name: "k", concurrency: 1, timeout: Duration::from_secs(60) });
        let (started, running) = tokio::sync::oneshot::channel();
        let (told, stopped) = tokio::sync::oneshot::channel();
        let body = |ctx: JobContext| async move {
            started.send(()).ok();
            ctx.cancel.cancelled().await;
            told.send(()).ok();
            Ok(serde_json::Value::Null)
        };
        jobs.submit("k", None, serde_json::Value::Null, body).await.unwrap();
        running.await.unwrap();

        let (entered, mut inside) = tokio::sync::mpsc::channel::<()>(1);
        let hang = axum::routing::get(move || async move {
            entered.send(()).await.ok();
            std::future::pending::<()>().await;
        });
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let stop = CancellationToken::new();
        let (stopping, runner) = (stop.clone().cancelled_owned(), jobs.clone());
        let mut server = tokio::spawn(async move {
            let app = axum::Router::new().route("/hang", hang);
            serve_until(listener, app, &runner, stopping, Duration::from_secs(2)).await
        });
        let request = tokio::spawn(reqwest::get(format!("http://{address}/hang")));
        inside.recv().await.unwrap();

        stop.cancel();
        let wait = Duration::from_secs(1);
        tokio::time::timeout(wait, stopped).await.expect("the job was not told while the request was open").unwrap();
        assert!(!server.is_finished(), "the open request got no time to finish");
        tokio::time::timeout(Duration::from_secs(10), &mut server).await.expect("still serving").unwrap().unwrap();
        request.abort();
    }

    /// A voice job killed half way leaves its copy of the recording behind.
    #[tokio::test]
    async fn a_start_removes_what_a_killed_run_left() {
        let dir = tempfile::tempdir().unwrap();
        let data = dir.path().join("data");
        let left = data.join("voice/work/.tmpAbc/source");
        std::fs::create_dir_all(left.parent().unwrap()).unwrap();
        std::fs::write(&left, b"forty gigabytes").unwrap();
        let text = data.display().to_string();
        let config = Config::from_lookup(|key| match key {
            "CUTROOM_PASSWORD" => Some("a-long-password".into()),
            "CUTROOM_DATA" => Some(text.clone()),
            "CUTROOM_AGENT" => Some("off".into()),
            _ => None,
        })
        .unwrap();
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        serve(config, listener, std::future::ready(())).await.unwrap();
        assert!(!left.exists(), "the scratch file is still there");
    }

    /// The jobs in the database are the other server's by then: they are running.
    #[tokio::test]
    async fn a_start_that_loses_the_install_stops_before_it_fails_any_job() {
        let dir = tempfile::tempdir().unwrap();
        let data = dir.path().display().to_string();
        let config = Config::from_lookup(|key| match key {
            "CUTROOM_ACCESS_TOKEN" => Some("t".into()),
            "CUTROOM_DATA" => Some(data.clone()),
            "CUTROOM_AGENT" => Some("off".into()),
            _ => None,
        })
        .unwrap();
        let store = Store::open(&config.database_path()).await.unwrap();
        let (_, job) = store.insert_job(uuid::Uuid::new_v4(), "k".into(), None, serde_json::Value::Null).await.unwrap();
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let lost = CancellationToken::new();
        lost.cancel();
        run(config, None, None, listener, std::future::pending(), &lost).await.unwrap();
        assert_eq!(store.job(job.id).await.unwrap().1.state, cutroom_core::JobState::Queued);
    }

    /// Another server may be using the install: nothing is swept, written or marked failed before it is claimed.
    #[cfg(feature = "postgres")]
    #[tokio::test]
    async fn a_start_that_cannot_reach_its_database_changes_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let left = dir.path().join("voice/work/.tmpAbc/source");
        std::fs::create_dir_all(left.parent().unwrap()).unwrap();
        std::fs::write(&left, b"in use").unwrap();
        let password = dir.path().join("db");
        std::fs::write(&password, "a password").unwrap();
        let taken = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = taken.local_addr().unwrap().port().to_string();
        drop(taken);
        let set = [
            ("CUTROOM_ACCESS_TOKEN", "t"),
            ("CUTROOM_DATA", dir.path().to_str().unwrap()),
            ("CUTROOM_DB_HOST", "127.0.0.1"),
            ("CUTROOM_DB_PORT", &port),
            ("CUTROOM_DB_PASSWORD_FILE", password.to_str().unwrap()),
        ];
        let config =
            Config::from_lookup(|k| set.iter().find(|(name, _)| *name == k).map(|(_, v)| (*v).into())).unwrap();
        let database = config.database_path();
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let ended = serve(config, listener, std::future::pending()).await;
        assert!(matches!(ended, Err(ServeError::Core(cutroom_core::Error::Busy(_)))), "{ended:?}");
        assert!(left.exists() && !database.exists());
    }

    /// The rules the image gives Claude Code (docker/README.md) are a fixed file, so a store, token or key that moves or is
    /// added has to be named there too.
    #[test]
    fn the_images_claude_rules_deny_every_secret_of_the_web_build() {
        let file = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docker/claude-managed-settings.json");
        let settings: serde_json::Value = serde_json::from_slice(&std::fs::read(file).unwrap()).unwrap();
        // CUTROOM_DATA as the Dockerfile sets it.
        let set = [("CUTROOM_PASSWORD", "a-long-password"), ("CUTROOM_DATA", "/data")];
        let config =
            Config::from_lookup(|k| set.iter().find(|(name, _)| *name == k).map(|(_, v)| (*v).into())).unwrap();
        let files = assistant::private_files(&config);
        let deny = settings["permissions"]["deny"].as_array().unwrap();
        let credentials = &settings["sandbox"]["credentials"];
        let denied = |path: &str| json!({"path": path, "mode": "deny"});
        for path in files.iter().map(|p| p.to_str().unwrap()) {
            assert!(deny.contains(&json!(format!("Read(/{path})"))), "the file tools can read {path}");
            assert!(credentials["files"].as_array().unwrap().contains(&denied(path)), "the shell can read {path}");
        }
        let [backups, secrets] = assistant::private_folders(&config);
        assert!(credentials["files"].as_array().unwrap().contains(&denied(backups.to_str().unwrap())));
        // Where the gate's secret is mounted, and where .env.example puts the *_FILE secrets.
        for folder in ["/run/secrets", secrets.to_str().unwrap()] {
            assert!(deny.contains(&json!(format!("Read(/{folder}/**)"))), "the file tools can read {folder}");
            assert!(credentials["files"].as_array().unwrap().contains(&denied(folder)), "the shell can read {folder}");
        }
        for name in cutroom_core::config::SECRET_VARS.iter().chain(&["CUTROOM_API_TOKEN"]) {
            let var = json!({"name": name, "mode": "deny"});
            assert!(credentials["envVars"].as_array().unwrap().contains(&var), "the shell can read {name}");
        }
    }
}
