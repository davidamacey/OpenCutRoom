//! Cuts a clip's source window out of its media file with `ffmpeg`, at the source's sample rate and channels.
//! The engine's own `source-audio` answers 16 kHz mono, too poor to put back on the timeline.

use std::ffi::OsString;
use std::fmt::Write as _;
use std::path::Path;
use std::process::Stdio;
use std::time::Duration;

use serde_json::Value;
use tokio::process::Command;
use tokio_util::sync::CancellationToken;

use super::VoiceError;

const TIMEOUT: Duration = Duration::from_secs(1800);

/// Which audio of the file to take.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Heard {
    /// One stream.
    One(u64),
    /// This many streams mixed.
    Mix(u64),
}

/// The streams Scarlet plays for a clip or file selection (`packages/render/src/audioTrack.ts`,
/// `resolveAudioTrack`): a number, or `"all"` mixed; nothing chosen is the first.
#[must_use]
pub fn heard(selection: Option<&Value>, streams: usize) -> Heard {
    let count = u64::try_from(streams).unwrap_or(u64::MAX).max(1);
    match selection {
        Some(Value::String(all)) if all == "all" && count > 1 => Heard::Mix(count),
        Some(Value::Number(n)) => {
            let stream = n.as_u64().unwrap_or(0);
            Heard::One(if streams > 0 { stream.min(count - 1) } else { stream })
        }
        _ => Heard::One(0),
    }
}

/// Keeps the silence before a stream that starts after the recording, so times count from the player's second 0
/// (Scarlet `packages/render/src/exec.ts`, `SOURCE_AUDIO_CLOCK`).
pub(crate) const CLOCK: &str = "aresample=first_pts=0";
/// What speech recognition reads.
pub const SPEECH_HZ: u32 = 16_000;

/// The arguments that pick `heard`, with a filter on it.
pub(crate) fn map(heard: Heard, filter: Option<&str>) -> Vec<OsString> {
    match heard {
        Heard::One(stream) => {
            let mut args = vec!["-map".into(), format!("0:a:{stream}").into()];
            args.extend(filter.into_iter().flat_map(|filter| ["-af".into(), filter.into()]));
            args
        }
        Heard::Mix(count) => {
            let inputs = (0..count).fold(String::new(), |mut inputs, i| {
                // Writing to a String cannot fail.
                let _ = write!(inputs, "[0:a:{i}]");
                inputs
            });
            let filter = filter.map(|filter| format!(",{filter}")).unwrap_or_default();
            let graph = format!("{inputs}amix=inputs={count}:normalize=0:duration=longest{filter}[heard]");
            vec!["-filter_complex".into(), graph.into(), "-map".into(), "[heard]".into()]
        }
    }
}

fn read(input: &Path) -> [OsString; 4] {
    ["-protocol_whitelist".into(), "file".into(), "-i".into(), input.into()]
}

fn window_arguments(input: &Path, start: f64, length: f64, heard: Heard) -> Vec<OsString> {
    let mut args: Vec<OsString> =
        vec!["-ss".into(), format!("{start:.6}").into(), "-t".into(), format!("{length:.6}").into()];
    args.extend(read(input));
    args.extend(map(heard, None));
    args.extend(["-c:a", "pcm_s24le"].map(OsString::from));
    args
}

fn speech_arguments(input: &Path, heard: Heard) -> Vec<OsString> {
    let mut args = read(input).to_vec();
    args.extend(map(heard, Some(CLOCK)));
    args.extend(["-map_metadata", "-1", "-ac", "1", "-ar"].map(OsString::from));
    args.extend([SPEECH_HZ.to_string().into(), "-c:a".into(), "pcm_s16le".into()]);
    args
}

fn sound_arguments(input: &Path, heard: Heard) -> Vec<OsString> {
    let mut args = read(input).to_vec();
    args.extend(map(heard, Some(CLOCK)));
    args.extend(["-map_metadata", "-1", "-c:a", "pcm_s16le", "-rf64", "auto"].map(OsString::from));
    args
}

/// Writes `length` seconds from `start` of `input`'s sound to `out` (WAV).
///
/// # Errors
/// [`VoiceError::Extract`] when `ffmpeg` fails, [`VoiceError::Cancelled`].
pub async fn window(
    ffmpeg: &Path,
    input: &Path,
    out: &Path,
    start: f64,
    length: f64,
    heard: Heard,
    cancel: &CancellationToken,
) -> Result<(), VoiceError> {
    run(ffmpeg, input, window_arguments(input, start, length, heard), out, cancel).await
}

/// Writes all of `input`'s sound to `out` (WAV) on the same clock, at the rate and channels it was recorded with.
///
/// # Errors
/// As [`window`].
pub async fn sound(
    ffmpeg: &Path,
    input: &Path,
    out: &Path,
    heard: Heard,
    cancel: &CancellationToken,
) -> Result<(), VoiceError> {
    run(ffmpeg, input, sound_arguments(input, heard), out, cancel).await
}

/// Writes all of `input`'s sound to `out` as speech recognition reads it: 16 kHz, mono (WAV).
///
/// # Errors
/// As [`window`].
pub async fn speech(
    ffmpeg: &Path,
    input: &Path,
    out: &Path,
    heard: Heard,
    cancel: &CancellationToken,
) -> Result<(), VoiceError> {
    run(ffmpeg, input, speech_arguments(input, heard), out, cancel).await
}

async fn run(
    ffmpeg: &Path,
    input: &Path,
    arguments: Vec<OsString>,
    out: &Path,
    cancel: &CancellationToken,
) -> Result<(), VoiceError> {
    let child = Command::new(ffmpeg)
        .args(["-nostdin", "-v", "error", "-y"])
        .args(arguments)
        .args(["-vn", "-sn", "-dn"])
        .arg(out)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .kill_on_drop(true)
        .spawn()
        .map_err(|_| VoiceError::Extract("ffmpeg could not be started.".into()))?;
    let output = tokio::select! {
        // Dropping the child's future kills it.
        () = cancel.cancelled() => return Err(VoiceError::Cancelled),
        output = tokio::time::timeout(TIMEOUT, child.wait_with_output()) => output
            .map_err(|_| VoiceError::Extract("ffmpeg took too long.".into()))??,
    };
    if output.status.success() {
        return Ok(());
    }
    let stderr = String::from_utf8_lossy(&output.stderr).replace(&*input.to_string_lossy(), "the file");
    let last = stderr.lines().last().unwrap_or("ffmpeg failed.");
    Err(VoiceError::Extract(last.chars().take(200).collect()))
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn the_stream_follows_scarlets_selection_rules() {
        assert_eq!(heard(None, 3), Heard::One(0));
        assert_eq!(heard(Some(&json!(2)), 3), Heard::One(2));
        assert_eq!(heard(Some(&json!(7)), 3), Heard::One(2));
        assert_eq!(heard(Some(&json!("all")), 3), Heard::Mix(3));
        assert_eq!(heard(Some(&json!("all")), 1), Heard::One(0));
    }

    fn line(args: &[OsString]) -> String {
        args.iter().map(|a| a.to_string_lossy()).collect::<Vec<_>>().join(" ")
    }

    #[test]
    fn the_window_seeks_the_input_and_keeps_the_source_rate() {
        let line = line(&window_arguments(Path::new("in.mov"), 10.0, 4.5, Heard::Mix(2)));
        assert!(line.contains("-ss 10.000000 -t 4.500000 -protocol_whitelist file -i in.mov"), "{line}");
        assert!(line.contains("[0:a:0][0:a:1]amix=inputs=2:normalize=0:duration=longest[heard]"), "{line}");
        assert!(line.ends_with("-c:a pcm_s24le") && !line.contains("-ar "), "{line}");
    }

    #[test]
    fn the_sound_as_recorded_keeps_its_rate_and_channels() {
        let line = line(&sound_arguments(Path::new("in.mov"), Heard::One(1)));
        assert!(line.contains("-map 0:a:1 -af aresample=first_pts=0 "), "{line}");
        assert!(!line.contains("-ar ") && !line.contains("-ac ") && !line.contains("-ss"), "{line}");
    }

    #[test]
    fn speech_is_the_whole_file_on_the_players_clock_at_16_khz_mono() {
        let one = line(&speech_arguments(Path::new("in.mov"), Heard::One(1)));
        assert!(one.contains("-i in.mov -map 0:a:1 -af aresample=first_pts=0 "), "{one}");
        assert!(one.ends_with("-ac 1 -ar 16000 -c:a pcm_s16le") && !one.contains("-ss"), "{one}");
        let mixed = line(&speech_arguments(Path::new("in.mov"), Heard::Mix(2)));
        assert!(mixed.contains("duration=longest,aresample=first_pts=0[heard] -map [heard]"), "{mixed}");
    }
}
