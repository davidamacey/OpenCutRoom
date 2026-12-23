//! `GET /api/files?dir=&cursor=&limit=`: browse the media roots, read-only.

use axum::Json;
use axum::extract::{Query, State};
use axum::http::StatusCode;
use cutroom_core::PageRequest;
use serde::Deserialize;

use crate::error::{ApiError, ApiResult, ErrorBody};
use crate::files::{self, FileList, FilesError};
use crate::state::AppState;

/// Query of `GET /api/files`.
#[derive(Deserialize, utoipa::IntoParams)]
#[into_params(parameter_in = Query)]
pub struct FilesQuery {
    /// Absolute folder path; default the first media root.
    dir: Option<String>,
    /// From the previous page's `next_cursor`.
    cursor: Option<String>,
    /// 1–200, default 50.
    limit: Option<u32>,
}

/// One page of a folder under the media roots: folders first, then by name; no dotfiles.
#[utoipa::path(
    get, path = "/api/files", tag = "files", params(FilesQuery),
    responses(
        (status = 200, body = FileList),
        (status = 403, description = "Outside the media folders", body = ErrorBody),
        (status = 404, body = ErrorBody),
    )
)]
pub(crate) async fn list(State(state): State<AppState>, Query(q): Query<FilesQuery>) -> ApiResult<Json<FileList>> {
    let page = PageRequest::new(q.cursor, q.limit)?;
    let roots = state.config.media_roots.clone();
    let listed = tokio::task::spawn_blocking(move || files::list(&roots, q.dir.as_deref(), &page))
        .await
        .map_err(|e| ApiError::internal(&e))?;
    listed.map(Json).map_err(|e| match e {
        FilesError::Outside => ApiError::forbidden(e.to_string()),
        FilesError::NotFound | FilesError::NoRoots => ApiError::new(StatusCode::NOT_FOUND, "not_found", e.to_string()),
        FilesError::Invalid(message) => ApiError::invalid(message),
    })
}
