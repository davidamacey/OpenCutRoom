//! Long-lived background tasks of the server: set the engine's settings (transcription, from the server's settings,
//! and image generation), and purge expired sessions. Each ends when `shutdown` is cancelled.

use std::time::Duration;

use cutroom_core::Settings;
use cutroom_engine::{Backoff, EngineStatus};
use tokio::sync::{Notify, watch};
use tokio_util::sync::CancellationToken;

use crate::image_generation;
use crate::state::AppState;
use crate::transcription::{self, Outcome};

/// First and longest wait before the transcription service or the engine is asked again.
const RETRY_FIRST: Duration = Duration::from_secs(5);
const RETRY_MAX: Duration = Duration::from_secs(300);
const SESSION_PURGE_EVERY: Duration = Duration::from_secs(3600);

/// Sets the engine's settings (see [`apply_engine_settings`]) each time the engine becomes ready or the server's
/// settings change, and again after a while when that did not work.
pub async fn follow_engine_settings(state: AppState, shutdown: CancellationToken) {
    let apply = || apply_engine_settings(state.clone());
    tokio::select! {
        () = keep_applied(state.engine.subscribe(), &state.settings_changed, apply) => {}
        () = shutdown.cancelled() => {}
    }
}

/// Turns the engine's own image generators off and points its transcription at `OpenTranscribe`.
async fn apply_engine_settings(state: AppState) -> Outcome {
    let images = image_generation::turn_off(&state.engine_client).await;
    let transcription = apply_transcription(state).await;
    if images == Outcome::TryAgain { images } else { transcription }
}

async fn apply_transcription(state: AppState) -> Outcome {
    match Settings::load(&state.store, &state.config).await {
        Ok(settings) => {
            transcription::configure_engine(&state.config, &settings, &state.engine_client, &state.http).await
        }
        Err(e) => {
            tracing::warn!(error = %e, "could not read the settings");
            Outcome::TryAgain
        }
    }
}

/// Runs `apply` when the engine is ready, again after each change of the engine or the settings, and while it says
/// [`Outcome::TryAgain`] after a wait that doubles from [`RETRY_FIRST`] to [`RETRY_MAX`]. Ends with the engine's
/// supervisor.
async fn keep_applied<F: Future<Output = Outcome>>(
    mut engine: watch::Receiver<EngineStatus>,
    settings_changed: &Notify,
    apply: impl Fn() -> F,
) {
    let mut backoff = Backoff::new(RETRY_FIRST, RETRY_MAX, Duration::MAX);
    loop {
        if engine.wait_for(|s| matches!(s, EngineStatus::Ready(_))).await.is_err() {
            return;
        }
        let again = apply().await == Outcome::TryAgain;
        let wait = if again { backoff.wait_after(Duration::ZERO) } else { Duration::MAX };
        tokio::select! {
            changed = engine.changed() => if changed.is_err() { return } else { backoff.reset() },
            () = settings_changed.notified() => backoff.reset(),
            () = tokio::time::sleep(wait), if again => {}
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

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};

    use axum::routing::get;
    use axum::{Json, Router};
    use cutroom_core::{Secret, now_ms};
    use cutroom_engine::EngineReady;
    use serde_json::{Value, json};
    use tokio::time::Instant;

    use super::*;

    fn ready() -> EngineStatus {
        EngineStatus::Ready(EngineReady { port: 4000, editor_token: Secret::new("t"), version: None })
    }

    /// Runs [`keep_applied`] on a paused clock with `outcomes`, the last one repeated; answers the seconds at which it
    /// applied, up to `until`. The settings change at `saved`.
    async fn applied_at(outcomes: &'static [Outcome], saved: Option<u64>, until: u64) -> Vec<u64> {
        let (_engine, status) = watch::channel(ready());
        let (changed, times) = (Arc::new(Notify::new()), Arc::new(Mutex::new(Vec::new())));
        let (notify, seen, start) = (Arc::clone(&changed), Arc::clone(&times), Instant::now());
        let task = tokio::spawn(async move {
            let apply = || {
                let mut seen = seen.lock().unwrap();
                seen.push(start.elapsed().as_secs());
                std::future::ready(outcomes[(seen.len() - 1).min(outcomes.len() - 1)])
            };
            keep_applied(status, &changed, apply).await;
        });
        if let Some(at) = saved {
            tokio::time::sleep(Duration::from_secs(at)).await;
            notify.notify_one();
        }
        tokio::time::sleep_until(start + Duration::from_secs(until)).await;
        task.abort();
        times.lock().unwrap().clone()
    }

    #[tokio::test(start_paused = true)]
    async fn a_service_that_was_down_is_tried_again_until_it_answers() {
        let at =
            applied_at(&[Outcome::TryAgain, Outcome::TryAgain, Outcome::TryAgain, Outcome::Done], None, 7200).await;
        assert_eq!(at, [0, 5, 15, 35]);
    }

    #[tokio::test(start_paused = true)]
    async fn a_service_that_stays_down_is_asked_every_five_minutes() {
        let at = applied_at(&[Outcome::TryAgain], None, 1600).await;
        assert_eq!(at, [0, 5, 15, 35, 75, 155, 315, 615, 915, 1215, 1515]);
    }

    #[tokio::test(start_paused = true)]
    async fn saved_settings_are_applied_at_once_and_start_the_waits_over() {
        let at = applied_at(&[Outcome::TryAgain], Some(100), 120).await;
        assert_eq!(at, [0, 5, 15, 35, 75, 100, 105, 115]);
    }

    #[tokio::test]
    async fn the_engine_is_set_when_it_becomes_ready() {
        let h = crate::app_tests::harness(false).await;
        let sent: Arc<Mutex<Vec<Value>>> = Arc::default();
        let seen = sent.clone();
        let settings = get(|| async { Json(json!({ "settings": { "transcription": {} } })) });
        let app = Router::new().route(
            "/api/settings",
            settings.patch(move |Json(body): Json<Value>| async move {
                seen.lock().unwrap().push(body);
                Json(json!({}))
            }),
        );
        let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
        let port = listener.local_addr().unwrap().port();
        tokio::spawn(async move { axum::serve(listener, app).await });
        let shutdown = CancellationToken::new();
        let task = tokio::spawn(follow_engine_settings(h.state.clone(), shutdown.clone()));
        tokio::time::sleep(Duration::from_millis(100)).await;
        assert!(sent.lock().unwrap().is_empty(), "sent before the engine was ready");
        h.engine_on(port);
        let arrived = async {
            while sent.lock().unwrap().is_empty() {
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
        };
        tokio::time::timeout(Duration::from_secs(5), arrived).await.expect("nothing was sent to the ready engine");
        assert_eq!(*sent.lock().unwrap(), [json!({ "imageGeneration": "off" })]);
        shutdown.cancel();
        tokio::time::timeout(Duration::from_secs(5), task).await.expect("still running").unwrap();
    }

    #[tokio::test]
    async fn expired_sessions_go_and_the_stop_is_seen() {
        let h = crate::app_tests::harness(false).await;
        let store = h.state.store.clone();
        store.insert_session(vec![1; 32], now_ms() - 1000).await.unwrap();
        store.insert_session(vec![2; 32], now_ms() + 60_000).await.unwrap();
        let shutdown = CancellationToken::new();
        let task = tokio::spawn(purge_sessions(h.state.clone(), shutdown.clone()));
        // The task purges first and then waits an hour, so it has purged once it is seen waiting.
        tokio::time::sleep(Duration::from_millis(300)).await;
        assert_eq!(store.purge_expired_sessions().await.unwrap(), 0, "the expired session was still there");
        assert!(store.session_valid(vec![2; 32]).await.unwrap());
        shutdown.cancel();
        tokio::time::timeout(Duration::from_secs(5), task).await.expect("still running").unwrap();
    }
}
