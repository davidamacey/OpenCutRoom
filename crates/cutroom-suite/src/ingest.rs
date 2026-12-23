//! `POST /curation/projects/{p}/ingest/bulk`: asks `OpenProcessor` to take in the films folder.
//! Needs a person's `op_` key with `curation.write` (plan correction C1). Videos are registered by
//! the metadata scan that follows the run, so the run's own counts do not include them.

use std::time::Duration;

use reqwest::redirect::Policy;
use reqwest::{Client, StatusCode, Url};
use serde::{Deserialize, Serialize};

const TIMEOUT: Duration = Duration::from_secs(30);
/// An ingest run or an error body is far smaller.
const MAX_BODY: usize = 256 * 1024;
/// The tag `OpenProcessor` records on the items of a run.
const SOURCE_TAG: &str = "opencutroom";

/// The run `OpenProcessor` started.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct IngestRun {
    /// Its id, for `GET .../ingest/bulk/{run_id}`.
    pub run_id: String,
    /// `queued`, `running` and so on.
    pub status: String,
}

/// Why no run was started. Never holds the key.
#[derive(Debug, thiserror::Error)]
pub enum IngestError {
    /// The library address is not an `http` or `https` URL.
    #[error("the OpenProcessor address is not a web address")]
    Address,
    /// The call did not get an answer.
    #[error("OpenProcessor did not answer: {0}")]
    Http(#[from] reqwest::Error),
    /// `OpenProcessor` said no.
    #[error("OpenProcessor refused ({status}): {reason}")]
    Refused {
        /// The HTTP status.
        status: u16,
        /// Its error code or message.
        reason: String,
    },
    /// The answer was not a run.
    #[error("OpenProcessor sent an answer that could not be read")]
    Answer,
}

#[derive(Serialize)]
struct Body<'a> {
    folder: &'a str,
    source: &'static str,
}

fn url(base_url: &str, project: &str) -> Result<Url, IngestError> {
    let mut url = Url::parse(base_url).map_err(|_| IngestError::Address)?;
    if !matches!(url.scheme(), "http" | "https") {
        return Err(IngestError::Address);
    }
    url.path_segments_mut()
        .map_err(|()| IngestError::Address)?
        .pop_if_empty()
        .extend(["curation", "projects", project, "ingest", "bulk"]);
    Ok(url)
}

/// The sentence in an error body; `detail` is an object, a list or a string.
fn reason(body: &[u8]) -> String {
    let detail = serde_json::from_slice::<serde_json::Value>(body)
        .ok()
        .and_then(|mut v| v.get_mut("detail").map(serde_json::Value::take))
        .unwrap_or_default();
    let said = match &detail {
        serde_json::Value::String(text) => Some(text.as_str()),
        serde_json::Value::Array(items) => items.first().and_then(|i| i["msg"].as_str()),
        other => other["message"].as_str().or_else(|| other["error"].as_str()),
    };
    said.unwrap_or("no reason given").chars().take(300).collect()
}

/// Starts a bulk ingest of `folder`, a path as the `OpenProcessor` API container sees it, into
/// `project`. The same `idempotency_key` (8 to 190 characters) starts one run only.
///
/// # Errors
///
/// [`IngestError`] when the address is unusable, the call fails or `OpenProcessor` refuses it,
/// for example with `bulk_ingest_busy` while the project has a run going.
pub async fn ingest_folder(
    base_url: &str,
    api_key: &str,
    project: &str,
    folder: &str,
    idempotency_key: &str,
) -> Result<IngestRun, IngestError> {
    // No redirects and no proxy: the key goes to the configured address only.
    let client = Client::builder().timeout(TIMEOUT).redirect(Policy::none()).no_proxy().build()?;
    let mut response = client
        .post(url(base_url, project)?)
        .bearer_auth(api_key)
        .header("Idempotency-Key", idempotency_key)
        .json(&Body { folder, source: SOURCE_TAG })
        .send()
        .await?;
    let status = response.status();
    let mut body = Vec::new();
    while let Some(chunk) = response.chunk().await? {
        if body.len() + chunk.len() > MAX_BODY {
            return Err(IngestError::Answer);
        }
        body.extend_from_slice(&chunk);
    }
    if status != StatusCode::ACCEPTED {
        return Err(IngestError::Refused { status: status.as_u16(), reason: reason(&body) });
    }
    serde_json::from_slice(&body).map_err(|_| IngestError::Answer)
}

#[cfg(test)]
mod tests {
    use axum::Json;
    use axum::Router;
    use axum::extract::State;
    use axum::http::{HeaderMap, Uri};
    use std::sync::{Arc, Mutex};

    use super::*;

    type Seen = Arc<Mutex<Vec<(String, HeaderMap, serde_json::Value)>>>;

    /// A stand-in `OpenProcessor` on loopback that records the call and gives one answer.
    async fn serve(status: u16, answer: serde_json::Value) -> (String, Seen) {
        let seen = Seen::default();
        let app =
            Router::new()
                .fallback(
                    move |State(seen): State<Seen>,
                          uri: Uri,
                          headers: HeaderMap,
                          Json(body): Json<serde_json::Value>| async move {
                        seen.lock().expect("lock").push((uri.path().to_owned(), headers, body));
                        let status = axum::http::StatusCode::from_u16(status).expect("status");
                        (status, Json(answer))
                    },
                )
                .with_state(seen.clone());
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.expect("bind");
        let base = format!("http://{}", listener.local_addr().expect("address"));
        tokio::spawn(async move { axum::serve(listener, app).await });
        (base, seen)
    }

    #[tokio::test]
    async fn posts_the_folder_with_the_key() {
        let run = serde_json::json!({"run_id": "run-9", "status": "queued", "project": "family"});
        let (base, seen) = serve(202, run).await;

        let started = ingest_folder(&base, "op_key", "family", "/films", "cutroom-film-1").await.expect("started");

        assert_eq!(started.run_id, "run-9");
        assert_eq!(started.status, "queued");
        let seen = seen.lock().expect("lock");
        let (path, headers, body) = &seen[0];
        assert_eq!(path, "/curation/projects/family/ingest/bulk");
        assert_eq!(headers["authorization"], "Bearer op_key");
        assert_eq!(headers["idempotency-key"], "cutroom-film-1");
        assert_eq!(*body, serde_json::json!({"folder": "/films", "source": "opencutroom"}));
    }

    #[tokio::test]
    async fn a_refusal_carries_the_reason_and_not_the_key() {
        let answer = serde_json::json!(
            {"detail": {"error": "bulk_ingest_busy", "message": "A run is going."}}
        );
        let (base, _) = serve(409, answer).await;

        let error = ingest_folder(&base, "op_key", "family", "/films", "cutroom-film-1").await.expect_err("refused");

        assert_eq!(error.to_string(), "OpenProcessor refused (409): A run is going.");
    }

    #[test]
    fn every_shape_of_detail_is_read() {
        assert_eq!(reason(br#"{"detail":"nope"}"#), "nope");
        assert_eq!(reason(br#"{"detail":[{"msg":"bad folder"}]}"#), "bad folder");
        assert_eq!(reason(br#"{"detail":{"error":"scope_missing"}}"#), "scope_missing");
        assert_eq!(reason(b"<html>"), "no reason given");
    }

    #[test]
    fn the_project_stays_one_path_segment() {
        let url = url("http://op:4603/", "a/../b").expect("url");
        assert_eq!(url.path(), "/curation/projects/a%2F..%2Fb/ingest/bulk");
        assert!(matches!(super::url("file:///etc", "p"), Err(IngestError::Address)));
    }
}
