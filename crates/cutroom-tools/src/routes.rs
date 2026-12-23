//! The tool routes under `/tools`, their bearer auth, and the `OpenAPI` document Open `WebUI` reads. Each operation's
//! `operation_id` is the tool's name in Open `WebUI`, and its `description` is what the model is told.

use axum::body::Bytes;
use axum::extract::rejection::{JsonRejection, QueryRejection};
use axum::extract::{DefaultBodyLimit, FromRequestParts, Path, Query, State};
use axum::http::header;
use axum::http::request::Parts;
use axum::routing::{get, post};
use axum::{Json, Router};
use serde::Deserialize;
use utoipa::openapi::security::{HttpAuthScheme, HttpBuilder, SecurityScheme};
use utoipa::{IntoParams, Modify, OpenApi};

use crate::error::ToolError;
use crate::host::ToolsHost;
use crate::keys::{Caller, Scope};
use crate::limit::Class;
use crate::service;
use crate::wire::{
    EditStarted, ExportFilm, ExportList, ExportStarted, ProjectLinks, ProjectList, ProjectStatus, StartEdit,
};

/// Largest request body: the longest instruction, escaped, with room to spare.
const BODY_MAX: usize = 32 * 1024;

/// A request with any valid key, within its read rate.
pub(crate) struct Reader;

/// A request with a `read+run` key, within its run rate.
pub(crate) struct Runner;

async fn caller<S: ToolsHost>(parts: &Parts, host: &S) -> Result<Caller, ToolError> {
    let value = parts.headers.get(header::AUTHORIZATION).and_then(|v| v.to_str().ok());
    let key = value.and_then(|v| v.split_once(' ')).filter(|(scheme, _)| scheme.eq_ignore_ascii_case("bearer"));
    let key = key.ok_or(ToolError::Unauthorized)?.1.trim();
    host.tools().keys().verify(key).await?.ok_or(ToolError::Unauthorized)
}

impl<S: ToolsHost> FromRequestParts<S> for Reader {
    type Rejection = ToolError;

    async fn from_request_parts(parts: &mut Parts, host: &S) -> Result<Self, ToolError> {
        let caller = caller(parts, host).await?;
        host.tools().inner.limits.take(caller.id, Class::Read)?;
        Ok(Self)
    }
}

impl<S: ToolsHost> FromRequestParts<S> for Runner {
    type Rejection = ToolError;

    async fn from_request_parts(parts: &mut Parts, host: &S) -> Result<Self, ToolError> {
        let caller = caller(parts, host).await?;
        if caller.scope != Scope::ReadRun {
            return Err(ToolError::ReadOnly);
        }
        host.tools().inner.limits.take(caller.id, Class::Run)?;
        Ok(Self)
    }
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub(crate) struct ProjectsQuery {
    /// Only projects whose name contains these words.
    #[param(nullable = false)]
    search: Option<String>,
    /// `next_cursor` of the page before.
    #[param(nullable = false)]
    cursor: Option<String>,
    /// How many, 1 to 50 (default 20).
    #[param(nullable = false)]
    limit: Option<u32>,
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub(crate) struct ExportsQuery {
    /// Only this project's exports.
    #[param(nullable = false)]
    project_id: Option<String>,
    /// How many, 1 to 25 (default 10).
    #[param(nullable = false)]
    limit: Option<u32>,
}

fn query<T>(query: Result<Query<T>, QueryRejection>) -> Result<T, ToolError> {
    query.map(|Query(q)| q).map_err(|e| ToolError::Invalid(e.body_text()))
}

#[utoipa::path(
    get, path = "/projects", operation_id = "cutroom_list_projects",
    description = "List video projects in OpenCutRoom, most recently changed first, with how many edits wait for review.",
    params(ProjectsQuery),
    responses((status = 200, body = ProjectList))
)]
async fn list_projects<S: ToolsHost>(
    _: Reader,
    State(host): State<S>,
    q: Result<Query<ProjectsQuery>, QueryRejection>,
) -> Result<Json<ProjectList>, ToolError> {
    let q = query(q)?;
    service::list_projects(&host, q.search, q.cursor, q.limit).await.map(Json)
}

#[utoipa::path(
    get, path = "/projects/{project_id}", operation_id = "cutroom_project_status",
    description = "Show one video project: its media, edits waiting for review, what the AI assistant is working on, and running jobs with progress.",
    params(("project_id" = String, Path, description = "Project id from cutroom_list_projects")),
    responses((status = 200, body = ProjectStatus))
)]
async fn project_status<S: ToolsHost>(
    _: Reader,
    State(host): State<S>,
    Path(project_id): Path<String>,
) -> Result<Json<ProjectStatus>, ToolError> {
    service::project_status(&host, &project_id).await.map(Json)
}

#[utoipa::path(
    get, path = "/exports", operation_id = "cutroom_recent_exports",
    description = "List recent film and Final Cut exports with their state, progress and file name.",
    params(ExportsQuery),
    responses((status = 200, body = ExportList))
)]
async fn recent_exports<S: ToolsHost>(
    _: Reader,
    State(host): State<S>,
    q: Result<Query<ExportsQuery>, QueryRejection>,
) -> Result<Json<ExportList>, ToolError> {
    let q = query(q)?;
    service::recent_exports(&host, q.project_id, q.limit).await.map(Json)
}

#[utoipa::path(
    post, path = "/projects/{project_id}/edits", operation_id = "cutroom_start_edit",
    description = "Ask the OpenCutRoom assistant to edit a project. The edits are proposals the owner reviews in OpenCutRoom. Only call this when the person asked for an edit.",
    params(("project_id" = String, Path, description = "Project id from cutroom_list_projects")),
    request_body = StartEdit,
    responses((status = 200, body = EditStarted))
)]
async fn start_edit<S: ToolsHost>(
    _: Runner,
    State(host): State<S>,
    Path(project_id): Path<String>,
    body: Result<Json<StartEdit>, JsonRejection>,
) -> Result<Json<EditStarted>, ToolError> {
    let Json(body) = body.map_err(|e| ToolError::Invalid(e.body_text()))?;
    service::start_edit(&host, &project_id, body).await.map(Json)
}

#[utoipa::path(
    post, path = "/projects/{project_id}/film", operation_id = "cutroom_export_film",
    description = "Export the project's current video as a finished MP4 in the films folder. Only call this when the person asked for an export.",
    params(("project_id" = String, Path, description = "Project id from cutroom_list_projects")),
    request_body = ExportFilm,
    responses((status = 200, body = ExportStarted))
)]
async fn export_film<S: ToolsHost>(
    _: Runner,
    State(host): State<S>,
    Path(project_id): Path<String>,
    body: Bytes,
) -> Result<Json<ExportStarted>, ToolError> {
    // Every field is optional, so a caller may send no body at all.
    let body: ExportFilm = if body.is_empty() {
        ExportFilm::default()
    } else {
        serde_json::from_slice(&body).map_err(|e| ToolError::Invalid(format!("The request body is wrong: {e}")))?
    };
    service::export_film(&host, &project_id, body.quality.unwrap_or_default()).await.map(Json)
}

#[utoipa::path(
    get, path = "/projects/{project_id}/link", operation_id = "cutroom_open_link",
    description = "Get the links that open a project in OpenCutRoom.",
    params(("project_id" = String, Path, description = "Project id from cutroom_list_projects")),
    responses((status = 200, body = ProjectLinks))
)]
async fn open_link<S: ToolsHost>(
    _: Reader,
    State(host): State<S>,
    Path(project_id): Path<String>,
) -> Result<Json<ProjectLinks>, ToolError> {
    service::project_links(&host, &project_id).await.map(Json)
}

struct ToolKeyAuth;

impl Modify for ToolKeyAuth {
    fn modify(&self, openapi: &mut utoipa::openapi::OpenApi) {
        let scheme = SecurityScheme::Http(HttpBuilder::new().scheme(HttpAuthScheme::Bearer).build());
        openapi.components.get_or_insert_default().add_security_scheme("toolKey", scheme);
    }
}

/// The `OpenAPI` document of the tool server, served at `/tools/openapi.json`. Paths are relative to `/tools`, so the
/// address given to Open `WebUI` ends in `/tools` and its default `openapi.json` finds this document.
#[derive(OpenApi)]
#[openapi(
    info(
        title = "OpenCutRoom",
        description = "What the video editor OpenCutRoom is doing, and starting an edit or an export there."
    ),
    servers((url = "/tools")),
    paths(list_projects, project_status, recent_exports, start_edit, export_film, open_link),
    security(("toolKey" = [])),
    modifiers(&ToolKeyAuth)
)]
pub struct ToolsApi;

/// The routes under `/tools`. They authenticate with tool keys, so the server must mount them outside its login.
pub fn router<S: ToolsHost>() -> Router<S> {
    let tools = Router::new()
        .route("/openapi.json", get(|| async { Json(ToolsApi::openapi()) }))
        .route("/projects", get(list_projects::<S>))
        .route("/projects/{project_id}", get(project_status::<S>))
        .route("/projects/{project_id}/edits", post(start_edit::<S>))
        .route("/projects/{project_id}/film", post(export_film::<S>))
        .route("/projects/{project_id}/link", get(open_link::<S>))
        .route("/exports", get(recent_exports::<S>))
        .layer(DefaultBodyLimit::max(BODY_MAX));
    Router::new().nest("/tools", tools)
}
