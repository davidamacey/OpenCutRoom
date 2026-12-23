//! `GET /api/settings`, `PATCH /api/settings`. Keys are write-only.

use axum::Json;
use axum::extract::State;
use cutroom_core::{Settings, SettingsPatch, SettingsView};

use crate::error::{ApiResult, ErrorBody};
use crate::state::AppState;

/// The settings, without keys.
#[utoipa::path(get, path = "/api/settings", tag = "settings", responses((status = 200, body = SettingsView)))]
pub(crate) async fn get(State(state): State<AppState>) -> ApiResult<Json<SettingsView>> {
    let settings = Settings::load(&state.store, &state.config).await?;
    Ok(Json(settings.view(&state.config)))
}

/// Changes settings: a missing field is kept, `null` or `""` clears it.
#[utoipa::path(
    patch, path = "/api/settings", tag = "settings", request_body = SettingsPatch,
    responses((status = 200, body = SettingsView), (status = 400, body = ErrorBody))
)]
pub(crate) async fn patch(
    State(state): State<AppState>,
    Json(patch): Json<SettingsPatch>,
) -> ApiResult<Json<SettingsView>> {
    let settings = Settings::apply(&state.store, &state.config, patch).await?;
    state.settings_changed.notify_one();
    Ok(Json(settings.view(&state.config)))
}
