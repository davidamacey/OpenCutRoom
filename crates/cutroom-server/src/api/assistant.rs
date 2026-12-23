//! `GET /api/assistant`, `PATCH /api/assistant`: thin handlers over [`crate::assistant`].

use axum::Json;
use axum::extract::State;

use crate::assistant::{self, AssistantPatch, AssistantView};
use crate::error::{ApiResult, ErrorBody};
use crate::state::AppState;

/// The assistant's local model and host status.
#[utoipa::path(get, path = "/api/assistant", tag = "assistant", responses((status = 200, body = AssistantView)))]
pub(crate) async fn get(State(state): State<AppState>) -> ApiResult<Json<AssistantView>> {
    Ok(Json(assistant::view(&state).await?))
}

/// Changes the local model; the assistant host restarts to read it.
#[utoipa::path(
    patch, path = "/api/assistant", tag = "assistant", request_body = AssistantPatch,
    responses((status = 200, body = AssistantView), (status = 400, body = ErrorBody))
)]
pub(crate) async fn patch(
    State(state): State<AppState>,
    Json(patch): Json<AssistantPatch>,
) -> ApiResult<Json<AssistantView>> {
    Ok(Json(assistant::update(&state, patch).await?))
}
