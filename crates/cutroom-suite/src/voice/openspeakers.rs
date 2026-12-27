//! `OpenSpeakers`: its voices and one text-to-speech job at a time, over its `/api` routes (unauthenticated by
//! design; the key is sent when set, for a proxy in front). The audio engine has no text to speech.

use std::path::Path;
use std::time::Duration;

use cutroom_core::FailedPolls;
use cutroom_core::id::safe_dotted_segment;
use reqwest::{Method, RequestBuilder, StatusCode};
use serde::{Deserialize, Serialize};
use tokio_util::sync::CancellationToken;

use super::provider::{Progress, Speech, Voice};
use super::{Secret, VoiceError, VoiceLicence, http};

const SERVICE: &str = "OpenSpeakers";
/// `GenerateRequest.text` takes at most this many characters.
pub const MAX_SPEECH_CHARS: usize = 4096;
const POLL: Duration = Duration::from_millis(1500);
/// The longest one speech job is waited for, model loading included.
const JOB: Duration = Duration::from_secs(1200);
const MAX_AUDIO: u64 = 512 * 1024 * 1024;
/// Most models asked for their built-in voices.
const MAX_MODELS: usize = 64;

/// How to reach `OpenSpeakers`.
#[derive(Debug, Clone)]
pub struct SpeakersConfig {
    /// Its address.
    pub url: String,
    /// Sent as a bearer token when set.
    pub key: Option<Secret>,
}

/// The client.
#[derive(Debug)]
pub struct OpenSpeakers {
    http: reqwest::Client,
    base: String,
    key: Option<Secret>,
    poll: Duration,
}

#[derive(Debug, Deserialize)]
struct Model {
    id: String,
    name: String,
    enabled: bool,
    status: String,
    #[serde(default)]
    max_text_chars: Option<usize>,
    #[serde(default)]
    license: Option<String>,
}

impl Model {
    fn usable(&self) -> bool {
        self.enabled && self.status != "offline" && safe_dotted_segment(&self.id)
    }

    fn licence(&self) -> Option<VoiceLicence> {
        self.license.as_deref().and_then(VoiceLicence::named)
    }

    fn max_chars(&self) -> usize {
        self.max_text_chars.filter(|n| *n > 0).map_or(MAX_SPEECH_CHARS, |n| n.min(MAX_SPEECH_CHARS))
    }
}

#[derive(Deserialize)]
struct Builtin {
    id: String,
    name: String,
    #[serde(default)]
    language: Option<String>,
}

#[derive(Deserialize)]
struct Saved {
    id: String,
    name: String,
    model_id: String,
    #[serde(default)]
    works_with: Vec<String>,
    #[serde(default)]
    reference_language: Option<String>,
}

#[derive(Deserialize)]
struct SavedList {
    voices: Vec<Saved>,
}

#[derive(Serialize)]
struct Generate<'a> {
    model_id: &'a str,
    text: &'a str,
    voice_id: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    language: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    speed: Option<f32>,
    output_format: &'static str,
}

#[derive(Deserialize)]
struct Accepted {
    job_id: String,
}

#[derive(Deserialize)]
struct Job {
    status: String,
    #[serde(default)]
    error_message: Option<String>,
}

impl OpenSpeakers {
    /// A client for the configured server.
    ///
    /// # Errors
    /// [`VoiceError::NotConfigured`] when the address is not usable.
    pub fn new(config: SpeakersConfig) -> Result<Self, VoiceError> {
        let base = http::base_url(SERVICE, &config.url)?;
        Ok(Self { http: http::client(SERVICE, &base)?, base, key: config.key, poll: POLL })
    }

    /// Changes how often a speech job is polled.
    #[must_use]
    pub fn with_poll(mut self, poll: Duration) -> Self {
        self.poll = poll;
        self
    }

    fn request(&self, method: Method, path: &str, timeout: Duration) -> RequestBuilder {
        let request = self.http.request(method, format!("{}{path}", self.base)).timeout(timeout);
        match &self.key {
            Some(key) => request.bearer_auth(key.expose()),
            None => request,
        }
    }

    /// The status `GET /api/models` answers, for the settings page's test. `OpenSpeakers` has no keys of its own, so
    /// only a proxy in front of it refuses one.
    ///
    /// # Errors
    /// [`VoiceError::Transport`] when nothing answers.
    pub async fn models_status(&self) -> Result<StatusCode, VoiceError> {
        let reply = self.request(Method::GET, "/api/models", http::REQUEST).send().await;
        Ok(reply.map_err(|e| VoiceError::transport(SERVICE, e))?.status())
    }

    async fn models(&self) -> Result<Vec<Model>, VoiceError> {
        http::json(SERVICE, self.request(Method::GET, "/api/models", http::REQUEST)).await
    }

    /// The terms of `model`; none when the server does not say.
    ///
    /// # Errors
    /// [`VoiceError`] when the server does not answer.
    pub async fn licence(&self, model: &str) -> Result<Option<VoiceLicence>, VoiceError> {
        Ok(self.models().await?.iter().find(|m| m.id == model).and_then(Model::licence))
    }

    /// Every voice that can speak now, sorted by model and voice id.
    ///
    /// # Errors
    /// [`VoiceError`] when the server does not answer.
    pub async fn voices(&self) -> Result<Vec<Voice>, VoiceError> {
        let models = self.models().await?;
        let usable: Vec<&Model> = models.iter().filter(|m| m.usable()).take(MAX_MODELS).collect();
        let mut voices = Vec::new();
        for model in &usable {
            let path = format!("/api/voices/builtin/{}", model.id);
            let builtin: Vec<Builtin> = http::json(SERVICE, self.request(Method::GET, &path, http::REQUEST)).await?;
            voices.extend(builtin.into_iter().map(|v| Voice {
                model: model.id.clone(),
                model_name: model.name.clone(),
                id: v.id,
                name: v.name,
                language: v.language,
                saved: false,
                max_chars: model.max_chars(),
                licence: model.licence(),
            }));
        }
        let saved: SavedList = http::json(SERVICE, self.request(Method::GET, "/api/voices", http::REQUEST)).await?;
        for voice in saved.voices {
            // The model it was made with when that one can speak now, else another it works with.
            let find = |id: &String| usable.iter().find(|m| &m.id == id && voice.works_with.contains(id));
            let Some(model) = find(&voice.model_id).or_else(|| voice.works_with.iter().find_map(find)) else {
                continue;
            };
            voices.push(Voice {
                model: model.id.clone(),
                model_name: model.name.clone(),
                id: voice.id,
                name: voice.name,
                language: voice.reference_language,
                saved: true,
                max_chars: model.max_chars(),
                licence: model.licence(),
            });
        }
        voices.sort_by(|a, b| (&a.model, &a.id).cmp(&(&b.model, &b.id)));
        Ok(voices)
    }

    /// Speaks `speech` into `out` (WAV). Cancelling also cancels the server's job.
    ///
    /// # Errors
    /// [`VoiceError`] when the job is refused, fails or takes too long.
    pub async fn synthesize(
        &self,
        speech: &Speech,
        out: &Path,
        progress: Progress<'_>,
        cancel: &CancellationToken,
    ) -> Result<(), VoiceError> {
        let body = Generate {
            model_id: &speech.model,
            text: &speech.text,
            voice_id: &speech.voice,
            language: speech.language.as_deref(),
            speed: speech.speed,
            output_format: "wav",
        };
        let submit = self.request(Method::POST, "/api/tts/generate", http::REQUEST).json(&body);
        let accepted: Accepted = http::json(SERVICE, submit).await?;
        if !safe_dotted_segment(&accepted.job_id) {
            return Err(VoiceError::upstream(SERVICE, "it sent an unreadable job id."));
        }
        let job = format!("/api/tts/jobs/{}", accepted.job_id);
        progress(0.1, "Waiting for the voice");
        let waited = tokio::select! {
            () = cancel.cancelled() => Err(VoiceError::Cancelled),
            done = tokio::time::timeout(JOB, self.finished(&job, progress)) => done
                .unwrap_or_else(|_| Err(VoiceError::upstream(SERVICE, "the voice took too long."))),
        };
        if let Err(error) = waited {
            // Best effort: a job nobody waits for must not keep the card busy.
            if let Err(e) = http::send(SERVICE, self.request(Method::DELETE, &job, http::REQUEST)).await {
                tracing::debug!(error = %e, "could not cancel the speech job");
            }
            return Err(error);
        }
        let audio = self.request(Method::GET, &format!("{job}/audio"), http::TRANSFER);
        http::download(SERVICE, audio, out, MAX_AUDIO).await
    }

    async fn finished(&self, job: &str, progress: Progress<'_>) -> Result<(), VoiceError> {
        let mut polls = FailedPolls::default();
        loop {
            let poll = http::json::<Job>(SERVICE, self.request(Method::GET, job, http::REQUEST)).await;
            let Some(state) = polls.take(poll)? else {
                tokio::time::sleep(self.poll).await;
                continue;
            };
            match state.status.as_str() {
                "complete" => return Ok(()),
                "failed" => {
                    let message = state.error_message.unwrap_or_else(|| "the voice could not be made.".into());
                    return Err(VoiceError::upstream(SERVICE, &message));
                }
                "cancelled" => return Err(VoiceError::upstream(SERVICE, "the voice job was cancelled there.")),
                "running" => progress(0.4, "Speaking"),
                _ => {}
            }
            tokio::time::sleep(self.poll).await;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Model;

    #[test]
    fn a_model_is_used_only_when_its_id_is_one_url_segment() {
        let usable = |id: &str| {
            let model = serde_json::json!({"id": id, "name": "n", "enabled": true, "status": "available"});
            serde_json::from_value::<Model>(model).unwrap().usable()
        };
        for fine in ["kokoro", "qwen3-tts_1.7b", &"a".repeat(128)] {
            assert!(usable(fine), "{fine}");
        }
        for bad in ["", ".", "..", ".hidden", "a/b", "a?b", &"a".repeat(129)] {
            assert!(!usable(bad), "{bad}");
        }
    }
}
