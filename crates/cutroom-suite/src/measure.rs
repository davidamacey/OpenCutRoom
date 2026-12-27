//! What is measured in a video the photo library has not analysed: how sharp it is, with `FFmpeg`'s `blurdetect`
//! (<https://ffmpeg.org/ffmpeg-filters.html#blurdetect-1>), and where its picture cuts and faces are, which the editing
//! engine finds and keeps. Sound is not measured here.

use std::ffi::OsString;
use std::future::Future;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::Value;
use tokio::io::AsyncWriteExt;
use tokio::process::Command;
use tokio::time::Instant;
use tokio_util::sync::CancellationToken;

use crate::SuiteError;
use crate::net::{has_room, remote_text};
use crate::privacy::Span;

/// How long reading a video's sharpness may take.
const FFMPEG_TIMEOUT: Duration = Duration::from_secs(15 * 60);
/// How long the engine may take over one of its readings. It carries on after that, and a later run finds it done.
const READING_TIMEOUT: Duration = Duration::from_secs(10 * 60);
/// Seconds one request for a reading waits (the engine's own bound is 60).
const READING_WAIT_S: u32 = 50;
/// Between two requests, should the engine answer at once that it is not done.
const READING_PAUSE: Duration = Duration::from_secs(1);
/// Most sharpness values, cuts and face spans kept of one video.
const MAX_KEPT: usize = 2000;
/// Longest note kept.
const NOTE_CHARS: usize = 200;

/// The engine calls this crate makes, over the server's client.
pub trait EngineReads: Send + Sync {
    /// `GET /api<path>` as JSON.
    fn read(&self, path: &str) -> impl Future<Output = Result<Value, SuiteError>> + Send;

    /// The answer of `GET /api<path>`, for a file to be read from it.
    fn open(&self, path: &str) -> impl Future<Output = Result<reqwest::Response, SuiteError>> + Send;

    /// `PUT /api<path>` with a JSON body.
    fn put(&self, path: &str, body: &Value) -> impl Future<Output = Result<(), SuiteError>> + Send;
}

/// How blurred the picture is at one moment.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Blur {
    /// When.
    pub at_s: f64,
    /// `blurdetect`'s value: the width of edges in a picture 640 pixels wide. About 5 is sharp, above 10 blurred.
    pub value: f64,
}

/// What was measured in one video.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Measured {
    /// Blur, at most one value a second.
    pub blur: Vec<Blur>,
    /// Where the picture cuts to another shot.
    pub cuts: Vec<f64>,
    /// Where a face is in view.
    pub faces: Vec<Span>,
    /// What could not be measured, and why.
    pub note: Option<String>,
}

/// How sharp a video is in `span`, or as a whole: 0 is blurred, 1 is sharp. `None` when nothing was read there.
#[must_use]
pub fn sharpness(blur: &[Blur], span: Option<Span>) -> Option<f64> {
    let inside = |b: &&Blur| span.is_none_or(|s| b.at_s >= s.start_s && b.at_s < s.end_s);
    let (sum, count) = blur.iter().filter(inside).fold((0.0, 0.0), |(sum, count), b| (sum + b.value, count + 1.0));
    // Between the value of a crisp picture and that of one plainly out of focus.
    (count > 0.0).then(|| (1.0 - (sum / count - 5.0) / 7.0).clamp(0.0, 1.0))
}

/// What a measurement needs from outside.
pub struct Tools<'a, E> {
    /// The engine.
    pub engine: &'a E,
    /// The `ffmpeg` program.
    pub ffmpeg: &'a Path,
    /// `<data>/imports`: a copy is kept there while it is read, under a name the start-up sweep clears.
    pub imports: &'a Path,
    /// The job was cancelled.
    pub cancel: &'a CancellationToken,
}

/// Measures one video of a project. What fails in the file itself becomes a note, so it is not tried for ever.
///
/// # Errors
/// [`SuiteError::Cancelled`], or the engine, the disk or a file failing before anything was read.
pub async fn measure<E: EngineReads>(tools: &Tools<'_, E>, project: &str, media: &str) -> Result<Measured, SuiteError> {
    let folder = tools.imports.join(project);
    tokio::fs::create_dir_all(&folder).await?;
    let copy = Scratch(folder.join(format!("{media}.measure.part")));
    // The engine's preview copy when it has made one: sharpness is read at 640 pixels anyway.
    let mut answer = cancellable(tools.cancel, tools.engine.open(&format!("/media/{media}/proxy"))).await;
    if matches!(answer, Err(SuiteError::NotFound(_))) {
        answer = cancellable(tools.cancel, tools.engine.open(&format!("/media/{media}/file"))).await;
    }
    let answer = match answer {
        Err(SuiteError::NotFound(why)) => return Ok(Measured { note: Some(why), ..Measured::default() }),
        answer => answer?,
    };
    cancellable(tools.cancel, write(answer, &folder, &copy.0)).await?;
    let mut measured = Measured::default();
    let mut notes = Vec::new();
    match blur(tools.ffmpeg, &copy.0, tools.cancel).await {
        Ok(values) => measured.blur = values,
        Err(SuiteError::Cancelled) => return Err(SuiteError::Cancelled),
        Err(error) => notes.push(error.to_string()),
    }
    drop(copy);
    let at = format!("/projects/{project}/media/{media}");
    match reading(tools, &format!("{at}/picture-cuts")).await {
        Ok(answer) => measured.cuts = numbers(&answer["cuts"], |cut| cut["exactAt"].as_f64().or(cut["at"].as_f64())),
        Err(SuiteError::Cancelled) => return Err(SuiteError::Cancelled),
        Err(error) => notes.push(error.to_string()),
    }
    match reading(tools, &format!("{at}/faces")).await {
        Ok(answer) => {
            measured.faces = numbers(&answer["spans"], |span| {
                let (start_s, end_s) = (span["start"].as_f64()?, span["end"].as_f64()?);
                (end_s > start_s).then_some(Span { start_s, end_s })
            });
        }
        Err(SuiteError::Cancelled) => return Err(SuiteError::Cancelled),
        Err(error) => notes.push(error.to_string()),
    }
    measured.note = (!notes.is_empty()).then(|| remote_text(&notes.join(" "), NOTE_CHARS));
    Ok(measured)
}

async fn write(mut answer: reqwest::Response, folder: &Path, dest: &Path) -> Result<(), SuiteError> {
    if let Some(size) = answer.content_length()
        && !has_room(folder, size).await?
    {
        return Err(SuiteError::DiskFull);
    }
    let mut file = tokio::fs::File::create(dest).await?;
    let broken = |_| SuiteError::Engine("the file broke off while it was being copied.".into());
    while let Some(chunk) = answer.chunk().await.map_err(broken)? {
        file.write_all(&chunk).await?;
    }
    file.flush().await?;
    Ok(())
}

/// A file removed when it goes out of use, however that comes about.
/// A file removed when the work on it ends, however it ends.
pub(crate) struct Scratch(pub(crate) PathBuf);

impl Drop for Scratch {
    fn drop(&mut self) {
        if let Err(error) = std::fs::remove_file(&self.0)
            && error.kind() != std::io::ErrorKind::NotFound
        {
            tracing::warn!(%error, "could not remove a scratch copy");
        }
    }
}

/// Runs `work`, dropping it as soon as the job is cancelled.
pub(crate) async fn cancellable<T>(
    cancel: &CancellationToken,
    work: impl Future<Output = Result<T, SuiteError>>,
) -> Result<T, SuiteError> {
    tokio::select! {
        () = cancel.cancelled() => Err(SuiteError::Cancelled),
        done = work => done,
    }
}

fn numbers<T>(list: &Value, read: impl FnMut(&Value) -> Option<T>) -> Vec<T> {
    list.as_array().into_iter().flatten().filter_map(read).take(MAX_KEPT).collect()
}

/// One of the engine's picture readings of a whole video, asked again until it is done.
async fn reading<E: EngineReads>(tools: &Tools<'_, E>, path: &str) -> Result<Value, SuiteError> {
    let until = Instant::now() + READING_TIMEOUT;
    let path = format!("{path}?wait={READING_WAIT_S}");
    loop {
        let answer = cancellable(tools.cancel, tools.engine.read(&path)).await?;
        if answer["done"] == true {
            return Ok(answer);
        }
        if let Some(error) = answer["error"].as_str() {
            return Err(SuiteError::Engine(remote_text(error, NOTE_CHARS)));
        }
        if Instant::now() >= until {
            return Err(SuiteError::Engine("it was still reading the picture after ten minutes.".into()));
        }
        cancellable(tools.cancel, async {
            tokio::time::sleep(READING_PAUSE).await;
            Ok(())
        })
        .await?;
    }
}

/// Only key frames are decoded, at most one a second, so an hour of video takes seconds.
fn arguments(input: &Path) -> Vec<OsString> {
    let graph = "select='isnan(prev_selected_t)+gte(t-prev_selected_t,1)',scale=640:-2,blurdetect,\
                 metadata=mode=print:key=lavfi.blur:file=-";
    let mut args: Vec<OsString> = ["-nostdin", "-v", "error", "-skip_frame", "nokey"].map(OsString::from).to_vec();
    args.extend(["-protocol_whitelist".into(), "file".into(), "-i".into(), input.into()]);
    args.extend(["-map", "0:v:0", "-vf", graph, "-fps_mode", "passthrough", "-f", "null", "-"].map(OsString::from));
    args
}

async fn blur(ffmpeg: &Path, input: &Path, cancel: &CancellationToken) -> Result<Vec<Blur>, SuiteError> {
    let failed = |why: &str| SuiteError::Internal(format!("The sharpness could not be measured: {why}"));
    let child = Command::new(ffmpeg)
        .args(arguments(input))
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .kill_on_drop(true)
        .spawn()
        .map_err(|_| failed("ffmpeg could not be started."))?;
    let output = tokio::select! {
        // Dropping the child's future kills it.
        () = cancel.cancelled() => return Err(SuiteError::Cancelled),
        output = tokio::time::timeout(FFMPEG_TIMEOUT, child.wait_with_output()) =>
            output.map_err(|_| failed("ffmpeg took too long."))??,
    };
    if !output.status.success() {
        return Err(failed("ffmpeg could not read the video."));
    }
    let values = printed(&String::from_utf8_lossy(&output.stdout));
    if values.is_empty() { Err(failed("the video has no picture to read.")) } else { Ok(values) }
}

/// The values `metadata=print` wrote: a line with the time (`pts_time:4.2`), then one with the value (`lavfi.blur=5.1`).
fn printed(text: &str) -> Vec<Blur> {
    let mut at = None;
    let mut values = Vec::new();
    for line in text.lines() {
        if let Some((_, time)) = line.split_once("pts_time:") {
            at = time.split_whitespace().next().and_then(|t| t.parse::<f64>().ok());
        } else if let (Some(at_s), Some(value)) =
            (at.take(), line.strip_prefix("lavfi.blur=").and_then(|v| v.trim().parse::<f64>().ok()))
            && value.is_finite()
        {
            values.push(Blur { at_s, value });
        }
    }
    // A long video keeps every nth value.
    let step = values.len().div_ceil(MAX_KEPT).max(1);
    values.into_iter().step_by(step).collect()
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use serde_json::json;

    use super::*;

    /// An engine with one video, whose cuts are done at the second request.
    struct Engine {
        asked: Mutex<Vec<String>>,
        faces: Value,
        /// The file addresses that answer "not found".
        absent: &'static [&'static str],
    }

    impl EngineReads for Engine {
        fn read(&self, path: &str) -> impl Future<Output = Result<Value, SuiteError>> + Send {
            let mut asked = self.asked.lock().unwrap();
            asked.push(path.to_owned());
            let done = asked.len() > 1;
            let cuts = if done { json!([{"at": 1.0, "exactAt": 1.02}, {"at": 3.0}]) } else { json!([]) };
            let cuts = json!({"cuts": cuts, "done": done});
            std::future::ready(Ok(if path.contains("/faces") { self.faces.clone() } else { cuts }))
        }

        fn open(&self, path: &str) -> impl Future<Output = Result<reqwest::Response, SuiteError>> + Send {
            std::future::ready(if self.absent.iter().any(|end| path.ends_with(end)) {
                Err(SuiteError::NotFound("source file not found".into()))
            } else {
                Ok(axum::http::Response::new("video").into())
            })
        }

        fn put(&self, path: &str, _: &Value) -> impl Future<Output = Result<(), SuiteError>> + Send {
            std::future::ready(Err(SuiteError::Internal(format!("a measurement writes nothing: {path}"))))
        }
    }

    fn engine(faces: Value) -> Engine {
        Engine { asked: Mutex::default(), faces, absent: &[] }
    }

    /// Stands in for `ffmpeg`: a test needs neither the program nor a video.
    fn program(dir: &Path, script: &str) -> PathBuf {
        use std::os::unix::fs::PermissionsExt;
        let path = dir.join("ffmpeg");
        std::fs::write(&path, format!("#!/bin/sh\n{script}\n")).unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
        path
    }

    async fn run(
        dir: &Path,
        engine: &Engine,
        script: &str,
        cancel: &CancellationToken,
    ) -> Result<Measured, SuiteError> {
        let (ffmpeg, imports) = (program(dir, script), dir.join("imports"));
        measure(&Tools { engine, ffmpeg: &ffmpeg, imports: &imports, cancel }, "p1", "m1").await
    }

    fn left(dir: &Path) -> usize {
        std::fs::read_dir(dir.join("imports/p1")).unwrap().count()
    }

    #[tokio::test]
    async fn a_video_is_measured_and_its_copy_removed() {
        let dir = tempfile::tempdir().unwrap();
        let faces =
            json!({"spans": [{"track": 1, "start": 0.5, "end": 2.0}, {"start": 4.0, "end": 4.0}], "done": true});
        let engine = engine(faces);
        // The copy must be there while it is read.
        let script = "for a in \"$@\"; do case \"$a\" in *.measure.part) test \"$(cat \"$a\")\" = video || exit 1;; esac; done\n\
                      printf 'frame:0    pts:0       pts_time:0\\nlavfi.blur=5.25\\nframe:1 pts:9 pts_time:1.5\\n\
                      lavfi.blur=nan\\nframe:2 pts:18 pts_time:3\\nlavfi.blur=12.5\\n'";
        let measured = run(dir.path(), &engine, script, &CancellationToken::new()).await.unwrap();
        assert_eq!(measured.blur, [Blur { at_s: 0.0, value: 5.25 }, Blur { at_s: 3.0, value: 12.5 }]);
        assert_eq!(measured.cuts, [1.02, 3.0]);
        assert_eq!(measured.faces, [Span { start_s: 0.5, end_s: 2.0 }]);
        assert_eq!(measured.note, None);
        assert_eq!(engine.asked.lock().unwrap().len(), 3, "the cuts were asked for again");
        assert_eq!(left(dir.path()), 0);
    }

    #[tokio::test]
    async fn what_cannot_be_read_becomes_a_note() {
        let dir = tempfile::tempdir().unwrap();
        let engine = engine(json!({"spans": [], "done": false, "error": "no such\nstream"}));
        engine.asked.lock().unwrap().push("the cuts are done at once".into());
        let measured = run(dir.path(), &engine, "exit 1", &CancellationToken::new()).await.unwrap();
        let note = measured.note.unwrap();
        assert!(note.contains("ffmpeg could not read the video") && note.contains("no such stream"), "{note}");
        assert_eq!(measured.cuts.len(), 2, "the rest is kept");
        assert_eq!(left(dir.path()), 0);
    }

    /// The engine has no preview of a recording with several audio tracks until somebody plays it.
    #[tokio::test]
    async fn the_original_is_read_when_there_is_no_preview() {
        let dir = tempfile::tempdir().unwrap();
        let script = "echo pts_time:0; echo lavfi.blur=5";
        let faces = || json!({"spans": [], "done": true});
        let no_preview = Engine { absent: &["/proxy"], ..engine(faces()) };
        let measured = run(dir.path(), &no_preview, script, &CancellationToken::new()).await.unwrap();
        assert_eq!((measured.blur.len(), measured.note), (1, None));

        let no_file = Engine { absent: &["/proxy", "/file"], ..engine(faces()) };
        let measured = run(dir.path(), &no_file, script, &CancellationToken::new()).await.unwrap();
        assert_eq!(measured.note.as_deref(), Some("source file not found"), "said, not tried for ever");
    }

    #[tokio::test]
    async fn a_cancelled_measurement_leaves_no_copy() {
        let dir = tempfile::tempdir().unwrap();
        let engine = engine(Value::Null);
        let cancel = CancellationToken::new();
        let stop = cancel.clone();
        tokio::spawn(async move {
            tokio::time::sleep(Duration::from_millis(200)).await;
            stop.cancel();
        });
        let done = tokio::time::timeout(Duration::from_secs(5), run(dir.path(), &engine, "exec sleep 60", &cancel));
        assert!(matches!(done.await.expect("it was not stopped"), Err(SuiteError::Cancelled)));
        assert_eq!(left(dir.path()), 0);
    }

    #[test]
    fn a_long_video_keeps_a_bounded_number_of_values() {
        let lines: Vec<_> = (0..5000).map(|t| format!("frame:{t} pts:{t} pts_time:{t}\nlavfi.blur=5")).collect();
        let values = printed(&lines.join("\n"));
        assert!((1000..=MAX_KEPT).contains(&values.len()), "{}", values.len());
        assert!(values.last().unwrap().at_s > 4990.0, "the whole length is covered");
    }
}
