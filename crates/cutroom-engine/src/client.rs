//! A small typed client for the engine routes `cutroom` itself calls (contract: Scarlet `packages/shared/src/client.ts`
//! at v0.1.1538; paths are `/api` + the client method's path). Answers stay `serde_json::Value` where `cutroom` only
//! passes them on; each call has a timeout and uses the editor token.

use std::time::Duration;

use reqwest::Method;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};

use crate::supervisor::{EngineHandle, EngineReady};

/// Timeout of an ordinary call.
const CALL_TIMEOUT: Duration = Duration::from_secs(60);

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

impl EngineClient {
    /// A client for the engine behind `engine`.
    #[must_use]
    pub fn new(engine: EngineHandle, http: reqwest::Client) -> Self {
        Self { engine, http }
    }

    pub(crate) fn ready(&self) -> Result<EngineReady, ClientError> {
        self.engine.ready().ok_or(ClientError::NotReady)
    }

    fn request(&self, method: Method, path: &str, timeout: Duration) -> Result<reqwest::RequestBuilder, ClientError> {
        let ready = self.ready()?;
        Ok(self
            .http
            .request(method, format!("{}/api{path}", ready.base_url()))
            .bearer_auth(ready.editor_token.expose())
            .timeout(timeout))
    }

    /// Reads an engine error answer (`{error:{code,message}}`).
    async fn refused(reply: reqwest::Response) -> ClientError {
        let status = reply.status();
        let error: Value = reply.json().await.unwrap_or(Value::Null);
        ClientError::Status {
            status: status.as_u16(),
            code: error["error"]["code"].as_str().map(str::to_owned),
            message: error["error"]["message"].as_str().unwrap_or("no message").to_owned(),
        }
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
        let mut request = self.request(method, path, timeout)?;
        if let Some(body) = body {
            request = request.json(body);
        }
        let reply = request.send().await?;
        if reply.status().is_success() {
            return Ok(reply.json().await?);
        }
        Err(Self::refused(reply).await)
    }

    /// Calls `/api<path>` for a route that answers with no body (`204`), such as a release.
    ///
    /// # Errors
    /// [`ClientError`].
    pub async fn call_empty(&self, method: Method, path: &str, timeout: Duration) -> Result<(), ClientError> {
        let reply = self.request(method, path, timeout)?.send().await?;
        if reply.status().is_success() {
            return Ok(());
        }
        Err(Self::refused(reply).await)
    }

    /// Calls `GET /api<path>` and hands back the answer for the caller to stream (a render's file).
    ///
    /// # Errors
    /// [`ClientError`].
    pub async fn stream(&self, path: &str, timeout: Duration) -> Result<reqwest::Response, ClientError> {
        let reply = self.request(Method::GET, path, timeout)?.send().await?;
        if reply.status().is_success() {
            return Ok(reply);
        }
        Err(Self::refused(reply).await)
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
