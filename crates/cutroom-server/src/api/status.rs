//! `GET /healthz` and `GET /api/status`.

use std::time::Duration;

use axum::Json;
use axum::extract::State;
use axum::response::{IntoResponse, Response};
use cutroom_core::Settings;
use cutroom_core::net::Clients;
use cutroom_engine::{AgentStatus, EngineStatus};
use serde::Serialize;

use crate::error::{ApiResult, ErrorBody};
use crate::state::AppState;

const PROBE_TIMEOUT: Duration = Duration::from_secs(3);

/// `GET /healthz` answer.
#[derive(Serialize, utoipa::ToSchema)]
pub struct Health {
    /// Always true in a 200.
    pub ok: bool,
    /// The engine's version.
    pub engine_version: Option<String>,
}

/// 200 when the engine is ready, else 503.
#[utoipa::path(
    get, path = "/healthz", tag = "status",
    responses((status = 200, body = Health), (status = 503, description = "The engine is not ready", body = ErrorBody))
)]
pub async fn healthz(State(state): State<AppState>) -> Response {
    match state.engine.ready() {
        Some(ready) => Json(Health { ok: true, engine_version: ready.version }).into_response(),
        None => crate::error::ApiError::engine_starting().into_response(),
    }
}

/// The engine as `/api/status` shows it.
#[derive(Serialize, utoipa::ToSchema)]
pub struct EngineView {
    /// `starting`, `ready`, `restarting` or `stopped`.
    pub state: &'static str,
    /// The engine's version when ready.
    pub version: Option<String>,
    /// Why it is not running.
    pub reason: Option<String>,
}

/// One suite service's reachability.
#[derive(Serialize, utoipa::ToSchema)]
pub struct ServiceStatus {
    /// An address is set.
    pub configured: bool,
    /// It answered (any HTTP status) within a few seconds.
    pub reachable: bool,
    /// Why not, in one sentence.
    pub reason: Option<String>,
}

/// The suite services.
#[derive(Serialize, utoipa::ToSchema)]
pub struct SuiteStatus {
    /// `OpenProcessor`.
    pub openprocessor: ServiceStatus,
    /// Hearth.
    pub hearth: ServiceStatus,
    /// The `OpenTranscribe` engine.
    pub transcribe: ServiceStatus,
    /// `OpenSpeakers`.
    pub openspeakers: ServiceStatus,
}

/// `GET /api/status` answer.
#[derive(Serialize, utoipa::ToSchema)]
pub struct StatusView {
    /// `cutroom`'s version.
    pub version: &'static str,
    /// The engine.
    pub engine: EngineView,
    /// The assistant host.
    pub assistant: AgentStatus,
    /// Suite reachability.
    pub suite: SuiteStatus,
}

fn engine_view(status: EngineStatus) -> EngineView {
    match status {
        EngineStatus::Starting => EngineView { state: "starting", version: None, reason: None },
        EngineStatus::Ready(r) => EngineView { state: "ready", version: r.version, reason: None },
        EngineStatus::Restarting { reason } => EngineView { state: "restarting", version: None, reason: Some(reason) },
        EngineStatus::Stopped { reason } => EngineView { state: "stopped", version: None, reason: Some(reason) },
    }
}

async fn probe(http: &Clients, url: Option<&str>) -> ServiceStatus {
    let Some(url) = url else {
        return ServiceStatus { configured: false, reachable: false, reason: Some("Not set up.".into()) };
    };
    match http.to(url).get(url).timeout(PROBE_TIMEOUT).send().await {
        Ok(_) => ServiceStatus { configured: true, reachable: true, reason: None },
        Err(e) if e.is_timeout() => {
            ServiceStatus { configured: true, reachable: false, reason: Some("It did not answer in time.".into()) }
        }
        Err(_) => ServiceStatus { configured: true, reachable: false, reason: Some("It could not be reached.".into()) },
    }
}

/// Engine, assistant host and suite reachability.
#[utoipa::path(get, path = "/api/status", tag = "status", responses((status = 200, body = StatusView)))]
pub(crate) async fn status(State(state): State<AppState>) -> ApiResult<Json<StatusView>> {
    let settings = Settings::load(&state.store, &state.config).await?;
    let (openprocessor, hearth, transcribe, openspeakers) = tokio::join!(
        probe(&state.http, settings.openprocessor_url.as_deref()),
        probe(&state.http, settings.hearth_url.as_deref()),
        probe(&state.http, settings.transcribe_url.as_deref()),
        probe(&state.http, settings.openspeakers_url.as_deref()),
    );
    Ok(Json(StatusView {
        version: env!("CARGO_PKG_VERSION"),
        engine: engine_view(state.engine.status()),
        assistant: state.agent.status(),
        suite: SuiteStatus { openprocessor, hearth, transcribe, openspeakers },
    }))
}
