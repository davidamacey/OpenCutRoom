//! The voice jobs: clean or separate a clip's sound, narrate a text onto the timeline, or speak a short preview.
//! Each is a plain async function the server runs on its job runner; [`VoiceJob`] is the job's stored input.

use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use cutroom_core::id::mix_name;
use cutroom_core::place::place_sound;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tempfile::TempDir;
use tokio_util::sync::CancellationToken;
use uuid::Uuid;

use super::openspeakers::MAX_SPEECH_CHARS;
use super::project::safe_id;
use super::provider::{AudioProvider, Progress, Separation, Speech, SuiteAudio};
use super::{ProjectEngine, VoiceConfig, VoiceError, edit, extract};
use crate::audio::Preset;

/// Longest description of a sound to separate.
pub const MAX_PROMPT_CHARS: usize = 200;
/// Longest text of a preview.
pub const MAX_PREVIEW_CHARS: usize = 200;
const PREVIEW_AGE: Duration = Duration::from_secs(3600);
const EDITOR: &str = "The editing engine";

/// Which part of a separation replaces the clip's sound.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum Keep {
    /// The described sound.
    #[default]
    Sound,
    /// Everything but the described sound.
    Rest,
}

/// Words to speak and in which voice.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct Words {
    /// The model that speaks.
    pub model: String,
    /// The voice.
    pub voice: String,
    /// The words.
    pub text: String,
    /// BCP-47 code; the model's default when absent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub language: Option<String>,
    /// 0.5 to 2.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub speed: Option<f32>,
}

impl Words {
    fn validate(&self, max_chars: usize) -> Result<(), VoiceError> {
        let bad = |m: String| Err(VoiceError::BadRequest(m));
        let plain = |s: &str, max: usize| !s.is_empty() && s.len() <= max && !s.chars().any(char::is_control);
        if !plain(&self.model, 128) || !plain(&self.voice, 128) {
            return bad("Pick a voice.".into());
        }
        if self.text.trim().is_empty() || self.text.chars().count() > max_chars {
            return bad(format!("The text must have 1 to {max_chars} characters."));
        }
        if self.language.as_deref().is_some_and(|l| !plain(l, 16)) {
            return bad("That is not a language code.".into());
        }
        if self.speed.is_some_and(|s| !(0.5..=2.0).contains(&s)) {
            return bad("The speed must be from 0.5 to 2.".into());
        }
        Ok(())
    }

    fn speech(&self) -> Speech {
        Speech {
            model: self.model.clone(),
            voice: self.voice.clone(),
            text: self.text.trim().to_owned(),
            language: self.language.clone(),
            speed: self.speed,
        }
    }
}

/// One voice job.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "operation", rename_all = "snake_case")]
pub enum VoiceJob {
    /// Remove the noise from a clip's sound.
    Clean {
        /// The project.
        project_id: String,
        /// The clip.
        clip_id: String,
        /// 0 to 1; all of it when absent.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        strength: Option<f32>,
        /// The mix it was asked for; the one open in the editor when absent.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        branch: Option<String>,
    },
    /// Keep, or take out, one sound of a clip.
    Separate {
        /// The project.
        project_id: String,
        /// The clip.
        clip_id: String,
        /// The sound, in English.
        prompt: String,
        /// Which part to keep.
        #[serde(default)]
        keep: Keep,
        /// How much work to put in; the engine's default when absent.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        preset: Option<Preset>,
        /// Repeats an earlier run; the engine draws one when absent.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        seed: Option<u64>,
        /// The mix it was asked for; the one open in the editor when absent.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        branch: Option<String>,
    },
    /// Speak a text onto an audio track.
    Narrate {
        /// The project.
        project_id: String,
        /// What to say.
        words: Words,
        /// Timeline seconds where it starts.
        at: f64,
        /// The mix it was asked for; the one open in the editor when absent.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        branch: Option<String>,
    },
    /// Speak a short text to hear a voice.
    Preview {
        /// What to say.
        words: Words,
    },
}

impl VoiceJob {
    /// Every job kind of this module, for the server to register a lane for.
    pub const KINDS: [&'static str; 4] = ["audio_clean", "audio_separate", "narrate", "voice_preview"];

    /// This job's kind.
    #[must_use]
    pub fn kind(&self) -> &'static str {
        match self {
            Self::Clean { .. } => Self::KINDS[0],
            Self::Separate { .. } => Self::KINDS[1],
            Self::Narrate { .. } => Self::KINDS[2],
            Self::Preview { .. } => Self::KINDS[3],
        }
    }

    /// The project it belongs to.
    #[must_use]
    pub fn project(&self) -> Option<&str> {
        match self {
            Self::Clean { project_id, .. } | Self::Separate { project_id, .. } | Self::Narrate { project_id, .. } => {
                Some(project_id)
            }
            Self::Preview { .. } => None,
        }
    }

    /// The mix it was asked for, when it was named.
    #[must_use]
    pub fn mix(&self) -> Option<&str> {
        match self {
            Self::Clean { branch, .. } | Self::Separate { branch, .. } | Self::Narrate { branch, .. } => {
                branch.as_deref()
            }
            Self::Preview { .. } => None,
        }
    }

    /// Checks ids and bounds.
    ///
    /// # Errors
    /// [`VoiceError::BadRequest`].
    pub fn validate(&self) -> Result<(), VoiceError> {
        let bad = |m: &str| Err(VoiceError::BadRequest(m.into()));
        if let Some(project) = self.project() {
            safe_id(project)?;
        }
        if self.mix().is_some_and(|mix| !mix_name(mix)) {
            return bad("That is not the name of a mix.");
        }
        match self {
            Self::Clean { clip_id, strength, .. } => {
                safe_id(clip_id)?;
                if strength.is_some_and(|s| !(0.0..=1.0).contains(&s)) {
                    return bad("The strength must be from 0 to 1.");
                }
            }
            Self::Separate { clip_id, prompt, .. } => {
                safe_id(clip_id)?;
                if prompt.trim().is_empty() || prompt.chars().count() > MAX_PROMPT_CHARS {
                    return bad("Describe the sound in at most 200 characters.");
                }
            }
            Self::Narrate { words, at, .. } => {
                words.validate(MAX_SPEECH_CHARS)?;
                if !at.is_finite() || *at < 0.0 {
                    return bad("That is not a time on the timeline.");
                }
            }
            Self::Preview { words } => words.validate(MAX_PREVIEW_CHARS)?,
        }
        Ok(())
    }
}

/// Where a preview is kept.
#[must_use]
pub fn preview_path(config: &VoiceConfig, id: Uuid) -> PathBuf {
    config.data_dir.join("voice").join("previews").join(format!("{id}.wav"))
}

/// Runs a voice job with the configured services. Returns the job's result: `{media_id, change_id}`, for a
/// narration also the voice model's `licence`, for a separation also the `seed` that ran, or `{preview_id}`.
///
/// # Errors
/// [`VoiceError`], whose message is what the user reads.
pub async fn run_voice_job(
    config: &VoiceConfig,
    job: &VoiceJob,
    cancel: &CancellationToken,
    progress: Progress<'_>,
) -> Result<Value, VoiceError> {
    run_with(&SuiteAudio::new(config)?, config, job, cancel, progress).await
}

/// [`run_voice_job`] with a given provider.
///
/// # Errors
/// As [`run_voice_job`].
pub async fn run_with<P: AudioProvider>(
    provider: &P,
    config: &VoiceConfig,
    job: &VoiceJob,
    cancel: &CancellationToken,
    progress: Progress<'_>,
) -> Result<Value, VoiceError> {
    job.validate()?;
    let run = Run { provider, config, mix: job.mix(), cancel, progress };
    match job {
        VoiceJob::Clean { project_id, clip_id, strength, .. } => {
            run.clip_sound(project_id, clip_id, &Tool::Clean(*strength)).await
        }
        VoiceJob::Separate { project_id, clip_id, prompt, keep, preset, seed, .. } => {
            let what = Separation { prompt: prompt.trim(), preset: *preset, seed: *seed };
            run.clip_sound(project_id, clip_id, &Tool::Separate(what, *keep)).await
        }
        VoiceJob::Narrate { project_id, words, at, .. } => run.narrate(project_id, words, *at).await,
        VoiceJob::Preview { words } => run.preview(words).await,
    }
}

/// A folder for one job's files, removed when dropped. What a killed run leaves in it is swept at the next start
/// (`cutroom_core::sweep`).
///
/// # Errors
/// When it cannot be made.
pub async fn work_folder(data_dir: &Path) -> std::io::Result<TempDir> {
    let root = data_dir.join("voice").join("work");
    tokio::fs::create_dir_all(&root).await?;
    TempDir::new_in(root)
}

enum Tool<'a> {
    Clean(Option<f32>),
    Separate(Separation<'a>, Keep),
}

struct Run<'a, P> {
    provider: &'a P,
    config: &'a VoiceConfig,
    /// The mix to read and change; the open one when `None`.
    mix: Option<&'a str>,
    cancel: &'a CancellationToken,
    progress: Progress<'a>,
}

impl<P: AudioProvider> Run<'_, P> {
    fn editor(&self) -> Result<ProjectEngine, VoiceError> {
        ProjectEngine::new(self.config.project_engine.clone().ok_or(VoiceError::NotConfigured(EDITOR))?)
    }

    fn check_cancel(&self) -> Result<(), VoiceError> {
        if self.cancel.is_cancelled() {
            return Err(VoiceError::Cancelled);
        }
        Ok(())
    }

    async fn clip_sound(&self, project: &str, clip_id: &str, tool: &Tool<'_>) -> Result<Value, VoiceError> {
        let editor = self.editor()?;
        let work = work_folder(&self.config.data_dir).await?;
        (self.progress)(0.02, "Reading the clip");
        let clip = edit::find_clip(&editor.timeline(project, self.mix).await?, clip_id)?;
        let media = editor.media(project, &clip.media_id).await?;
        if !media.has_sound() {
            return Err(VoiceError::BadRequest("This clip's file has no sound.".into()));
        }
        let source = work.path().join("source");
        editor.download(&clip.media_id, &source).await?;
        let input = work.path().join("input.wav");
        let stream =
            extract::heard(clip.audio_track.as_ref().or(media.audio_track.as_ref()), media.audio_streams.len());
        extract::window(&self.config.ffmpeg, &source, &input, clip.source_in, clip.window(), stream, self.cancel)
            .await?;
        tokio::fs::remove_file(&source).await?;
        (self.progress)(0.2, "Working on the sound");

        // The provider's own progress fills 0.2 to 0.85 of the job.
        let scaled = |fraction: f64, step: &str| (self.progress)(0.2 + 0.65 * fraction.clamp(0.0, 1.0), step);
        let sound = work.path().join("sound.wav");
        let mut seed = None;
        let (out, suffix, track, verb) = match tool {
            Tool::Clean(strength) => {
                self.provider.clean(&input, *strength, &sound, &scaled, self.cancel).await?;
                (sound, "cleaned".to_owned(), "Cleaned audio", "Clean the sound of".to_owned())
            }
            Tool::Separate(what @ Separation { prompt, .. }, Keep::Sound) => {
                seed = Some(self.provider.separate(&input, what, &sound, None, &scaled, self.cancel).await?);
                (sound, format!("only {prompt}"), "Separated audio", format!("Keep only {prompt} in"))
            }
            Tool::Separate(what @ Separation { prompt, .. }, Keep::Rest) => {
                let rest = work.path().join("rest.wav");
                seed = Some(self.provider.separate(&input, what, &sound, Some(&rest), &scaled, self.cancel).await?);
                (rest, format!("without {prompt}"), "Separated audio", format!("Take {prompt} out of"))
            }
        };
        self.check_cancel()?;
        (self.progress)(0.9, "Adding the new sound");
        let stem = Path::new(&media.name).file_stem().and_then(|s| s.to_str()).unwrap_or("clip");
        let media_id = editor.upload(project, &out, &format!("{stem} ({suffix}).wav")).await?;
        let added = editor.wait_ready(project, &media_id, self.cancel).await?;
        let length = added.duration.map_or(clip.window(), |d| d.min(clip.window()));

        // Read again: the edit may have changed while the sound was made.
        let timeline = editor.timeline(project, self.mix).await?;
        let now = edit::find_clip(&timeline, clip_id).ok().filter(|now| now.same_source(&clip)).ok_or_else(|| {
            VoiceError::BadRequest("The clip changed in the meantime. The new sound is in the media bin.".into())
        })?;
        let ops = edit::replace_sound(&timeline, &now, &media_id, length, track);
        self.check_cancel()?;
        let change = editor.propose(project, self.mix, &ops, &format!("{verb} {}", media.name)).await?;
        let mut result = json!({ "media_id": media_id, "change_id": change });
        if let Some(seed) = seed {
            // Text: a browser's numbers cannot hold every 64-bit seed.
            result["seed"] = seed.to_string().into();
        }
        Ok(result)
    }

    async fn narrate(&self, project: &str, words: &Words, at: f64) -> Result<Value, VoiceError> {
        let editor = self.editor()?;
        let work = work_folder(&self.config.data_dir).await?;
        let out = work.path().join("narration.wav");
        let licence = self.provider.licence(&words.model).await?;
        self.provider.narrate(&words.speech(), &out, self.progress, self.cancel).await?;
        self.check_cancel()?;
        (self.progress)(0.8, "Adding the narration");
        let excerpt: String = words.text.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(40).collect();
        // The name becomes a file name in the engine.
        let safe: String = excerpt.chars().filter(|c| c.is_alphanumeric() || " ,'-".contains(*c)).collect();
        let media_id = editor.upload(project, &out, &format!("Narration {}.wav", safe.trim())).await?;
        let added = editor.wait_ready(project, &media_id, self.cancel).await?;
        let length = added
            .duration
            .filter(|d| *d > 0.0)
            .ok_or_else(|| VoiceError::upstream(EDITOR, "the narration has no length."))?;
        let ops = place_sound(&editor.timeline(project, self.mix).await?, &media_id, at, length, "Narration");
        self.check_cancel()?;
        let change = editor.propose(project, self.mix, &ops, &format!("Add narration: {excerpt}")).await?;
        Ok(json!({ "media_id": media_id, "change_id": change, "licence": licence }))
    }

    async fn preview(&self, words: &Words) -> Result<Value, VoiceError> {
        let id = Uuid::new_v4();
        let path = preview_path(self.config, id);
        if let Some(dir) = path.parent() {
            tokio::fs::create_dir_all(dir).await?;
            prune(dir, PREVIEW_AGE).await?;
        }
        self.provider.narrate(&words.speech(), &path, self.progress, self.cancel).await?;
        Ok(json!({ "preview_id": id.to_string() }))
    }
}

/// Removes files older than `age`.
async fn prune(dir: &Path, age: Duration) -> Result<(), VoiceError> {
    let mut entries = tokio::fs::read_dir(dir).await?;
    while let Some(entry) = entries.next_entry().await? {
        let modified = entry.metadata().await?.modified()?;
        if SystemTime::now().duration_since(modified).is_ok_and(|old| old > age) {
            tokio::fs::remove_file(entry.path()).await?;
        }
    }
    Ok(())
}
