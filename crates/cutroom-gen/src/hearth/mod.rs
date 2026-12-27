//! The Hearth provider: status, videos and sound on the gateway, pictures on the swap server, prompt rewriting on the chat
//! server. Field names follow `hearth/gateway/hearth_gateway/{routes,jobs,status}.py` on `feat/hearth`.

mod http;
mod library;
mod sound;
mod status;

use std::{path::Path, time::Duration};

use base64::{Engine as _, engine::general_purpose::STANDARD};
use cutroom_core::id::safe_segment;
use reqwest::{Client, RequestBuilder, Url, multipart};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::{
    error::GenError,
    library::{AddSound, ImportState, LibrarySounds, SoundSearch},
    provider::{
        BoxFuture, Capability, Catalog, GenerationProvider, ImageRequest, Picture, Shown, SoundState, VideoRequest,
        VideoState,
    },
    sound::SoundRequest,
};

const CONNECT: Duration = Duration::from_secs(5);
const SHORT: Duration = Duration::from_secs(15);
const UPLOAD: Duration = Duration::from_secs(60);
/// A cold model load plus one picture was measured at 500 s; llama-swap also queues behind a running video.
const PICTURE: Duration = Duration::from_secs(25 * 60);
const DOWNLOAD: Duration = Duration::from_secs(5 * 60);
const CHAT: Duration = Duration::from_secs(3 * 60);
const MAX_STATUS: usize = 1024 * 1024;
const MAX_PICTURE: usize = 64 * 1024 * 1024;
const MAX_VIDEO: u64 = 2 * 1024 * 1024 * 1024;

/// The video choices offered. The status feed does not carry them; the defaults are Hearth's registry values.
#[derive(Debug, Clone, PartialEq)]
pub struct VideoChoices {
    /// Sizes offered, `WxH`.
    pub sizes: Vec<String>,
    /// Size used when none is asked for.
    pub default_size: String,
    /// Length used when none is asked for.
    pub default_seconds: f64,
    /// Longest clip.
    pub max_seconds: f64,
}

/// Where Hearth is and what to offer. `Debug` hides the key.
#[derive(Clone)]
pub struct HearthConfig {
    /// The gateway (status, videos and sound).
    pub gateway_url: String,
    /// The swap server (pictures); without it image models are not offered.
    pub swap_url: Option<String>,
    /// The chat server (prompt rewriting); it takes no key.
    pub chat_url: Option<String>,
    /// The Hearth API key, sent to the gateway and the swap server only.
    pub api_key: String,
    /// Video choices.
    pub video: VideoChoices,
    /// Picture sizes offered.
    pub image_sizes: Vec<String>,
    /// Picture size used when none is asked for.
    pub default_image_size: String,
}

/// The picture and chat servers beside a gateway at one of Hearth's own addresses (its service names on its network,
/// its loopback ports on its host: `compose/hearth.yaml` and `scripts/hearth.sh`).
fn neighbours(gateway: &str) -> Option<(String, String)> {
    let (swap, chat) = match root(gateway) {
        "http://hearth-gateway:8000" => ("http://hearth-swap:8080", "http://vllm-glimmer-gptq:8000"),
        "http://127.0.0.1:8032" => ("http://127.0.0.1:8031", "http://127.0.0.1:8018"),
        "http://localhost:8032" => ("http://localhost:8031", "http://localhost:8018"),
        _ => return None,
    };
    Some((swap.into(), chat.into()))
}

impl HearthConfig {
    /// A gateway and key with Hearth's default choices. The picture and chat addresses are filled in for Hearth's own
    /// gateway addresses; for any other, set them on the result.
    #[must_use]
    pub fn new(gateway_url: impl Into<String>, api_key: impl Into<String>) -> Self {
        let words = |list: &[&str]| list.iter().map(|s| (*s).to_string()).collect();
        let gateway_url = gateway_url.into();
        let (swap_url, chat_url) = neighbours(&gateway_url).unzip();
        Self {
            gateway_url,
            swap_url,
            chat_url,
            api_key: api_key.into(),
            video: VideoChoices {
                sizes: words(&["960x544", "544x960"]),
                default_size: "960x544".into(),
                default_seconds: 5.0,
                max_seconds: 10.0,
            },
            image_sizes: words(&["1344x768", "768x1344", "1024x1024"]),
            default_image_size: "1344x768".into(),
        }
    }
}

impl std::fmt::Debug for HearthConfig {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("HearthConfig").field("gateway_url", &self.gateway_url).finish_non_exhaustive()
    }
}

/// [`GenerationProvider`] over Hearth.
#[derive(Debug, Clone)]
pub struct HearthProvider {
    config: HearthConfig,
    client: Client,
}

#[derive(Deserialize)]
struct VideoRecord {
    id: String,
    status: String,
    error: Option<VideoError>,
}

#[derive(Deserialize)]
struct VideoError {
    message: String,
}

impl VideoRecord {
    fn state(&self) -> VideoState {
        match self.status.as_str() {
            "queued" => VideoState::Queued,
            "completed" => VideoState::Completed,
            "failed" => VideoState::Failed(match &self.error {
                Some(e) => format!("Hearth could not make the video: {}.", http::one_line(&e.message)),
                None => "Hearth could not make the video.".into(),
            }),
            _ => VideoState::Running,
        }
    }
}

/// A server address without a trailing slash or `/v1`, so both ways of writing it work.
fn root(url: &str) -> &str {
    let url = url.trim_end_matches('/');
    url.strip_suffix("/v1").unwrap_or(url)
}

impl HearthProvider {
    /// A provider that follows no redirects, so the key never leaves the configured servers. A proxy from the
    /// environment is used as [`cutroom_core::net`] says; the picture and chat servers are beside the gateway.
    ///
    /// # Errors
    /// When the HTTP client cannot be built.
    pub fn new(config: HearthConfig) -> Result<Self, GenError> {
        let client = cutroom_core::net::client_builder(&config.gateway_url)
            .connect_timeout(CONNECT)
            .build()
            .map_err(|e| http::transport(&e))?;
        Ok(Self { config, client })
    }

    fn gateway(&self, path: &str) -> String {
        format!("{}{path}", root(&self.config.gateway_url))
    }

    async fn send(&self, request: RequestBuilder) -> Result<reqwest::Response, GenError> {
        let response = request.send().await.map_err(|e| http::transport(&e))?;
        http::checked(response).await
    }

    async fn read_json<T: serde::de::DeserializeOwned>(
        &self,
        request: RequestBuilder,
        max: usize,
    ) -> Result<T, GenError> {
        let body = http::bounded(self.send(request).await?, max).await?;
        serde_json::from_slice(&body).map_err(|_| GenError::Upstream("Hearth sent an unreadable answer.".into()))
    }

    async fn read_catalog(&self) -> Result<Catalog, GenError> {
        let request = self.client.get(self.gateway("/v1/hearth/status")).bearer_auth(&self.config.api_key);
        let body = http::bounded(self.send(request.timeout(SHORT)).await?, MAX_STATUS).await?;
        status::parse(&body, &self.config).map_err(|_| GenError::Upstream("Hearth sent an unreadable status.".into()))
    }

    async fn make_picture(&self, request: &ImageRequest) -> Result<Picture, GenError> {
        let swap = self.config.swap_url.as_deref().ok_or(GenError::NotConfigured)?;
        let body = json!({ "model": request.model, "prompt": request.prompt, "n": 1, "size": request.size,
            "response_format": "b64_json" });
        let call = self
            .client
            .post(format!("{}/v1/images/generations", root(swap)))
            .bearer_auth(&self.config.api_key)
            .json(&body)
            .timeout(PICTURE);
        // Base64 is a third larger than the picture.
        let answer: serde_json::Value = self.read_json(call, MAX_PICTURE / 3 * 4 + 4096).await?;
        let item = &answer["data"][0];
        let unreadable = || GenError::Upstream("Hearth sent no picture.".into());
        let bytes = match (item["b64_json"].as_str(), item["url"].as_str()) {
            (Some(data), _) => STANDARD.decode(data).map_err(|_| unreadable())?,
            (None, Some(url)) => self.fetch_picture(swap, url).await?,
            (None, None) => return Err(unreadable()),
        };
        let content_type = sniff(&bytes).ok_or_else(unreadable)?.to_string();
        Ok(Picture { bytes, content_type })
    }

    /// A picture answered as a link; the key goes only to the swap server itself.
    async fn fetch_picture(&self, swap: &str, url: &str) -> Result<Vec<u8>, GenError> {
        let unreadable = || GenError::Upstream("Hearth sent an unusable picture address.".into());
        let base = Url::parse(root(swap)).map_err(|_| unreadable())?;
        let target = base.join(url).map_err(|_| unreadable())?;
        let mut request = self.client.get(target.clone()).timeout(DOWNLOAD);
        if target.origin() == base.origin() {
            request = request.bearer_auth(&self.config.api_key);
        }
        http::bounded(self.send(request).await?, MAX_PICTURE).await
    }

    async fn chat(&self, chat: &str, model: &str, system: &str, content: Value) -> Result<String, GenError> {
        // Reasoning counts against max_tokens, so the limit is well above a prompt's length.
        let body = json!({ "model": model, "max_tokens": 4096,
            "messages": [{ "role": "system", "content": system }, { "role": "user", "content": content }] });
        let call = self.client.post(format!("{}/v1/chat/completions", root(chat))).json(&body);
        let answer: Value = self.read_json(call.timeout(CHAT), MAX_STATUS).await?;
        answer["choices"][0]["message"]["content"]
            .as_str()
            .map(str::trim)
            .filter(|text| !text.is_empty())
            .map(str::to_string)
            .ok_or_else(|| GenError::Upstream("The chat model sent no prompt back.".into()))
    }

    async fn queue_video(&self, request: &VideoRequest) -> Result<String, GenError> {
        let mut form = multipart::Form::new()
            .text("model", request.model.clone())
            .text("prompt", request.prompt.clone())
            .text("seconds", request.seconds.to_string())
            .text("size", request.size.clone());
        // Hearth's gateway takes `input_reference` only; a model declaring `last-frame` means it takes the other too.
        for (field, name, frame) in [
            ("input_reference", "frame", &request.first_frame),
            ("last_frame_reference", "last-frame", &request.last_frame),
        ] {
            if let Some(frame) = frame {
                let part = multipart::Part::bytes(frame.bytes.clone())
                    .file_name(format!("{name}.{}", frame.extension()))
                    .mime_str(&frame.content_type)
                    .map_err(|_| GenError::Invalid("A frame has no usable type.".into()))?;
                form = form.part(field, part);
            }
        }
        let call = self.client.post(self.gateway("/v1/videos")).bearer_auth(&self.config.api_key);
        let record: VideoRecord = self.read_json(call.multipart(form).timeout(UPLOAD), MAX_STATUS).await?;
        // An unavailable model answers 200 with the job already failed.
        match record.state() {
            VideoState::Failed(reason) => Err(GenError::Unavailable(reason)),
            _ => Ok(record.id),
        }
    }

    fn video_url(&self, id: &str, tail: &str) -> Result<String, GenError> {
        if !safe_segment(id) {
            return Err(GenError::Upstream("Hearth sent an unusable video id.".into()));
        }
        Ok(self.gateway(&format!("/v1/videos/{id}{tail}")))
    }
}

/// The request's words and each picture after its label, as `OpenAI` content parts.
fn with_pictures(user: &str, pictures: &[Shown]) -> Value {
    let mut parts = vec![json!({ "type": "text", "text": user })];
    for shown in pictures {
        let url = format!("data:{};base64,{}", shown.picture.content_type, STANDARD.encode(&shown.picture.bytes));
        parts.push(json!({ "type": "text", "text": shown.label }));
        parts.push(json!({ "type": "image_url", "image_url": { "url": url } }));
    }
    Value::Array(parts)
}

/// The picture type from its first bytes.
fn sniff(bytes: &[u8]) -> Option<&'static str> {
    if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        Some("image/png")
    } else if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        Some("image/jpeg")
    } else if bytes.len() > 12 && bytes.starts_with(b"RIFF") && &bytes[8..12] == b"WEBP" {
        Some("image/webp")
    } else {
        None
    }
}

impl GenerationProvider for HearthProvider {
    fn capabilities(&self) -> &'static [Capability] {
        &[
            Capability::T2v,
            Capability::I2v,
            Capability::LastFrame,
            Capability::Image,
            Capability::Music,
            Capability::SoundEffect,
        ]
    }

    fn catalog(&self) -> BoxFuture<'_, Result<Catalog, GenError>> {
        Box::pin(self.read_catalog())
    }

    fn image<'a>(&'a self, request: &'a ImageRequest) -> BoxFuture<'a, Result<Picture, GenError>> {
        Box::pin(self.make_picture(request))
    }

    fn start_video<'a>(&'a self, request: &'a VideoRequest) -> BoxFuture<'a, Result<String, GenError>> {
        Box::pin(self.queue_video(request))
    }

    fn video_state<'a>(&'a self, id: &'a str) -> BoxFuture<'a, Result<VideoState, GenError>> {
        Box::pin(async move {
            let call = self.client.get(self.video_url(id, "")?).bearer_auth(&self.config.api_key);
            let record: VideoRecord = self.read_json(call.timeout(SHORT), MAX_STATUS).await?;
            Ok(record.state())
        })
    }

    fn save_video<'a>(&'a self, id: &'a str, target: &'a Path) -> BoxFuture<'a, Result<(), GenError>> {
        Box::pin(async move {
            let call = self.client.get(self.video_url(id, "/content")?).bearer_auth(&self.config.api_key);
            http::save(self.send(call.timeout(DOWNLOAD)).await?, target, MAX_VIDEO).await
        })
    }

    fn start_sound<'a>(&'a self, request: &'a SoundRequest) -> BoxFuture<'a, Result<String, GenError>> {
        Box::pin(self.queue_sound(request))
    }

    fn sound_state<'a>(&'a self, id: &'a str) -> BoxFuture<'a, Result<SoundState, GenError>> {
        Box::pin(self.read_sound(id))
    }

    fn cancel_sound<'a>(&'a self, id: &'a str) -> BoxFuture<'a, Result<(), GenError>> {
        Box::pin(self.end_sound(id))
    }

    fn save_sound<'a>(&'a self, id: &'a str, target: &'a Path) -> BoxFuture<'a, Result<(), GenError>> {
        Box::pin(async move {
            let call = self.client.get(self.sound_url("outputs", id, "")?).bearer_auth(&self.config.api_key);
            http::save(self.send(call.timeout(DOWNLOAD)).await?, target, sound::MAX_SOUND).await
        })
    }

    fn library_ready(&self) -> BoxFuture<'_, Result<(), GenError>> {
        Box::pin(self.library_state())
    }

    fn search_sounds<'a>(&'a self, search: &'a SoundSearch) -> BoxFuture<'a, Result<LibrarySounds, GenError>> {
        Box::pin(self.search_library(search))
    }

    fn start_import<'a>(&'a self, sound: &'a AddSound) -> BoxFuture<'a, Result<String, GenError>> {
        Box::pin(self.queue_import(sound))
    }

    fn import_state<'a>(&'a self, id: &'a str) -> BoxFuture<'a, Result<ImportState, GenError>> {
        Box::pin(self.read_import(id))
    }

    fn rewrite<'a>(
        &'a self,
        model: &'a str,
        system: &'a str,
        user: &'a str,
        pictures: &'a [Shown],
    ) -> BoxFuture<'a, Result<String, GenError>> {
        Box::pin(async move {
            let chat = self.config.chat_url.as_deref().ok_or(GenError::NotConfigured)?;
            if !pictures.is_empty() {
                match self.chat(chat, model, system, with_pictures(user, pictures)).await {
                    // A model without vision refuses the request; the words alone still make a prompt.
                    Err(error @ GenError::Invalid(_)) => {
                        tracing::warn!(%error, "the chat model did not take the pictures");
                    }
                    answered => return answered,
                }
            }
            self.chat(chat, model, system, json!(user)).await
        })
    }
}

#[cfg(test)]
mod library_tests;
#[cfg(test)]
mod sound_tests;
#[cfg(test)]
mod tests;
