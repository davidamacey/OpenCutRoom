//! `GET /api/settings`, `PATCH /api/settings`, `POST /api/settings/check`. Keys are write-only.

use axum::Json;
use axum::extract::State;
use cutroom_core::{Secret, Settings, SettingsPatch, SettingsView, SuiteService};
use serde::Deserialize;

use crate::error::{ApiResult, ErrorBody};
use crate::state::AppState;
use crate::suite_check::{self, ServiceStatus};

/// `POST /api/settings/check`: a suite service and the values typed on its card. A value left out is the saved one;
/// `""` means none.
#[derive(Debug, Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub struct SuiteCheckRequest {
    /// The service to test.
    pub service: SuiteService,
    /// The address as typed.
    #[serde(default)]
    pub url: Option<String>,
    /// The key as typed. Without one, the saved key is used only for the address it was saved with.
    #[serde(default)]
    #[schema(value_type = Option<String>)]
    pub key: Option<Secret>,
}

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
    let settings = state.change_settings(patch).await?;
    Ok(Json(settings.view(&state.config)))
}

/// Tests a suite connection with the typed values, or what is saved, as `/api/status` checks it. Nothing is saved.
#[utoipa::path(
    post, path = "/api/settings/check", tag = "settings", request_body = SuiteCheckRequest,
    responses((status = 200, body = ServiceStatus), (status = 400, body = ErrorBody))
)]
pub(crate) async fn check(
    State(state): State<AppState>,
    Json(request): Json<SuiteCheckRequest>,
) -> ApiResult<Json<ServiceStatus>> {
    let settings = Settings::load(&state.store, &state.config).await?;
    // A test of what is saved is also the newest answer for the status.
    if request.url.is_none() && request.key.is_none() {
        return Ok(Json(state.suite_checks.refresh(&state.http, &settings, request.service).await));
    }
    let key = request.key.as_ref().map(Secret::expose);
    let connection = settings.connection(request.service, request.url.as_deref(), key)?;
    Ok(Json(suite_check::check(&state.http, &settings, request.service, connection).await))
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    /// Each change reads what is saved before it writes. A saved key must not reach an address it was not saved with,
    /// and what the server goes on with must be what was saved last.
    #[tokio::test]
    async fn two_changes_at_once_end_as_if_one_came_after_the_other() {
        let harness = crate::app_tests::harness(true).await;
        let state = &harness.state;
        let change = async |fields: serde_json::Value| {
            let fields = serde_json::from_value(fields).unwrap();
            patch(State(state.clone()), Json(fields)).await.map(drop).unwrap();
        };
        for round in 0..40 {
            change(json!({"hearth_url": null, "hearth_key": null})).await;
            tokio::join!(
                change(json!({"hearth_url": "http://ours:1", "hearth_key": "our key"})),
                change(json!({"hearth_url": "http://theirs:1"})),
            );
            let saved = Settings::load(&state.store, &state.config).await.unwrap();
            let theirs = saved.hearth_url.as_deref() == Some("http://theirs:1");
            assert!(!(theirs && saved.hearth_key.is_some()), "round {round}: the key went to the other address");
            assert_eq!(state.settings.get(), saved, "round {round}: the server goes on with older settings");
        }
    }
}
