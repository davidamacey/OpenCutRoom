//! Smooth slow motion: a copy of the part of a file a slowed clip plays, with the pictures between its own drawn by
//! `ffmpeg`'s `minterpolate` filter (<https://ffmpeg.org/ffmpeg-filters.html#minterpolate>).
//!
//! The copy keeps the file's own clock and gets more pictures a second, so the clip keeps its speed, ramp, length,
//! sound and keyframes: only the file it plays changes.

use std::ffi::OsString;
use std::path::Path;
use std::process::Stdio;

use cutroom_core::clip::SpeedKey;
use serde::Deserialize;
use serde_json::{Value, json};
use tokio::io::{AsyncBufReadExt, AsyncReadExt, BufReader};
use tokio::process::Command;
use tokio_util::sync::CancellationToken;

use crate::voice::VoiceError;
use crate::voice::extract::{CLOCK, Heard, map};
use crate::voice::project::MediaInfo;
use crate::voice::provider::Progress;

/// The longest clip one job makes, in seconds as it plays at its slowest speed.
pub const MAX_SECONDS: f64 = 60.0;
/// The most pictures a second of a copy: Scarlet reads no rate of 1000 or more.
const MAX_RATE: f64 = 960.0;
/// The filter needs the picture after the last one it draws, so a little more is read than is written.
const RUN_ON: f64 = 0.5;
/// Two times this close are the same instant.
const MEET: f64 = 1e-3;
/// Most of `ffmpeg`'s messages that are read.
const MESSAGES: u64 = 64 * 1024;

fn bad(message: impl Into<String>) -> VoiceError {
    VoiceError::BadRequest(message.into())
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Raw {
    kind: String,
    media_id: Option<String>,
    #[serde(default)]
    source_in: f64,
    #[serde(default)]
    source_out: f64,
    speed: Option<f64>,
    #[serde(default)]
    speed_keyframes: Vec<SpeedKey>,
    #[serde(default)]
    reverse: bool,
    #[serde(default)]
    freeze_frame: bool,
}

/// A slowed picture clip.
#[derive(Debug, Clone, PartialEq)]
pub struct SlowClip {
    /// The clip.
    pub id: String,
    /// The file it plays.
    pub media_id: String,
    source_in: f64,
    source_out: f64,
    slowest: f64,
    /// Seconds of the file before and after the clip that transitions show.
    before: f64,
    after: f64,
}

/// Seconds a clip's transition from the clip before it lasts.
fn transition(clip: Option<&Value>) -> f64 {
    clip.and_then(|c| c["transitionIn"]["duration"].as_f64()).filter(|d| *d > 0.0).unwrap_or(0.0)
}

impl SlowClip {
    /// The slowed clip `clip_id`.
    ///
    /// # Errors
    /// [`VoiceError`] when it is not a clip whose slow motion can be made smooth.
    pub fn find(timeline: &Value, clip_id: &str) -> Result<Self, VoiceError> {
        let lists = |value: &'_ Value, key: &str| value[key].as_array().cloned().unwrap_or_default();
        let tracks = lists(timeline, "tracks");
        let found = tracks.iter().find_map(|track| {
            let mut clips = lists(track, "clips");
            clips.sort_by(|a, b| {
                a["timelineIn"].as_f64().unwrap_or(0.0).total_cmp(&b["timelineIn"].as_f64().unwrap_or(0.0))
            });
            let at = clips.iter().position(|c| c["id"] == clip_id)?;
            Some((track, clips, at))
        });
        let (track, clips, at) =
            found.ok_or_else(|| VoiceError::NotFound("That clip is not on the timeline.".into()))?;
        let raw = Raw::deserialize(&clips[at]).map_err(|_| bad("Pick a video clip."))?;
        let (true, "media", Some(media_id)) = (track["kind"] == "video", raw.kind.as_str(), raw.media_id) else {
            return Err(bad("Pick a video clip."));
        };
        if raw.freeze_frame {
            return Err(bad("A held frame has no motion."));
        }
        let flat = raw.speed.filter(|s| *s > 0.0).unwrap_or(1.0);
        let speeds = raw.speed_keyframes.iter().map(|k| k.speed);
        let (slowest, fastest) = if raw.speed_keyframes.is_empty() {
            (flat, flat)
        } else {
            (speeds.clone().fold(f64::INFINITY, f64::min), speeds.fold(0.0, f64::max))
        };
        if slowest.is_nan() || slowest <= 0.0 || slowest >= 1.0 - MEET {
            return Err(bad("Slow the clip down first."));
        }
        let window = raw.source_out - raw.source_in;
        if !window.is_finite() || window <= MEET {
            return Err(bad("The clip is too short."));
        }
        if window / slowest > MAX_SECONDS + MEET {
            return Err(bad(format!(
                "The clip is too long: at most {MAX_SECONDS} seconds as it plays. Split it first."
            )));
        }
        let (mut before, mut after) = (transition(clips.get(at)) * fastest, transition(clips.get(at + 1)) * fastest);
        if raw.reverse {
            std::mem::swap(&mut before, &mut after);
        }
        Ok(Self {
            id: clip_id.to_owned(),
            media_id,
            source_in: raw.source_in,
            source_out: raw.source_out,
            slowest,
            before,
            after,
        })
    }

    /// What to copy of the file, and at how many pictures a second for a project of `fps`.
    ///
    /// # Errors
    /// [`VoiceError::BadRequest`] when the file is no video this works on, or has all the pictures it needs.
    pub fn copy(&self, media: &MediaInfo, fps: f64) -> Result<Copy, VoiceError> {
        if media.kind != "video" {
            return Err(bad("Pick a video clip."));
        }
        if media.has_alpha == Some(true) {
            return Err(bad("A see-through video would lose its transparency."));
        }
        if media.color.as_ref().is_some_and(|c| c["log"].is_string()) {
            return Err(bad("Camera Log footage would lose its colour conversion."));
        }
        let rate = (fps / self.slowest).min(MAX_RATE);
        if media.fps.is_some_and(|own| own >= rate * 0.99) {
            return Err(bad("The file has a picture of its own for every frame at this speed: it is smooth already."));
        }
        let start = (self.source_in - self.before).max(0.0);
        let end = media.duration.map_or(self.source_out, |d| d.max(self.source_out).min(self.source_out + self.after));
        Ok(Copy { start, length: end - start, rate, sound: media.has_sound() })
    }

    /// Whether `other` plays the same part of the same file at the same speed.
    #[must_use]
    pub fn same_source(&self, other: &Self) -> bool {
        self.media_id == other.media_id
            && [(self.source_in, other.source_in), (self.source_out, other.source_out), (self.slowest, other.slowest)]
                .iter()
                .all(|(a, b)| (a - b).abs() < MEET)
    }

    /// The op that has the clip play `media_id`, made as `copy` says.
    #[must_use]
    pub fn swap(&self, copy: &Copy, media_id: &str) -> Value {
        json!({ "op": "updateClip", "clipId": self.id, "patch": {
            "mediaId": media_id,
            "sourceIn": self.source_in - copy.start,
            "sourceOut": self.source_out - copy.start,
            // The copy has one audio stream.
            "audioTrack": 0,
        }})
    }
}

/// One copy to make.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Copy {
    /// Where it starts in the file, and how long it is, seconds.
    start: f64,
    length: f64,
    /// Pictures a second.
    rate: f64,
    /// Whether the file has sound to bring along.
    sound: bool,
}

fn arguments(input: &Path, out: &Path, copy: Copy, heard: Heard) -> Vec<OsString> {
    let Copy { start, length, rate, sound } = copy;
    let mut args: Vec<OsString> =
        ["-nostdin", "-v", "error", "-nostats", "-progress", "pipe:1", "-y"].map(OsString::from).to_vec();
    args.extend(["-ss".into(), format!("{start:.6}").into(), "-t".into(), format!("{:.6}", length + RUN_ON).into()]);
    args.extend(["-protocol_whitelist".into(), "file".into(), "-i".into(), input.into()]);
    // The last picture is held where the file ends, or the copy would end a picture early.
    let picture = format!(
        "tpad=stop_mode=clone:stop_duration={RUN_ON},\
         minterpolate=fps={rate:.6}:mi_mode=mci:mc_mode=aobmc:me_mode=bidir,\
         crop=trunc(iw/2)*2:trunc(ih/2)*2,format=yuv420p"
    );
    args.extend(["-map".into(), "0:v:0".into(), "-vf".into(), picture.into()]);
    if sound {
        args.extend(map(heard, Some(CLOCK)));
        args.extend(["-c:a", "pcm_s16le"].map(OsString::from));
    }
    args.extend(["-c:v", "libx264", "-preset", "medium", "-crf", "16", "-sn", "-dn"].map(OsString::from));
    args.extend(["-t".into(), format!("{length:.6}").into(), "-f".into(), "mov".into(), out.into()]);
    args
}

/// Writes the copy of `input` to `out` (H.264 and PCM in a MOV). It is slow: a few pictures a second.
///
/// # Errors
/// [`VoiceError`] when `ffmpeg` fails, or [`VoiceError::Cancelled`].
pub async fn make(
    ffmpeg: &Path,
    input: &Path,
    out: &Path,
    copy: Copy,
    heard: Heard,
    progress: Progress<'_>,
    cancel: &CancellationToken,
) -> Result<(), VoiceError> {
    let failed = |why: &str| VoiceError::Internal(format!("The in-between pictures could not be made: {why}"));
    let mut child = Command::new(ffmpeg)
        .args(arguments(input, out, copy, heard))
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true)
        .spawn()
        .map_err(|_| failed("ffmpeg could not be started."))?;
    let (Some(stdout), Some(stderr)) = (child.stdout.take(), child.stderr.take()) else {
        return Err(failed("ffmpeg could not be started."));
    };
    let steps = async {
        let mut lines = BufReader::new(stdout).lines();
        while let Some(line) = lines.next_line().await? {
            let done = line.strip_prefix("out_time_us=").and_then(|us| us.parse::<f64>().ok());
            if let Some(us) = done {
                progress((us / 1e6 / copy.length).clamp(0.0, 1.0), "Drawing the pictures in between");
            }
        }
        std::io::Result::Ok(())
    };
    let mut messages = Vec::new();
    let mut stderr = stderr.take(MESSAGES);
    let work = async {
        let (steps, read) = tokio::join!(steps, stderr.read_to_end(&mut messages));
        steps?;
        read?;
        child.wait().await
    };
    // The job runner bounds the time. Leaving this drops the child, which kills it.
    let status = tokio::select! {
        () = cancel.cancelled() => return Err(VoiceError::Cancelled),
        status = work => status?,
    };
    if status.success() {
        return Ok(());
    }
    let text = String::from_utf8_lossy(&messages).replace(&*input.to_string_lossy(), "the file");
    Err(failed(&text.lines().last().unwrap_or("ffmpeg failed.").chars().take(200).collect::<String>()))
}

#[cfg(test)]
mod tests;
