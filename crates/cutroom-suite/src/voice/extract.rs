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

fn arguments(input: &Path, out: &Path, start: f64, length: f64, heard: Heard) -> Vec<OsString> {
    let mut args: Vec<OsString> = ["-nostdin", "-v", "error", "-y"].map(OsString::from).to_vec();
    args.extend(["-ss".into(), format!("{start:.6}").into(), "-t".into(), format!("{length:.6}").into()]);
    args.extend(["-protocol_whitelist".into(), "file".into(), "-i".into(), input.into()]);
    match heard {
        Heard::One(stream) => args.extend(["-map".into(), format!("0:a:{stream}").into()]),
        Heard::Mix(count) => {
            let inputs = (0..count).fold(String::new(), |mut inputs, i| {
                // Writing to a String cannot fail.
                let _ = write!(inputs, "[0:a:{i}]");
                inputs
            });
            let graph = format!("{inputs}amix=inputs={count}:normalize=0:duration=longest[heard]");
            args.extend(["-filter_complex".into(), graph.into(), "-map".into(), "[heard]".into()]);
        }
    }
    args.extend(["-vn", "-sn", "-dn", "-c:a", "pcm_s24le"].map(OsString::from));
    args.push(out.into());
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
    let child = Command::new(ffmpeg)
        .args(arguments(input, out, start, length, heard))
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

    #[test]
    fn the_window_seeks_the_input_and_keeps_the_source_rate() {
        let args = arguments(Path::new("in.mov"), Path::new("out.wav"), 10.0, 4.5, Heard::Mix(2));
        let line = args.iter().map(|a| a.to_string_lossy()).collect::<Vec<_>>().join(" ");
        assert!(line.contains("-ss 10.000000 -t 4.500000 -protocol_whitelist file -i in.mov"), "{line}");
        assert!(line.contains("[0:a:0][0:a:1]amix=inputs=2:normalize=0:duration=longest[heard]"), "{line}");
        assert!(line.ends_with("-c:a pcm_s24le out.wav") && !line.contains("-ar "), "{line}");
    }
}
