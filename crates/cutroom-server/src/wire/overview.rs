//! The contact sheets (`cutroom_suite::overview`): `ffmpeg` from the config, and a folder under `imports/` for the
//! copies it reads, where the start-up sweep clears what a kill leaves behind.

use std::path::PathBuf;

use cutroom_suite::overview::OverviewState;
use utoipa_axum::router::OpenApiRouter;

use crate::state::AppState;

/// The sheet routes, with their full `/api` paths.
#[must_use]
pub fn router() -> OpenApiRouter<AppState> {
    cutroom_suite::overview::router()
}

impl OverviewState for AppState {
    fn ffmpeg(&self) -> PathBuf {
        self.config.ffmpeg.clone()
    }

    fn sheet_folder(&self) -> PathBuf {
        self.config.data_dir.join("imports").join("overview")
    }
}
