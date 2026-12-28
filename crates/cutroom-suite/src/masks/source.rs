//! What the job reads from a video with `ffmpeg` and `ffprobe`: the size of the picture as displayed, the time of each
//! frame and one frame as a picture. Times are microseconds from the file's start (`format.start_time` taken off).
//! The frame times are those of the packets (<https://ffmpeg.org/ffprobe.html>, `-read_intervals`), so nothing is
//! decoded to find them.

use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;

use serde::Deserialize;
use tokio::io::{AsyncRead, AsyncReadExt};
use tokio::process::Command;
use tokio_util::sync::CancellationToken;

use super::MaskError;

/// The longest one run of `ffmpeg` or `ffprobe` may take: a mask video of a minute of 8K.
const TIMEOUT: Duration = Duration::from_secs(1800);
/// The most read of what a program writes: a frame of the largest picture, or the list of an hour's frames.
const MAX_OUTPUT: u64 = 256 * 1024 * 1024;
const MAX_MESSAGES: u64 = 64 * 1024;
/// How far before the wanted time frames are read from, and past its end.
const AROUND_US: u64 = 1_000_000;
/// How long a last frame lasts when the file says nothing about it.
const PLAIN_FRAME_US: u64 = 40_000;

/// A program that reads `input`, with nothing but files open to it.
pub(super) fn reading(input: &Path) -> [OsString; 4] {
    ["-protocol_whitelist".into(), "file".into(), "-i".into(), input.into()]
}

/// The `ffprobe` beside `ffmpeg`.
fn ffprobe(ffmpeg: &Path) -> PathBuf {
    ffmpeg.with_file_name("ffprobe")
}

async fn read(from: Option<impl AsyncRead + Unpin>, most: u64) -> std::io::Result<Vec<u8>> {
    let mut read = Vec::new();
    if let Some(from) = from {
        from.take(most).read_to_end(&mut read).await?;
    }
    Ok(read)
}

/// Runs `program` to its end and answers what it wrote. Leaving this, by cancel or time, kills it.
pub(super) async fn run(
    program: &Path,
    args: &[impl AsRef<OsStr>],
    input: &Path,
    cancel: &CancellationToken,
) -> Result<Vec<u8>, MaskError> {
    let name = program.file_name().and_then(OsStr::to_str).unwrap_or("ffmpeg").to_owned();
    let failed = |why: &str| MaskError::Video(format!("{name} could not read or write the video: {why}"));
    let mut child = Command::new(program)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true)
        .spawn()
        .map_err(|_| failed("it could not be started."))?;
    let (stdout, stderr) = (child.stdout.take(), child.stderr.take());
    let work = async {
        let (out, messages) = tokio::join!(read(stdout, MAX_OUTPUT), read(stderr, MAX_MESSAGES));
        let (out, messages) = (out?, messages?);
        if out.len() as u64 >= MAX_OUTPUT {
            return Ok::<_, MaskError>(Err(failed("it wrote too much.")));
        }
        let status = child.wait().await?;
        if status.success() {
            return Ok(Ok(out));
        }
        let text = String::from_utf8_lossy(&messages).replace(&*input.to_string_lossy(), "the file");
        Ok(Err(failed(&text.lines().last().unwrap_or("it failed.").chars().take(200).collect::<String>())))
    };
    tokio::select! {
        () = cancel.cancelled() => Err(MaskError::Cancelled),
        done = tokio::time::timeout(TIMEOUT, work) => done.map_err(|_| failed("it took too long."))??,
    }
}

/// The picture of a video as it is displayed, and where the file's clock starts.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Picture {
    pub(super) width: u32,
    pub(super) height: u32,
    start_s: f64,
}

#[derive(Deserialize)]
struct Probe {
    #[serde(default)]
    streams: Vec<Stream>,
    #[serde(default)]
    format: Format,
}

#[derive(Deserialize)]
struct Stream {
    #[serde(default)]
    width: u32,
    #[serde(default)]
    height: u32,
    #[serde(default)]
    side_data_list: Vec<SideData>,
}

#[derive(Deserialize)]
struct SideData {
    rotation: Option<f64>,
}

#[derive(Default, Deserialize)]
struct Format {
    start_time: Option<String>,
}

fn seconds(text: Option<&String>) -> Option<f64> {
    text.and_then(|t| t.parse::<f64>().ok()).filter(|t| t.is_finite())
}

async fn probe<T: serde::de::DeserializeOwned>(
    ffmpeg: &Path,
    file: &Path,
    entries: &str,
    more: &[&str],
    cancel: &CancellationToken,
) -> Result<T, MaskError> {
    let mut args: Vec<OsString> =
        ["-v", "error", "-select_streams", "V:0", "-show_entries", entries, "-of", "json"].map(OsString::from).to_vec();
    args.extend(more.iter().map(OsString::from));
    args.extend(reading(file));
    let out = run(&ffprobe(ffmpeg), &args, file, cancel).await?;
    serde_json::from_slice(&out).map_err(|_| MaskError::Video("ffprobe's answer could not be read.".into()))
}

/// The first video stream that is not a cover picture.
pub(super) async fn picture(ffmpeg: &Path, file: &Path, cancel: &CancellationToken) -> Result<Picture, MaskError> {
    let entries = "stream=width,height:stream_side_data=rotation:format=start_time";
    let found: Probe = probe(ffmpeg, file, entries, &[], cancel).await?;
    let stream = found.streams.first().filter(|s| s.width > 0 && s.height > 0);
    let stream = stream.ok_or_else(|| MaskError::BadRequest("This file has no video.".into()))?;
    // ffmpeg turns the picture itself, by the display matrix.
    let turned = stream.side_data_list.iter().find_map(|d| d.rotation).unwrap_or(0.0);
    let quarter = (turned.abs() % 180.0 - 90.0).abs() < 1.0;
    let (width, height) = if quarter { (stream.height, stream.width) } else { (stream.width, stream.height) };
    Ok(Picture { width, height, start_s: seconds(found.format.start_time.as_ref()).unwrap_or(0.0) })
}

/// One frame of a file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct SourceFrame {
    pub(super) time_us: u64,
    /// How long it is shown.
    pub(super) duration_us: u64,
}

#[derive(Deserialize)]
struct Packets {
    #[serde(default)]
    packets: Vec<Packet>,
}

#[derive(Deserialize)]
struct Packet {
    pts_time: Option<String>,
    dts_time: Option<String>,
    duration_time: Option<String>,
    #[serde(default)]
    flags: String,
}

#[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "a time in a file, not below 0")]
fn micros(seconds: f64) -> u64 {
    (seconds.max(0.0) * 1e6).round() as u64
}

/// The frames from the one shown at `from_us` to at least the first at or after `to_us`, in media order.
pub(super) async fn frames(
    ffmpeg: &Path,
    file: &Path,
    picture: Picture,
    (from_us, to_us): (u64, u64),
    cancel: &CancellationToken,
) -> Result<Vec<SourceFrame>, MaskError> {
    let at = |us: u64| picture.start_s + Duration::from_micros(us).as_secs_f64();
    let end = at(to_us.saturating_add(AROUND_US));
    // ffprobe starts at the keyframe before this, so the frame that is held at `from_us` is read too.
    let start = from_us.checked_sub(AROUND_US).map(|us| format!("{:.6}", at(us))).unwrap_or_default();
    let interval = format!("{start}%{end:.6}");
    let entries = "packet=pts_time,dts_time,duration_time,flags";
    let found: Packets = probe(ffmpeg, file, entries, &["-read_intervals", &interval], cancel).await?;
    let mut frames: Vec<SourceFrame> = found
        .packets
        .iter()
        // Discarded packets are never shown.
        .filter(|packet| !packet.flags.contains('D'))
        .filter_map(|packet| {
            let time = seconds(packet.pts_time.as_ref()).or_else(|| seconds(packet.dts_time.as_ref()))?;
            let duration = seconds(packet.duration_time.as_ref()).map_or(0, micros);
            Some(SourceFrame { time_us: micros(time - picture.start_s), duration_us: duration })
        })
        .collect();
    frames.sort_by_key(|frame| frame.time_us);
    frames.dedup_by_key(|frame| frame.time_us);
    // A frame is shown until the next one comes; only the last one's own length is needed.
    for i in 0..frames.len() {
        let next = frames.get(i + 1).map(|next| next.time_us - frames[i].time_us);
        let before = i.checked_sub(1).map(|p| frames[i].time_us - frames[p].time_us);
        if let Some(next) = next {
            frames[i].duration_us = next;
        } else if frames[i].duration_us == 0 {
            frames[i].duration_us = before.unwrap_or(PLAIN_FRAME_US);
        }
    }
    Ok(frames)
}

/// The frame shown at `time_us`: the last one that starts at or before it, or the first.
pub(super) fn shown(frames: &[SourceFrame], time_us: u64) -> usize {
    frames.partition_point(|frame| frame.time_us <= time_us).saturating_sub(1)
}

/// The frame shown at `time_us` as a PNG, turned as the file says, with its own time.
pub(super) async fn still(
    ffmpeg: &Path,
    file: &Path,
    time_us: u64,
    cancel: &CancellationToken,
) -> Result<(Picture, u64, Vec<u8>), MaskError> {
    let picture = picture(ffmpeg, file, cancel).await?;
    let frames = frames(ffmpeg, file, picture, (time_us, time_us), cancel).await?;
    let none = || MaskError::Video("The video has no frame there.".into());
    let at = shown(&frames, time_us);
    let frame = frames.get(at).ok_or_else(none)?;
    // Sought to just before the frame, so that rounding cannot pass it by.
    let before = at.checked_sub(1).map_or(frame.time_us, |p| u64::midpoint(frames[p].time_us, frame.time_us));
    let seek = format!("{:.6}", Duration::from_micros(before).as_secs_f64());
    let mut args: Vec<OsString> = ["-nostdin", "-v", "error", "-ss", &seek].map(OsString::from).to_vec();
    args.extend(reading(file));
    let one = ["-map", "0:V:0", "-frames:v", "1", "-pix_fmt", "rgb24", "-f", "image2pipe", "-c:v", "png", "pipe:1"];
    args.extend(one.map(OsString::from));
    let png = run(ffmpeg, &args, file, cancel).await?;
    if png.is_empty() { Err(none()) } else { Ok((picture, frame.time_us, png)) }
}
