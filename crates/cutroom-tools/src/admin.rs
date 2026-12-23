//! Making, listing and revoking tool keys, for the settings page. These routes check nothing themselves: the server
//! mounts them inside its login, like every other `/api` route.

use axum::extract::rejection::{JsonRejection, QueryRejection};
use axum::extract::{DefaultBodyLimit, Path, Query, State};
use axum::http::StatusCode;
use axum::routing::{delete, get};
use axum::{Json, Router};
use serde::Deserialize;
use utoipa::{IntoParams, OpenApi, ToSchema};

use crate::error::ToolError;
use crate::host::ToolsHost;
use crate::keys::{NewToolKey, Scope, ToolKeyPage};

/// A key to make.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct CreateToolKey {
    /// A name to recognise it by, for example `Open WebUI`.
    pub name: String,
    /// What it may do.
    pub scope: Scope,
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub(crate) struct KeysQuery {
    /// `next_cursor` of the page before.
    cursor: Option<String>,
    /// How many, 1 to 200 (default 50).
    limit: Option<u32>,
}

#[utoipa::path(
    get, path = "/api/tools/keys", operation_id = "list_tool_keys", tag = "tools",
    params(KeysQuery),
    responses((status = 200, body = ToolKeyPage))
)]
async fn list_keys<S: ToolsHost>(
    State(host): State<S>,
    q: Result<Query<KeysQuery>, QueryRejection>,
) -> Result<Json<ToolKeyPage>, ToolError> {
    let Query(q) = q.map_err(|e| ToolError::Invalid(e.body_text()))?;
    host.tools().keys().list(q.cursor, q.limit).await.map(Json)
}

#[utoipa::path(
    post, path = "/api/tools/keys", operation_id = "create_tool_key", tag = "tools",
    request_body = CreateToolKey,
    responses((status = 201, description = "The key, answered only this once", body = NewToolKey))
)]
async fn create_key<S: ToolsHost>(
    State(host): State<S>,
    body: Result<Json<CreateToolKey>, JsonRejection>,
) -> Result<(StatusCode, Json<NewToolKey>), ToolError> {
    let Json(body) = body.map_err(|e| ToolError::Invalid(e.body_text()))?;
    let key = host.tools().keys().create(&body.name, body.scope).await?;
    Ok((StatusCode::CREATED, Json(key)))
}

#[utoipa::path(
    delete, path = "/api/tools/keys/{id}", operation_id = "revoke_tool_key", tag = "tools",
    params(("id" = String, Path, description = "The key's id")),
    responses((status = 204, description = "Revoked"), (status = 404, description = "No such key"))
)]
async fn revoke_key<S: ToolsHost>(State(host): State<S>, Path(id): Path<String>) -> Result<StatusCode, ToolError> {
    host.tools().keys().revoke(&id).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// The key routes' part of the server's `OpenAPI` document.
#[derive(OpenApi)]
#[openapi(paths(list_keys, create_key, revoke_key))]
pub struct ToolKeysApi;

/// The key routes. Mount them behind the login: whoever reaches them can make a key.
pub fn key_router<S: ToolsHost>() -> Router<S> {
    Router::new()
        .route("/api/tools/keys", get(list_keys::<S>).post(create_key::<S>))
        .route("/api/tools/keys/{id}", delete(revoke_key::<S>))
        .layer(DefaultBodyLimit::max(4096))
}
