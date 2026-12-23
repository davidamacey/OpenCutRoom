//! Long-lived background tasks of the server: follow the settings into the engine's transcription, and purge expired
//! sessions. Each ends when `shutdown` is cancelled.

use std::time::Duration;

use cutroom_core::Settings;
use cutroom_engine::EngineStatus;
use tokio_util::sync::CancellationToken;

use crate::state::AppState;
use crate::transcription;

const SESSION_PURGE_EVERY: Duration = Duration::from_secs(3600);

/// Points the engine's transcription at `OpenTranscribe` each time the engine becomes ready or the settings change.
pub async fn follow_transcription(state: AppState, shutdown: CancellationToken) {
    let mut engine = state.engine.subscribe();
    loop {
        tokio::select! {
            ready = engine.wait_for(|s| matches!(s, EngineStatus::Ready(_))) => if ready.is_err() { return },
            () = shutdown.cancelled() => return,
        }
        match Settings::load(&state.store, &state.config).await {
            Ok(settings) => {
                transcription::configure_engine(&state.config, &settings, &state.engine_client, &state.http).await;
            }
            Err(e) => tracing::warn!(error = %e, "could not read the settings"),
        }
        tokio::select! {
            changed = engine.changed() => if changed.is_err() { return },
            () = state.settings_changed.notified() => {}
            () = shutdown.cancelled() => return,
        }
    }
}

/// Deletes expired sessions every hour.
pub async fn purge_sessions(state: AppState, shutdown: CancellationToken) {
    loop {
        match state.store.purge_expired_sessions().await {
            Ok(0) => {}
            Ok(n) => tracing::info!(removed = n, "expired sessions removed"),
            Err(e) => tracing::warn!(error = %e, "could not remove expired sessions"),
        }
        tokio::select! {
            () = tokio::time::sleep(SESSION_PURGE_EVERY) => {}
            () = shutdown.cancelled() => return,
        }
    }
}
