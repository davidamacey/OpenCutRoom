//! `AppState`: what every handler can reach.
//!
//! # For domain crates (suite, gen, tools) and in-crate modules (exports)
//!
//! A domain crate cannot name `AppState` (this crate depends on it, not the other way round). It takes what it needs
//! through axum's substate pattern (`axum::extract::FromRef`, docs.rs/axum/0.8.9 `extract::State`, "Substates"):
//!
//! ```text
//! pub fn router<S>() -> utoipa_axum::router::OpenApiRouter<S>
//! where
//!     S: Clone + Send + Sync + 'static,
//!     cutroom_core::Store: FromRef<S>,
//!     cutroom_core::Jobs: FromRef<S>,
//!     std::sync::Arc<cutroom_core::Config>: FromRef<S>,
//!     cutroom_engine::EngineHandle: FromRef<S>,
//!     cutroom_engine::EngineClient: FromRef<S>,
//!     reqwest::Client: FromRef<S>,
//! { ... }
//! ```
//!
//! and its handlers extract `State<Store>`, `State<Jobs>` and so on. `AppState` implements `FromRef` for each field
//! below. A crate that needs a state of its own adds a field here and one `FromRef` impl at merge.

use std::sync::Arc;

use axum::extract::FromRef;
use cutroom_core::{Config, Jobs, Secret, Store};
use cutroom_engine::{AgentHandle, EngineClient, EngineHandle};

/// Shared state of the server. Cheap to clone.
#[derive(Clone)]
pub struct AppState {
    /// Configuration from the environment.
    pub config: Arc<Config>,
    /// The database.
    pub store: Store,
    /// The job runner.
    pub jobs: Jobs,
    /// The engine's status, address and token.
    pub engine: EngineHandle,
    /// The assistant host.
    pub agent: AgentHandle,
    /// Client for outgoing calls to suite services and the engine's typed routes (timeouts set).
    pub http: reqwest::Client,
    /// Client for the engine proxy (long reads: renders hold a request open).
    pub engine_http: reqwest::Client,
    /// Bearer token `cutroom-mcp` uses for `/api` (random per run).
    pub api_token: Secret,
    /// This server's own loopback address, for `cutroom-mcp` (`http://127.0.0.1:<port>`).
    pub api_url: String,
    /// One login attempt at a time, so the failure delay also limits guessing.
    pub login_gate: Arc<tokio::sync::Semaphore>,
    /// Open proxied `WebSockets` (at most `proxy::WS_MAX`).
    pub ws_slots: Arc<tokio::sync::Semaphore>,
    /// Typed calls to the engine.
    pub engine_client: EngineClient,
    /// Poked after the settings change, so background work (transcription) follows them.
    pub settings_changed: Arc<tokio::sync::Notify>,
}

impl FromRef<AppState> for Arc<Config> {
    fn from_ref(state: &AppState) -> Self {
        Arc::clone(&state.config)
    }
}

impl FromRef<AppState> for Store {
    fn from_ref(state: &AppState) -> Self {
        state.store.clone()
    }
}

impl FromRef<AppState> for Jobs {
    fn from_ref(state: &AppState) -> Self {
        state.jobs.clone()
    }
}

impl FromRef<AppState> for EngineHandle {
    fn from_ref(state: &AppState) -> Self {
        state.engine.clone()
    }
}

impl FromRef<AppState> for AgentHandle {
    fn from_ref(state: &AppState) -> Self {
        state.agent.clone()
    }
}

impl FromRef<AppState> for EngineClient {
    fn from_ref(state: &AppState) -> Self {
        state.engine_client.clone()
    }
}

impl FromRef<AppState> for reqwest::Client {
    fn from_ref(state: &AppState) -> Self {
        state.http.clone()
    }
}
