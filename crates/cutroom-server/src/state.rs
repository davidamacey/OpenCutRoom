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
//! { ... }
//! ```
//!
//! and its handlers extract `State<Store>`, `State<Jobs>` and so on. `AppState` implements `FromRef` for each field
//! below. A crate that needs a state of its own adds a field here and one `FromRef` impl at merge.

use std::sync::{Arc, PoisonError, RwLock};

use axum::extract::FromRef;
use cutroom_core::net::Clients;
use cutroom_core::{Config, Jobs, Secret, Settings, SettingsPatch, Store};
use cutroom_engine::providers::Providers;
use cutroom_engine::{AgentHandle, EngineClient, EngineHandle};
use cutroom_gen::engine::HttpEngine;
use cutroom_tools::Tools;

use crate::suite_check;

/// The settings in effect, kept in memory so sync callers (the generation provider) can read them. Refreshed by
/// [`AppState::change_settings`].
#[derive(Clone, Debug, Default)]
pub struct SettingsCache {
    now: Arc<RwLock<Settings>>,
    /// Held while a change is saved and taken over.
    changing: Arc<tokio::sync::Mutex<()>>,
}

impl SettingsCache {
    /// A cache holding `settings`.
    #[must_use]
    pub fn new(settings: Settings) -> Self {
        Self { now: Arc::new(RwLock::new(settings)), changing: Arc::default() }
    }

    /// The settings now.
    #[must_use]
    pub fn get(&self) -> Settings {
        self.now.read().unwrap_or_else(PoisonError::into_inner).clone()
    }

    /// Replaces them.
    pub fn set(&self, settings: Settings) {
        *self.now.write().unwrap_or_else(PoisonError::into_inner) = settings;
    }
}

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
    /// Clients for outgoing calls to suite services (timeouts set).
    pub http: Clients,
    /// Client for the engine proxy (long reads: renders hold a request open).
    pub engine_http: reqwest::Client,
    /// Bearer token `cutroom-mcp` uses for `/api` (random per run).
    pub api_token: Secret,
    /// This server's own loopback address, for `cutroom-mcp` (`http://127.0.0.1:<port>`).
    pub api_url: String,
    /// The home gate, when this is the web build behind one.
    pub gate: Option<Arc<crate::auth::Gate>>,
    /// One login attempt at a time from each address, so the failure delay also limits guessing.
    pub login_slots: crate::login_slots::LoginSlots,
    /// Open proxied `WebSockets` (at most `proxy::WS_MAX`).
    pub ws_slots: Arc<tokio::sync::Semaphore>,
    /// Typed calls to the engine.
    pub engine_client: EngineClient,
    /// Poked after the settings change, so background work (transcription) follows them.
    pub settings_changed: Arc<tokio::sync::Notify>,
    /// The settings in effect.
    pub settings: SettingsCache,
    /// The assistant's model providers, Claude sign-in and the privacy default.
    pub providers: Providers,
    /// The Open `WebUI` tool server's keys and limits.
    pub tools: Tools,
    /// The engine client generation jobs use.
    pub gen_engine: HttpEngine,
    /// Plays the free sound libraries' previews.
    pub sound_previews: cutroom_gen::library::preview::Previews,
    /// What each suite service could do in the last minute.
    pub suite_checks: Arc<suite_check::Cache>,
}

impl AppState {
    /// Saves a change of the settings, takes the result into [`AppState::settings`] and pokes the background work that
    /// follows them. One change at a time: each reads what is saved to decide which keys go with it, and the last one
    /// saved must be the last one taken over. One server uses a database, so a lock in this process is enough.
    ///
    /// # Errors
    /// As [`Settings::apply`].
    pub async fn change_settings(&self, patch: SettingsPatch) -> cutroom_core::Result<Settings> {
        let _changing = self.settings.changing.lock().await;
        let settings = Settings::apply(&self.store, &self.config, patch).await?;
        self.settings.set(settings.clone());
        self.settings_changed.notify_one();
        Ok(settings)
    }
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
