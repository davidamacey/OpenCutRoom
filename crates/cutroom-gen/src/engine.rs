//! The few engine routes generation needs, over the engine's loopback address. The server supplies the address and
//! token (they change when the engine restarts). Routes follow `packages/shared/src/client.ts` at v0.1.1666.

use std::{sync::Arc, time::Duration};

use cutroom_core::id::safe_segment;
use reqwest::{Client, Method, RequestBuilder, Response};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::{error::GenError, gapfill::TimelineView, provider::Picture};

const CONNECT: Duration = Duration::from_secs(5);
const READ: Duration = Duration::from_secs(30);
const FRAME: Duration = Duration::from_secs(60);
/// The engine copies or probes the file before it answers.
const IMPORT: Duration = Duration::from_secs(10 * 60);
const MAX_JSON: usize = 32 * 1024 * 1024;
const MAX_FRAME: usize = 32 * 1024 * 1024;

/// Where the running engine listens.
#[derive(Clone)]
pub struct EngineConnection {
    /// `http://127.0.0.1:<port>`.
    pub base_url: String,
    /// The editor token.
    pub token: String,
}

/// Gives the current connection, or `None` while the engine is down.
pub type ConnectionSource = Arc<dyn Fn() -> Option<EngineConnection> + Send + Sync>;

/// The engine, as generation uses it.
#[derive(Clone)]
pub struct HttpEngine {
    client: Client,
    connection: ConnectionSource,
}

/// The parts of a project header generation reads.
#[derive(Debug, Clone)]
pub struct Header {
    /// The current version id.
    pub head: String,
    /// Project frame rate.
    pub fps: f64,
}

/// The parts of a media file generation reads.
#[derive(Debug, Clone, Deserialize)]
pub struct MediaInfo {
    /// `ingesting`, `ready` or `failed`.
    pub status: Option<String>,
    /// Seconds; absent for still pictures.
    pub duration: Option<f64>,
}

/// Refuse an id that could change a URL or a file path.
///
/// # Errors
/// [`GenError::Invalid`] naming `what`.
pub fn safe_id<'a>(id: &'a str, what: &str) -> Result<&'a str, GenError> {
    safe_segment(id).then_some(id).ok_or_else(|| GenError::Invalid(format!("That is not a usable {what} id.")))
}

impl HttpEngine {
    /// An engine client that follows no redirects.
    ///
    /// # Errors
    /// When the HTTP client cannot be built.
    pub fn new(connection: ConnectionSource) -> Result<Self, GenError> {
        let client = Client::builder()
            .connect_timeout(CONNECT)
            .redirect(reqwest::redirect::Policy::none())
            .no_proxy()
            .build()
            .map_err(|_| GenError::Engine("The engine client could not start.".into()))?;
        Ok(Self { client, connection })
    }

    fn request(&self, method: Method, path: &str, timeout: Duration) -> Result<RequestBuilder, GenError> {
        let to = (self.connection)().ok_or_else(|| GenError::Engine("The engine is not running.".into()))?;
        let url = format!("{}/api{path}", to.base_url.trim_end_matches('/'));
        Ok(self.client.request(method, url).bearer_auth(to.token).timeout(timeout))
    }

    async fn send(request: RequestBuilder) -> Result<Response, GenError> {
        let response = request.send().await.map_err(|_| GenError::Engine("The engine did not answer.".into()))?;
        if response.status().is_success() {
            return Ok(response);
        }
        let status = response.status();
        let body = read(response, 64 * 1024).await.unwrap_or_default();
        let value: Value = serde_json::from_slice(&body).unwrap_or_default();
        let message = value["error"]["message"]
            .as_str()
            .map_or_else(|| format!("The engine answered {}.", status.as_u16()), |m| m.chars().take(300).collect());
        Err(if status.is_client_error() { GenError::Refused(message) } else { GenError::Engine(message) })
    }

    async fn json(request: RequestBuilder) -> Result<Value, GenError> {
        let body = read(Self::send(request).await?, MAX_JSON).await?;
        serde_json::from_slice(&body).map_err(|_| unreadable())
    }

    async fn picture(request: RequestBuilder) -> Result<Picture, GenError> {
        let response = Self::send(request).await?;
        let content_type = response
            .headers()
            .get(reqwest::header::CONTENT_TYPE)
            .and_then(|v| v.to_str().ok())
            .filter(|v| v.starts_with("image/"))
            .ok_or_else(unreadable)?
            .to_string();
        Ok(Picture { bytes: read(response, MAX_FRAME).await?, content_type })
    }

    /// The head version and frame rate of `mix`, or of the mix open in the editor.
    ///
    /// # Errors
    /// [`GenError::NotFound`] when the project has no such mix, else [`GenError::Engine`].
    pub async fn header(&self, project: &str, mix: Option<&str>) -> Result<Header, GenError> {
        let project = safe_id(project, "project")?;
        let of = if let Some(mix) = mix {
            let path = format!("/projects/{project}/branches");
            let mut value = Self::json(self.request(Method::GET, &path, READ)?).await?;
            let mixes = value["branches"].as_array_mut().ok_or_else(unreadable)?;
            let found = mixes.iter_mut().find(|b| b["name"] == mix).map(Value::take);
            found.ok_or_else(|| GenError::NotFound("That mix is no longer in the project.".into()))?
        } else {
            let path = format!("/projects/{project}?view=header");
            Self::json(self.request(Method::GET, &path, READ)?).await?["project"].take()
        };
        let head = of["head"].as_str().ok_or_else(unreadable)?.to_string();
        let fps = of["settings"]["fps"].as_f64().filter(|f| *f > 0.0).ok_or_else(unreadable)?;
        Ok(Header { head, fps })
    }

    /// The timeline at `version` (`head` is the newest of the open mix), reduced to what generation reads.
    ///
    /// # Errors
    /// [`GenError::Engine`].
    pub async fn timeline(&self, project: &str, version: &str) -> Result<TimelineView, GenError> {
        serde_json::from_value(self.whole_timeline(project, version).await?).map_err(|_| unreadable())
    }

    /// The timeline at `version`, as the engine sends it.
    ///
    /// # Errors
    /// [`GenError::Engine`].
    pub async fn whole_timeline(&self, project: &str, version: &str) -> Result<Value, GenError> {
        let path =
            format!("/projects/{}/timeline?version={}", safe_id(project, "project")?, safe_id(version, "version")?);
        let mut value = Self::json(self.request(Method::GET, &path, READ)?).await?;
        Ok(value["timeline"].take())
    }

    /// One media file of a project.
    ///
    /// # Errors
    /// [`GenError::NotFound`] when the project has no such file, else [`GenError::Engine`].
    pub async fn media(&self, project: &str, media: &str) -> Result<MediaInfo, GenError> {
        let path = format!("/projects/{}/media?mediaId={}", safe_id(project, "project")?, safe_id(media, "media")?);
        let mut value = Self::json(self.request(Method::GET, &path, READ)?).await?;
        let first = value["media"].get_mut(0).map(Value::take);
        let first = first.ok_or_else(|| GenError::NotFound("That file is not in the project.".into()))?;
        serde_json::from_value(first).map_err(|_| unreadable())
    }

    /// Import a file the engine can read; returns the media id.
    ///
    /// # Errors
    /// [`GenError::Refused`] when the engine did not take the file, else [`GenError::Engine`].
    pub async fn import(&self, project: &str, body: &Value) -> Result<String, GenError> {
        let path = format!("/projects/{}/media/import", safe_id(project, "project")?);
        let value = Self::json(self.request(Method::POST, &path, IMPORT)?.json(body)).await?;
        value["media"]["id"].as_str().map(str::to_string).ok_or_else(unreadable)
    }

    /// Keep a line about a media file with it, such as its licence (at most 400 characters).
    ///
    /// # Errors
    /// [`GenError::Refused`] when the engine did not take it, else [`GenError::Engine`].
    pub async fn describe(&self, project: &str, media: &str, facts: &str) -> Result<(), GenError> {
        let path = format!("/projects/{}/media/{}/facts", safe_id(project, "project")?, safe_id(media, "media")?);
        Self::json(self.request(Method::PUT, &path, READ)?.json(&json!({ "facts": facts }))).await.map(drop)
    }

    /// Frame `frame` of the edited video at `version`.
    ///
    /// # Errors
    /// [`GenError::Engine`].
    pub async fn timeline_frame(&self, project: &str, version: &str, frame: u64) -> Result<Picture, GenError> {
        let path = format!(
            "/projects/{}/versions/{}/frame?frame={frame}&view=monitor",
            safe_id(project, "project")?,
            safe_id(version, "version")?
        );
        Self::picture(self.request(Method::GET, &path, FRAME)?).await
    }

    /// The frame of a source file at `time` seconds, 1280 wide.
    ///
    /// # Errors
    /// [`GenError::Engine`].
    pub async fn media_frame(&self, project: &str, media: &str, time: f64) -> Result<Picture, GenError> {
        let path = format!(
            "/projects/{}/media/{}/frame?t={time}&w=1280",
            safe_id(project, "project")?,
            safe_id(media, "media")?
        );
        Self::picture(self.request(Method::GET, &path, FRAME)?).await
    }

    /// Propose timeline ops as a change to review in `mix`, or in the one open in the editor; returns the change id.
    ///
    /// # Errors
    /// [`GenError::Engine`], also when the engine could not apply the ops.
    pub async fn propose(
        &self,
        project: &str,
        mix: Option<&str>,
        ops: Value,
        description: &str,
    ) -> Result<String, GenError> {
        let path = format!("/projects/{}/changes?summary=true", safe_id(project, "project")?);
        let mut body = json!({ "ops": ops, "description": description });
        if let Some(mix) = mix {
            body["branch"] = mix.into();
        }
        let value = Self::json(self.request(Method::POST, &path, IMPORT)?.json(&body)).await?;
        if let Some(reason) = value["notApplied"]["reason"].as_str() {
            return Err(GenError::Engine(reason.chars().take(300).collect()));
        }
        value["change"]["id"].as_str().map(str::to_string).ok_or_else(unreadable)
    }
}

fn unreadable() -> GenError {
    GenError::Engine("The engine sent an unreadable answer.".into())
}

async fn read(mut response: Response, max: usize) -> Result<Vec<u8>, GenError> {
    let mut body = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(|_| unreadable())? {
        if body.len() + chunk.len() > max {
            return Err(unreadable());
        }
        body.extend_from_slice(&chunk);
    }
    Ok(body)
}

#[cfg(test)]
mod tests {
    use super::safe_id;

    #[test]
    fn an_id_is_a_plain_segment_of_at_most_128() {
        let fine = |value: &str| safe_id(value, "clip").is_ok();
        assert!(fine("a-B_9"));
        assert!(fine(&"a".repeat(128)));
        for bad in ["", &"a".repeat(129), ".", "..", "a.b", "a/b", "é"] {
            assert!(!fine(bad), "{bad}");
        }
    }
}
