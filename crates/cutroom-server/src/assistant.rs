//! The assistant host's settings as `cutroom` holds them, behind the thin `/api/assistant` handlers.
//!
//! This covers what the server lane owns: the local model saved in settings and the host's environment
//! (`CUTROOM_API_*` for `cutroom-mcp`, `LMSTUDIO_HOST` for a local model, build plan C5). Provider setup (Claude
//! sign-in, API keys, the `/v1/models` rewrite) belongs to `cutroom_engine::providers` (ai-providers lane), which
//! replaces [`agent_env`]'s `LMSTUDIO_HOST` with its proxy address and adds the `claude` part of the view.

use cutroom_core::Settings;
use cutroom_engine::AgentStatus;
use serde::{Deserialize, Serialize};

use crate::error::ApiResult;
use crate::state::AppState;

/// The local model as the page sees it.
#[derive(Clone, Debug, Serialize, Deserialize, utoipa::ToSchema)]
pub struct LocalModelView {
    /// Anthropic-style base URL (for example vLLM), or none.
    pub url: Option<String>,
    /// `["text"]` or `["text", "image"]`.
    pub inputs: Vec<String>,
}

/// `GET /api/assistant`.
#[derive(Debug, Serialize, utoipa::ToSchema)]
pub struct AssistantView {
    /// The local model.
    pub local: LocalModelView,
    /// The assistant host.
    pub host: AgentStatus,
}

/// `PATCH /api/assistant` body.
#[derive(Debug, Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub struct AssistantPatch {
    /// The local model; a missing field is kept, an empty `url` removes it.
    pub local: Option<LocalModelPatch>,
}

/// A change to the local model.
#[derive(Debug, Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub struct LocalModelPatch {
    /// New URL; `""` removes the local model, a missing field keeps it.
    pub url: Option<String>,
    /// New inputs.
    pub inputs: Option<Vec<String>>,
}

fn local_view(settings: &Settings) -> LocalModelView {
    LocalModelView { url: settings.local_model_url.clone(), inputs: settings.local_model_inputs.clone() }
}

/// The assistant host's extra environment for these settings.
#[must_use]
pub fn agent_env(state: &AppState, settings: &Settings) -> Vec<(String, String)> {
    let mut env = vec![
        ("CUTROOM_API_URL".to_owned(), state.api_url.clone()),
        ("CUTROOM_API_TOKEN".to_owned(), state.api_token.expose().to_owned()),
    ];
    if let Some(url) = &settings.local_model_url {
        env.push(("LMSTUDIO_HOST".to_owned(), url.clone()));
    }
    env
}

/// The view now.
///
/// # Errors
/// When the settings cannot be read.
pub async fn view(state: &AppState) -> ApiResult<AssistantView> {
    let settings = Settings::load(&state.store, &state.config).await?;
    Ok(AssistantView { local: local_view(&settings), host: state.agent.status() })
}

/// Saves a change and restarts the host when its environment changed.
///
/// # Errors
/// [`cutroom_core::Error::Invalid`] for a bad URL or inputs.
pub async fn update(state: &AppState, patch: AssistantPatch) -> ApiResult<AssistantView> {
    if let Some(local) = patch.local {
        let settings = Settings::set_local_model(&state.store, &state.config, local.url, local.inputs).await?;
        state.agent.set_env(agent_env(state, &settings));
    }
    view(state).await
}
