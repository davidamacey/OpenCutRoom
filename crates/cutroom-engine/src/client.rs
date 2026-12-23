//! A small typed client for the engine routes `cutroom` itself calls (contract: Scarlet `packages/shared/src/client.ts`
//! at v0.1.1538; paths are `/api` + the client method's path). Answers stay `serde_json::Value` where `cutroom` only
//! passes them on; each call has a timeout and uses the editor token.

use std::time::Duration;

use reqwest::Method;
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};

use crate::supervisor::{EngineHandle, EngineReady};

/// Timeout of an ordinary call.
const CALL_TIMEOUT: Duration = Duration::from_secs(60);
/// Longest wait the engine may hold a render wait open (`waitForRender` seconds), plus margin.
const RENDER_WAIT_SECS: u64 = 50;

/// Why an engine call failed.
#[derive(Debug, thiserror::Error)]
pub enum ClientError {
    /// The engine is not ready.
    #[error("the engine is not running")]
    NotReady,
    /// The request could not be sent or timed out.
    #[error("the engine did not answer: {0}")]
    Http(#[from] reqwest::Error),
    /// The engine answered with an error (`{error:{code,message}}`).
    #[error("the engine refused ({status}): {message}")]
    Status {
        /// HTTP status.
        status: u16,
        /// The engine's error code.
        code: Option<String>,
        /// The engine's message.
        message: String,
    },
}

/// Typed calls to the engine. Cheap to clone.
#[derive(Clone, Debug)]
pub struct EngineClient {
    engine: EngineHandle,
    http: reqwest::Client,
}

/// What `requestRender` takes (`RenderRequest`, `packages/shared/src/api.ts`).
#[derive(Clone, Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RenderRequest {
    /// Timeline version; `None` for head.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub version: Option<u64>,
    /// `full` or `export`.
    pub kind: String,
    /// `preview` or `delivery`.
    pub quality: String,
    /// `{height?, omitCaptions?, bestQuality?}`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub export_options: Option<Value>,
}

impl EngineClient {
    /// A client for the engine behind `engine`.
    #[must_use]
    pub fn new(engine: EngineHandle, http: reqwest::Client) -> Self {
        Self { engine, http }
    }

    fn ready(&self) -> Result<EngineReady, ClientError> {
        self.engine.ready().ok_or(ClientError::NotReady)
    }

    /// Calls `/api<path>` and decodes the JSON answer.
    ///
    /// # Errors
    /// [`ClientError`].
    pub async fn call<T: DeserializeOwned>(
        &self,
        method: Method,
        path: &str,
        body: Option<&Value>,
        timeout: Duration,
    ) -> Result<T, ClientError> {
        let ready = self.ready()?;
        let mut request = self
            .http
            .request(method, format!("{}/api{path}", ready.base_url()))
            .bearer_auth(ready.editor_token.expose())
            .timeout(timeout);
        if let Some(body) = body {
            request = request.json(body);
        }
        let reply = request.send().await?;
        let status = reply.status();
        if status.is_success() {
            return Ok(reply.json().await?);
        }
        let error: Value = reply.json().await.unwrap_or(Value::Null);
        Err(ClientError::Status {
            status: status.as_u16(),
            code: error["error"]["code"].as_str().map(str::to_owned),
            message: error["error"]["message"].as_str().unwrap_or("no message").to_owned(),
        })
    }

    /// `PATCH /api/settings` (`updateSettings`).
    ///
    /// # Errors
    /// [`ClientError`].
    pub async fn update_settings(&self, patch: &Value) -> Result<Value, ClientError> {
        self.call(Method::PATCH, "/settings", Some(patch), CALL_TIMEOUT).await
    }

    /// `GET /api/projects/:id` (`project`): `{project, summary, timeline}`.
    ///
    /// # Errors
    /// [`ClientError`].
    pub async fn project(&self, project: &str) -> Result<Value, ClientError> {
        self.call(Method::GET, &format!("/projects/{project}"), None, CALL_TIMEOUT).await
    }

    /// `POST /api/projects/:id/media/import` with `{path}` (`importMedia`): `{media}`.
    ///
    /// # Errors
    /// [`ClientError`].
    pub async fn import_media(&self, project: &str, path: &str, name: Option<&str>) -> Result<Value, ClientError> {
        let mut body = json!({ "path": path });
        if let Some(name) = name {
            body["name"] = json!(name);
        }
        self.call(Method::POST, &format!("/projects/{project}/media/import"), Some(&body), CALL_TIMEOUT).await
    }

    /// `POST /api/projects/:id/renders` (`requestRender`): `{render}`.
    ///
    /// # Errors
    /// [`ClientError`].
    pub async fn request_render(&self, project: &str, request: &RenderRequest) -> Result<Value, ClientError> {
        let body = serde_json::to_value(request).unwrap_or(Value::Null);
        self.call(Method::POST, &format!("/projects/{project}/renders"), Some(&body), CALL_TIMEOUT).await
    }

    /// `GET /api/renders/:id?wait=N` (`waitForRender`): `{render, waited?}`, held up to N seconds.
    ///
    /// # Errors
    /// [`ClientError`].
    pub async fn wait_for_render(&self, render: &str) -> Result<Value, ClientError> {
        let path = format!("/renders/{render}?wait={RENDER_WAIT_SECS}");
        self.call(Method::GET, &path, None, Duration::from_secs(RENDER_WAIT_SECS + 30)).await
    }

    /// `POST /api/projects/:id/versions/:v/handoff` (`handoff`): `{files, mediaBytes, staging?, processedAudio?}`.
    /// `folder` is the folder as the editing computer will see it (only used to build URLs).
    ///
    /// # Errors
    /// [`ClientError`].
    pub async fn handoff(
        &self,
        project: &str,
        version: &str,
        folder: &str,
        processed_audio: bool,
    ) -> Result<Value, ClientError> {
        let mut body = json!({ "folder": folder });
        if processed_audio {
            body["includeProcessedAudio"] = json!(true);
        }
        let path = format!("/projects/{project}/versions/{version}/handoff");
        self.call(Method::POST, &path, Some(&body), Duration::from_secs(600)).await
    }

    /// The URL of a render's file on loopback, with the bearer to send (`renderFileUrl`).
    ///
    /// # Errors
    /// [`ClientError::NotReady`].
    pub fn render_file_url(&self, render: &str) -> Result<String, ClientError> {
        Ok(format!("{}/api/renders/{render}/file", self.ready()?.base_url()))
    }
}

#[cfg(test)]
mod tests {
    use axum::Json;
    use axum::http::{HeaderMap, StatusCode};
    use axum::routing::{patch, post};
    use cutroom_core::Secret;
    use tokio::sync::watch;

    use super::*;
    use crate::supervisor::EngineStatus;

    async fn fake_engine() -> u16 {
        let app = axum::Router::new()
            .route(
                "/api/settings",
                patch(|headers: HeaderMap, Json(body): Json<Value>| async move {
                    let auth = headers.get("authorization").and_then(|v| v.to_str().ok()).unwrap_or("").to_owned();
                    Json(json!({ "auth": auth, "got": body }))
                }),
            )
            .route(
                "/api/projects/{id}/media/import",
                post(|| async {
                    (
                        StatusCode::BAD_REQUEST,
                        Json(json!({ "error": { "code": "bad_path", "message": "No such file." } })),
                    )
                }),
            );
        let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
        let port = listener.local_addr().unwrap().port();
        tokio::spawn(async move { axum::serve(listener, app).await });
        port
    }

    #[tokio::test]
    async fn sends_the_editor_token_and_reads_engine_errors() {
        let port = fake_engine().await;
        let (_tx, rx) =
            watch::channel(EngineStatus::Ready(EngineReady { port, editor_token: Secret::new("ed"), version: None }));
        let client = EngineClient::new(EngineHandle::from_receiver(rx), reqwest::Client::new());
        let answer = client.update_settings(&json!({ "a": 1 })).await.unwrap();
        assert_eq!(answer["auth"], "Bearer ed");
        assert_eq!(answer["got"]["a"], 1);
        let err = client.import_media("p", "/x", None).await.unwrap_err();
        assert!(
            matches!(&err, ClientError::Status { status: 400, code: Some(c), message } if c == "bad_path" && message == "No such file."),
            "{err:?}"
        );
        let (_tx2, starting) = watch::channel(EngineStatus::Starting);
        let idle = EngineClient::new(EngineHandle::from_receiver(starting), reqwest::Client::new());
        assert!(matches!(idle.project("p").await, Err(ClientError::NotReady)));
    }
}
