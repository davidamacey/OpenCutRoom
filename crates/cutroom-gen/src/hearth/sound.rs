//! Music and sound effects over the gateway's `/v1/sound`, which passes `OpenSoundRoom`'s job API through
//! (`hearth/gateway/hearth_gateway/sound.py` on `feat/hearth`; the shapes are that app's `contracts/openapi.json`).

use cutroom_core::id::safe_segment;
use reqwest::Url;
use serde::Deserialize;
use serde_json::{Value, json};

use super::{HearthProvider, MAX_STATUS, SHORT, UPLOAD, http::one_line};
use crate::{
    error::GenError,
    provider::{Polled, SoundProgress, SoundState},
    sound::{Licence, MadeSound, SoundKind, SoundRequest},
};

/// The gateway's own limit for one file.
pub(super) const MAX_SOUND: u64 = 512 * 1024 * 1024;

#[derive(Deserialize)]
pub(super) struct Accepted {
    pub(super) job_id: String,
}

/// A job of the service whose files are described by `O`.
#[derive(Deserialize)]
pub(super) struct Job<O> {
    status: String,
    #[serde(default)]
    progress: f64,
    #[serde(default)]
    summary: String,
    #[serde(default = "Vec::new")]
    outputs: Vec<O>,
    error: Option<String>,
}

#[derive(Deserialize)]
struct Output {
    id: String,
    media_type: String,
    origin: Origin,
    measured: Measured,
}

/// Who made it and under which terms. An output without them is refused: a sound never goes on without its licence.
#[derive(Deserialize)]
struct Origin {
    revision: String,
    licence: WireLicence,
    seed: Option<u32>,
}

#[derive(Deserialize)]
pub(super) struct Measured {
    pub(super) seconds: f64,
    loudness_lufs: Option<f64>,
}

/// A licence as the service writes it.
#[derive(Deserialize)]
pub(super) struct WireLicence {
    id: String,
    url: Option<String>,
    #[serde(default)]
    home_use_only: bool,
}

impl From<WireLicence> for Licence {
    fn from(licence: WireLicence) -> Self {
        // The page shows it as a link, so it must be a web address.
        let is_web = |url: &String| Url::parse(url).is_ok_and(|url| matches!(url.scheme(), "http" | "https"));
        Self { id: one_line(&licence.id), url: licence.url.filter(is_web), home_use_only: licence.home_use_only }
    }
}

pub(super) fn unusable(what: &str) -> GenError {
    GenError::Upstream(format!("Hearth sent an unusable {what}."))
}

/// The extension of a sound file of this type.
pub(super) fn extension(media_type: &str) -> Result<&'static str, GenError> {
    Ok(match media_type {
        "audio/flac" => "flac",
        "audio/wav" => "wav",
        "audio/mpeg" => "mp3",
        "audio/ogg" => "ogg",
        _ => return Err(unusable("kind of sound file")),
    })
}

impl TryFrom<Output> for MadeSound {
    type Error = GenError;

    fn try_from(output: Output) -> Result<Self, GenError> {
        Ok(Self {
            extension: extension(&output.media_type)?,
            id: output.id,
            seconds: output.measured.seconds,
            loudness_lufs: output.measured.loudness_lufs,
            revision: one_line(&output.origin.revision),
            licence: output.origin.licence.into(),
            seed: output.origin.seed,
        })
    }
}

impl<O> Job<O> {
    /// Where the job stands. `read` turns the files of a finished one into the result, and `could_not` is the sentence
    /// for one that failed, without its stop.
    pub(super) fn state<T>(
        self,
        could_not: &str,
        read: impl FnOnce(Vec<O>) -> Result<T, GenError>,
    ) -> Polled<SoundProgress, T> {
        match self.status.as_str() {
            "succeeded" if self.outputs.is_empty() => Polled::Failed("Hearth made no sound.".into()),
            "succeeded" => match read(self.outputs) {
                Ok(made) => Polled::Done(made),
                Err(error) => Polled::Failed(error.to_string()),
            },
            "failed" => Polled::Failed(match self.error {
                Some(why) => format!("{could_not}: {}.", one_line(&why)),
                None => format!("{could_not}."),
            }),
            "cancelled" => Polled::Failed("The sound was cancelled on the server.".into()),
            _ => {
                let message = one_line(&self.summary);
                let message = if message.is_empty() { "Waiting for the sound server".into() } else { message };
                Polled::Waiting(SoundProgress { fraction: self.progress, message })
            }
        }
    }
}

/// The request as the service takes it: a value that was not asked for is left out.
fn body(request: &SoundRequest) -> Value {
    let mut params = json!({ "prompt": request.prompt, "model": request.model, "seconds": request.seconds,
        "count": request.count, "format": "flac" });
    let mut set = |name: &str, value: Option<Value>| {
        if let Some(value) = value {
            params[name] = value;
        }
    };
    set("bpm", request.bpm.map(Value::from));
    set("key", request.key.clone().map(Value::from));
    set("seed", request.seed.map(Value::from));
    if request.sound == SoundKind::Music {
        set("instrumental", Some(request.lyrics.is_none().into()));
        set("lyrics", request.lyrics.clone().map(Value::from));
    }
    json!({ "operation": request.sound.operation(), "params": params })
}

impl HearthProvider {
    pub(super) fn sound_url(&self, what: &str, id: &str, tail: &str) -> Result<String, GenError> {
        if !safe_segment(id) {
            return Err(unusable("sound id"));
        }
        Ok(self.gateway(&format!("/v1/sound/{what}/{id}{tail}")))
    }

    pub(super) async fn queue_sound(&self, request: &SoundRequest) -> Result<String, GenError> {
        let call = self.client.post(self.gateway("/v1/sound/jobs")).bearer_auth(&self.config.api_key);
        let accepted: Accepted = self.read_json(call.json(&body(request)).timeout(UPLOAD), MAX_STATUS).await?;
        Ok(accepted.job_id)
    }

    pub(super) async fn read_sound(&self, id: &str) -> Result<SoundState, GenError> {
        let call = self.client.get(self.sound_url("jobs", id, "")?).bearer_auth(&self.config.api_key);
        let job: Job<Output> = self.read_json(call.timeout(SHORT), MAX_STATUS).await?;
        let read = |outputs: Vec<Output>| outputs.into_iter().map(MadeSound::try_from).collect();
        Ok(job.state("Hearth could not make the sound", read))
    }

    pub(super) async fn end_sound(&self, id: &str) -> Result<(), GenError> {
        let call = self.client.post(self.sound_url("jobs", id, "/cancel")?).bearer_auth(&self.config.api_key);
        self.send(call.timeout(SHORT)).await.map(drop)
    }
}
