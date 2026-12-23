//! The assistant host and its models: the thin `/api/assistant*` handlers call [`Providers`](cutroom_engine::providers::Providers); this module starts the
//! host with the providers' environment, restarts it when they change, and runs the modalities proxy in front of a
//! local model.

use std::time::Duration;

use cutroom_engine::AgentHandle;
use cutroom_engine::providers::ProviderError;
use tokio_util::sync::CancellationToken;

use crate::error::ApiError;
use crate::state::AppState;

impl From<ProviderError> for ApiError {
    fn from(error: ProviderError) -> Self {
        if let ProviderError::Io { .. } = &error {
            tracing::error!(%error, "assistant settings");
        }
        let status =
            axum::http::StatusCode::from_u16(error.status()).unwrap_or(axum::http::StatusCode::INTERNAL_SERVER_ERROR);
        Self::new(status, error.code(), error.public_message())
    }
}

/// The assistant host's whole extra environment: the providers' (keys, Claude's config folder) and the pair
/// `cutroom-mcp` reaches `/api` with. Never log it.
#[must_use]
pub fn agent_env(state: &AppState) -> Vec<(String, String)> {
    let mut env = state.providers.host_env();
    env.push(("CUTROOM_API_URL".to_owned(), state.api_url.clone()));
    env.push(("CUTROOM_API_TOKEN".to_owned(), state.api_token.expose().to_owned()));
    env
}

/// Restarts the assistant host with the new environment each time the providers change (a save, a sign-in, a
/// sign-out). Ends with `shutdown`.
pub async fn follow_providers(state: AppState, agent: AgentHandle, shutdown: CancellationToken) {
    let mut changes = state.providers.subscribe();
    loop {
        tokio::select! {
            next = changes.changed() => if next.is_err() { return },
            () = shutdown.cancelled() => return,
        }
        // Let a burst of saves settle into one restart.
        tokio::time::sleep(Duration::from_millis(200)).await;
        changes.borrow_and_update();
        agent.set_env(agent_env(&state));
        agent.restart();
    }
}
