//! `/api/assistant*`: thin handlers over [`cutroom_engine::providers::Providers`].

use axum::Json;
use axum::extract::{Query, State};
use cutroom_engine::providers::{AssistantPatch, AssistantView, CheckRequest, LoginAction, LoginView, ProviderCheck};
use serde::Deserialize;

use crate::error::{ApiResult, ErrorBody};
use crate::state::AppState;

/// Query of `GET /api/assistant`.
#[derive(Debug, Default, Deserialize, utoipa::IntoParams)]
#[into_params(parameter_in = Query)]
pub struct ViewQuery {
    /// Look for programs and Claude's sign-in again instead of using the last answer.
    #[serde(default)]
    refresh: bool,
}

/// The assistant's models, keys (whether set, never the value), programs and default model.
#[utoipa::path(
    get, path = "/api/assistant", tag = "assistant", params(ViewQuery),
    responses((status = 200, body = AssistantView))
)]
pub(crate) async fn get(State(state): State<AppState>, Query(query): Query<ViewQuery>) -> Json<AssistantView> {
    Json(state.providers.view(query.refresh).await)
}

/// Changes the assistant's settings: `""` removes a key, `null` clears the owner's pick. The host restarts.
#[utoipa::path(
    patch, path = "/api/assistant", tag = "assistant", request_body = AssistantPatch,
    responses((status = 200, body = AssistantView), (status = 400, body = ErrorBody))
)]
pub(crate) async fn patch(
    State(state): State<AppState>,
    Json(patch): Json<AssistantPatch>,
) -> ApiResult<Json<AssistantView>> {
    Ok(Json(state.providers.update(patch).await?))
}

/// Tests one provider with the typed values, or what is saved. Nothing is saved.
#[utoipa::path(
    post, path = "/api/assistant/check", tag = "assistant", request_body = CheckRequest,
    responses((status = 200, body = ProviderCheck), (status = 400, body = ErrorBody))
)]
pub(crate) async fn check(
    State(state): State<AppState>,
    Json(request): Json<CheckRequest>,
) -> ApiResult<Json<ProviderCheck>> {
    Ok(Json(state.providers.check(request).await?))
}

/// Claude sign-in: start, send the code, cancel, or sign out. Answers the sign-in as it is now (`null` after a
/// sign-out).
#[utoipa::path(
    post, path = "/api/assistant/claude-login", tag = "assistant", request_body = LoginAction,
    responses((status = 200, body = Option<LoginView>), (status = 409, body = ErrorBody), (status = 503, body = ErrorBody))
)]
pub(crate) async fn claude_login(
    State(state): State<AppState>,
    Json(action): Json<LoginAction>,
) -> ApiResult<Json<Option<LoginView>>> {
    Ok(Json(state.providers.login(action).await?))
}
