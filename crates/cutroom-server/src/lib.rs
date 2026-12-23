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
pub mod error;
pub mod files;
mod private_file;
pub mod proxy;
pub mod state;
mod trace;
pub mod transcription;

use std::future::Future;
use std::sync::Arc;
use std::time::Duration;

use cutroom_core::{Config, Jobs, Secret, Settings, Store};
use cutroom_engine::{AgentHandle, EngineClient, launch, skills};
use tokio::net::TcpListener;
use tokio_util::sync::CancellationToken;
use tokio_util::task::TaskTracker;

pub use state::AppState;

/// Most jobs queued or running at once.
const MAX_PENDING_JOBS: usize = 256;
/// How long jobs get to record how they ended at shutdown.
const JOB_GRACE: Duration = Duration::from_secs(10);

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
}

/// Content of `$SCARLET_HOME/cutroom-mcp.json`, how `cutroom-mcp` finds `/api` (build plan C5).
#[derive(serde::Serialize)]
struct McpConfig<'a> {
    url: &'a str,
    token: &'a str,
}

fn clients() -> Result<(reqwest::Client, reqwest::Client), reqwest::Error> {
    let http = reqwest::Client::builder()
        .connect_timeout(Duration::from_secs(5))
        .timeout(Duration::from_secs(120))
        .no_proxy()
        .build()?;
    // Render waits and media uploads keep a request open; the read timeout bounds silence, not length.
    let engine = reqwest::Client::builder()
        .connect_timeout(Duration::from_secs(5))
        .read_timeout(Duration::from_secs(3600))
        .no_proxy()
        .build()?;
    Ok((http, engine))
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

/// Runs `cutroom` on `listener` until `shutdown` resolves: the store and jobs, the engine and the assistant host, and
/// the HTTP server. Then stops in order: stop accepting, jobs (up to 10 s), assistant host, engine.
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
    let config = Arc::new(config);
    let store = Store::open(&config.database_path()).await?;
    let jobs = Jobs::start(store.clone(), MAX_PENDING_JOBS).await?;
    let (http, engine_http) = clients()?;
    let stop = CancellationToken::new();
    let tasks = TaskTracker::new();

    let api_token = Secret::new(auth::new_token().map_err(|e| ServeError::Random(e.to_string()))?);
    let api_url = format!("http://127.0.0.1:{}", listener.local_addr()?.port());
    let settings = Settings::load(&store, &config).await?;
    let mcp = serde_json::to_vec(&McpConfig { url: &api_url, token: api_token.expose() }).unwrap_or_default();
    private_file::write_logged(config.agent_home.join("cutroom-mcp.json"), mcp, "cutroom-mcp config").await;

    let seed = skills_seed(&config).await;
    let (engine, engine_task) = cutroom_engine::supervisor::spawn(launch::engine(&config, seed), stop.child_token());

    let mut state = AppState {
        config: Arc::clone(&config),
        store,
        jobs: jobs.clone(),
        engine: engine.clone(),
        agent: AgentHandle::off(),
        engine_client: EngineClient::new(engine.clone(), http.clone()),
        http,
        engine_http,
        api_token,
        api_url,
        login_gate: Arc::new(tokio::sync::Semaphore::new(1)),
        ws_slots: Arc::new(tokio::sync::Semaphore::new(proxy::WS_MAX)),
        settings_changed: Arc::new(tokio::sync::Notify::new()),
    };
    let agent_task = if config.agent_enabled {
        let env = assistant::agent_env(&state, &settings);
        let (agent, task) = cutroom_engine::agent::spawn(launch::agent(&config), engine, env, stop.child_token());
        state.agent = agent;
        Some(task)
    } else {
        None
    };
    tasks.spawn(background::follow_transcription(state.clone(), stop.child_token()));
    tasks.spawn(background::purge_sessions(state.clone(), stop.child_token()));

    let app = app::build(state);
    let stopping = stop.clone();
    let served = axum::serve(listener, app)
        .with_graceful_shutdown(async move {
            tokio::select! {
                () = shutdown => {}
                () = stopping.cancelled() => {}
            }
            tracing::info!("shutting down");
        })
        .await;
    stop.cancel();
    jobs.shutdown(JOB_GRACE).await;
    tasks.close();
    tasks.wait().await;
    if let Some(task) = agent_task
        && let Err(e) = task.await
    {
        tracing::warn!(error = %e, "assistant host supervisor ended badly");
    }
    if let Err(e) = engine_task.await {
        tracing::warn!(error = %e, "engine supervisor ended badly");
    }
    Ok(served?)
}
