//! The server lane's `/api` routes. Each handler is a thin adapter over a service in `cutroom-core` or this crate.

pub mod assistant;
pub mod files;
pub mod jobs;
pub mod settings;
pub mod status;

use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;

use crate::state::AppState;

/// `/api/status`, `/api/settings`, `/api/assistant`, `/api/files`, `/api/jobs`.
pub fn router() -> OpenApiRouter<AppState> {
    OpenApiRouter::new()
        .routes(routes!(status::status))
        .routes(routes!(settings::get, settings::patch))
        .routes(routes!(settings::check))
        .routes(routes!(assistant::get, assistant::patch))
        .routes(routes!(assistant::check))
        .routes(routes!(assistant::claude_login))
        .routes(routes!(files::list))
        .routes(routes!(jobs::list))
        .routes(routes!(jobs::get))
        .routes(routes!(jobs::cancel))
}
