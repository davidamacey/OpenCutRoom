//! Keeps the engine's own image generators off: pictures come from Hearth only, whose models and licences are shown.
//! Left at its default, `auto`, the engine of the desktop app would use a signed-in Codex or Gemini and send it
//! prompts and project frames (`docs/design/20_scarlet_1683_features_plan.md` §2.4).

use cutroom_engine::EngineClient;
use serde_json::json;

use crate::transcription::Outcome;

/// Sets the engine's `imageGeneration` setting to `off` (Scarlet `packages/shared/src/api.ts`, `ServerSettings`).
pub async fn turn_off(engine: &EngineClient) -> Outcome {
    match engine.update_settings(&json!({ "imageGeneration": "off" })).await {
        Ok(_) => Outcome::Done,
        Err(e) => {
            tracing::warn!(error = %e, "could not turn the engine's image generators off");
            Outcome::TryAgain
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};

    use axum::http::StatusCode;
    use axum::routing::patch;
    use axum::{Json, Router};
    use cutroom_core::Secret;
    use cutroom_core::net::Clients;
    use cutroom_engine::{EngineHandle, EngineReady, EngineStatus};
    use serde_json::Value;
    use tokio::sync::watch;

    use super::*;

    /// A stand-in for the engine: it answers every change of its settings with `status` and keeps what was sent.
    async fn fake_engine(status: StatusCode) -> (u16, Arc<Mutex<Vec<Value>>>) {
        let patches: Arc<Mutex<Vec<Value>>> = Arc::default();
        let sent = patches.clone();
        let app = Router::new().route(
            "/api/settings",
            patch(move |Json(body): Json<Value>| async move {
                sent.lock().unwrap().push(body);
                (status, Json(json!({})))
            }),
        );
        let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
        let port = listener.local_addr().unwrap().port();
        tokio::spawn(async move { axum::serve(listener, app).await });
        (port, patches)
    }

    fn client(status: EngineStatus) -> (watch::Sender<EngineStatus>, EngineClient) {
        let (sender, receiver) = watch::channel(status);
        let http = Clients::build(|builder| builder).unwrap();
        (sender, EngineClient::new(EngineHandle::from_receiver(receiver), http.direct().clone()))
    }

    fn ready(port: u16) -> EngineStatus {
        EngineStatus::Ready(EngineReady { port, editor_token: Secret::new("editor"), version: None })
    }

    #[tokio::test]
    async fn a_ready_engine_is_told_to_generate_no_images() {
        let (port, patches) = fake_engine(StatusCode::OK).await;
        let (_status, engine) = client(ready(port));
        assert_eq!(turn_off(&engine).await, Outcome::Done);
        assert_eq!(*patches.lock().unwrap(), [json!({ "imageGeneration": "off" })]);
    }

    #[tokio::test]
    async fn an_engine_that_is_not_ready_or_refuses_is_told_again_later() {
        let (_status, starting) = client(EngineStatus::Starting);
        assert_eq!(turn_off(&starting).await, Outcome::TryAgain);
        let (port, _) = fake_engine(StatusCode::INTERNAL_SERVER_ERROR).await;
        let (_status, refusing) = client(ready(port));
        assert_eq!(turn_off(&refusing).await, Outcome::TryAgain);
    }
}
