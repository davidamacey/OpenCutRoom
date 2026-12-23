//! `GET /api/jobs`, `GET /api/jobs/{id}`, `POST /api/jobs/{id}/cancel`.

use axum::Json;
use axum::extract::{Path, Query, State};
use cutroom_core::{Job, JobFilter, Jobs, PageRequest};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::error::{ApiResult, ErrorBody};

/// Query of `GET /api/jobs`.
#[derive(Deserialize, utoipa::IntoParams)]
#[into_params(parameter_in = Query)]
pub struct JobQuery {
    /// Only this engine project's jobs.
    project: Option<String>,
    /// From the previous page's `next_cursor`.
    cursor: Option<String>,
    /// 1–200, default 50.
    limit: Option<u32>,
}

/// A page of jobs.
#[derive(Serialize, utoipa::ToSchema)]
pub struct JobList {
    /// Newest first.
    pub items: Vec<Job>,
    /// Pass back as `cursor`.
    pub next_cursor: Option<String>,
}

/// The answer of a route that starts a job (`202`).
#[derive(Serialize, utoipa::ToSchema)]
pub struct JobStarted {
    /// The new job.
    pub job: Job,
}

/// Lists jobs, newest first.
#[utoipa::path(
    get, path = "/api/jobs", tag = "jobs", params(JobQuery),
    responses((status = 200, body = JobList), (status = 400, body = ErrorBody))
)]
pub(crate) async fn list(State(jobs): State<Jobs>, Query(q): Query<JobQuery>) -> ApiResult<Json<JobList>> {
    let page = jobs.list(JobFilter { project: q.project }, PageRequest::new(q.cursor, q.limit)?).await?;
    Ok(Json(JobList { items: page.items, next_cursor: page.next_cursor }))
}

/// One job.
#[utoipa::path(
    get, path = "/api/jobs/{id}", tag = "jobs", params(("id" = Uuid, Path, description = "Job id")),
    responses((status = 200, body = Job), (status = 404, body = ErrorBody))
)]
pub(crate) async fn get(State(jobs): State<Jobs>, Path(id): Path<Uuid>) -> ApiResult<Json<Job>> {
    Ok(Json(jobs.get(id).await?))
}

/// Asks a job to stop; it ends `cancelled` shortly after.
#[utoipa::path(
    post, path = "/api/jobs/{id}/cancel", tag = "jobs", params(("id" = Uuid, Path, description = "Job id")),
    responses((status = 200, body = Job), (status = 404, body = ErrorBody), (status = 409, body = ErrorBody))
)]
pub(crate) async fn cancel(State(jobs): State<Jobs>, Path(id): Path<Uuid>) -> ApiResult<Json<Job>> {
    Ok(Json(jobs.cancel(id).await?))
}
