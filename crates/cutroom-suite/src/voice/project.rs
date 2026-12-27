//! The calls the voice jobs make on Scarlet's editing engine, over loopback with the editor token. Routes follow
//! `apps/server/src/routes/{timeline,media,changes}.ts` at v0.1.1666.

use std::path::Path;
use std::time::Duration;

use cutroom_core::id::safe_segment;
use reqwest::{Method, RequestBuilder, multipart};
use serde::Deserialize;
use serde_json::{Value, json};
use tokio_util::sync::CancellationToken;

use super::{ProjectEngineAddress, VoiceError, http};

const SERVICE: &str = "The editing engine";
/// The largest source file copied to cut its sound out.
const MAX_SOURCE: u64 = 64 * 1024 * 1024 * 1024;
/// How long the engine may take to read an uploaded file.
const INGEST: Duration = Duration::from_secs(300);

/// One media file of a project.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MediaInfo {
    /// Its name.
    pub name: String,
    /// `video`, `audio` or `image`.
    pub kind: String,
    /// `ingesting`, `ready` or `failed`.
    #[serde(default)]
    pub status: Option<String>,
    /// Seconds.
    #[serde(default)]
    pub duration: Option<f64>,
    /// Whether a video has sound.
    #[serde(default)]
    pub has_audio: Option<bool>,
    /// The stream choice made in the media bin.
    #[serde(default)]
    pub audio_track: Option<Value>,
    /// Its audio streams.
    #[serde(default)]
    pub audio_streams: Vec<Value>,
    /// Pictures a second of a video.
    #[serde(default)]
    pub fps: Option<f64>,
    /// Whether one can see through its picture.
    #[serde(default)]
    pub has_alpha: Option<bool>,
    /// What its colours are, as the engine read them (`mediaSchema.ts`, `color`).
    #[serde(default)]
    pub color: Option<Value>,
}

impl MediaInfo {
    /// Whether it has sound.
    #[must_use]
    pub fn has_sound(&self) -> bool {
        self.kind == "audio" || self.has_audio == Some(true)
    }
}

/// Refuses an id that could change a URL.
///
/// # Errors
/// [`VoiceError::BadRequest`].
pub fn safe_id(id: &str) -> Result<&str, VoiceError> {
    safe_segment(id).then_some(id).ok_or_else(|| VoiceError::BadRequest("That is not a usable id.".into()))
}

fn unreadable() -> VoiceError {
    VoiceError::upstream(SERVICE, "the answer could not be read.")
}

/// The engine, as the voice jobs use it.
#[derive(Debug)]
pub struct ProjectEngine {
    http: reqwest::Client,
    address: ProjectEngineAddress,
    base: String,
}

impl ProjectEngine {
    /// A client for the running engine.
    ///
    /// # Errors
    /// [`VoiceError`] when the address is not usable.
    pub fn new(address: ProjectEngineAddress) -> Result<Self, VoiceError> {
        let base = http::base_url(SERVICE, &address.base_url)?;
        Ok(Self { http: http::client(SERVICE, &base)?, address, base })
    }

    fn request(&self, method: Method, path: &str, timeout: Duration) -> RequestBuilder {
        self.http
            .request(method, format!("{}/api{path}", self.base))
            .bearer_auth(self.address.token.expose())
            .timeout(timeout)
    }

    /// The head version of one mix. The engine's timeline route reads only the open mix or a version by its id.
    async fn mix_head(&self, project: &str, mix: &str) -> Result<String, VoiceError> {
        let path = format!("/projects/{}/branches", safe_id(project)?);
        let value: Value = http::json(SERVICE, self.request(Method::GET, &path, http::REQUEST)).await?;
        let found = value["branches"].as_array().ok_or_else(unreadable)?.iter().find(|b| b["name"] == mix);
        let head = found.and_then(|b| b["head"].as_str());
        head.map(str::to_owned).ok_or_else(|| VoiceError::NotFound("That mix is no longer in the project.".into()))
    }

    /// The newest timeline of `mix`, or of the mix open in the editor.
    ///
    /// # Errors
    /// [`VoiceError`] when the engine does not answer with it, or the project has no such mix.
    pub async fn timeline(&self, project: &str, mix: Option<&str>) -> Result<Value, VoiceError> {
        let head = match mix {
            Some(mix) => self.mix_head(project, mix).await?,
            None => "head".to_owned(),
        };
        let path = format!("/projects/{}/timeline?version={}", safe_id(project)?, safe_id(&head)?);
        let mut value: Value = http::json(SERVICE, self.request(Method::GET, &path, http::REQUEST)).await?;
        let timeline = value["timeline"].take();
        if timeline["tracks"].is_array() { Ok(timeline) } else { Err(unreadable()) }
    }

    /// One media file.
    ///
    /// # Errors
    /// [`VoiceError::NotFound`] when the project has no such file.
    pub async fn media(&self, project: &str, media: &str) -> Result<MediaInfo, VoiceError> {
        let path = format!("/projects/{}/media?mediaId={}", safe_id(project)?, safe_id(media)?);
        let mut value: Value = http::json(SERVICE, self.request(Method::GET, &path, http::REQUEST)).await?;
        let first = value["media"].get_mut(0).map(Value::take);
        let first = first.ok_or_else(|| VoiceError::NotFound("That file is not in the project.".into()))?;
        serde_json::from_value(first).map_err(|_| unreadable())
    }

    /// Copies a media file's original to `dest`.
    ///
    /// # Errors
    /// [`VoiceError`].
    pub async fn download(&self, media: &str, dest: &Path) -> Result<(), VoiceError> {
        let path = format!("/media/{}/file", safe_id(media)?);
        http::download(SERVICE, self.request(Method::GET, &path, http::TRANSFER), dest, MAX_SOURCE).await
    }

    /// Adds `file` to the project as audio called `name`; returns the media id.
    ///
    /// # Errors
    /// [`VoiceError`].
    pub async fn upload(&self, project: &str, file: &Path, name: &str) -> Result<String, VoiceError> {
        self.upload_as("audio", project, file, name).await
    }

    /// [`Self::upload`] for a file of another `kind`: `video`, `audio` or `image`.
    ///
    /// # Errors
    /// [`VoiceError`].
    pub async fn upload_as(
        &self,
        kind: &'static str,
        project: &str,
        file: &Path,
        name: &str,
    ) -> Result<String, VoiceError> {
        let part = multipart::Part::file(file).await?.file_name(name.to_owned());
        let form = multipart::Form::new().text("kind", kind).part("file", part);
        let path = format!("/projects/{}/media", safe_id(project)?);
        let request = self.request(Method::POST, &path, http::TRANSFER).multipart(form);
        let value: Value = http::json(SERVICE, request).await?;
        value["media"]["id"].as_str().map(str::to_owned).ok_or_else(unreadable)
    }

    /// Waits until the engine has read the file.
    ///
    /// # Errors
    /// [`VoiceError`] when it cannot read it or takes too long.
    pub async fn wait_ready(
        &self,
        project: &str,
        media: &str,
        cancel: &CancellationToken,
    ) -> Result<MediaInfo, VoiceError> {
        let poll = async {
            loop {
                let info = self.media(project, media).await?;
                match info.status.as_deref() {
                    Some("failed") => return Err(VoiceError::upstream(SERVICE, "it could not read the new file.")),
                    Some("ingesting") => tokio::time::sleep(Duration::from_secs(1)).await,
                    _ => return Ok(info),
                }
            }
        };
        tokio::select! {
            () = cancel.cancelled() => Err(VoiceError::Cancelled),
            info = tokio::time::timeout(INGEST, poll) => {
                info.unwrap_or_else(|_| Err(VoiceError::upstream(SERVICE, "reading the new file took too long.")))
            }
        }
    }

    /// Proposes `ops` as a change to review in `mix`, or in the one open in the editor; returns the change id.
    ///
    /// # Errors
    /// [`VoiceError`], also when the engine could not apply them.
    pub async fn propose(
        &self,
        project: &str,
        mix: Option<&str>,
        ops: &[Value],
        description: &str,
    ) -> Result<String, VoiceError> {
        let path = format!("/projects/{}/changes?summary=true", safe_id(project)?);
        let mut body = json!({ "ops": ops, "description": description });
        if let Some(mix) = mix {
            body["branch"] = mix.into();
        }
        let request = self.request(Method::POST, &path, http::TRANSFER).json(&body);
        let value: Value = http::json(SERVICE, request).await?;
        if let Some(reason) = value["notApplied"]["reason"].as_str() {
            return Err(VoiceError::upstream(SERVICE, reason));
        }
        value["change"]["id"].as_str().map(str::to_owned).ok_or_else(unreadable)
    }
}

#[cfg(test)]
mod tests {
    use super::safe_id;

    #[test]
    fn an_id_is_a_plain_segment_of_at_most_128() {
        let fine = |value: &str| safe_id(value).is_ok();
        assert!(fine("a-B_9"));
        assert!(fine(&"a".repeat(128)));
        for bad in ["", &"a".repeat(129), ".", "..", "a.b", "a/b", "é"] {
            assert!(!fine(bad), "{bad}");
        }
    }
}
