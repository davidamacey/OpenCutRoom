//! The Final Cut handoff: ask the engine what the folder holds, then write it (plan correction C6).

use std::collections::HashSet;
use std::path::{Component, Path, PathBuf};

use serde::Serialize;
use tokio::fs;
use tokio::io::{AsyncReadExt, AsyncWriteExt};

use super::engine::{ExportEngine, HandoffBundle, HandoffFile};
use super::names::{dated_stem, reserve_folder, today};
use super::pathmap::PathMap;
use super::{ExportError, JobControl, Keep, cancellable, check_output_dir};

const COPY_CHUNK: usize = 1024 * 1024;
/// The share of the progress bar that passes before the copying starts.
const PREPARE_SHARE: f64 = 0.1;

/// What the handoff job needs.
#[derive(Clone, Debug)]
pub struct HandoffInputs {
    /// The engine project.
    pub project_id: String,
    /// The timeline version to hand off.
    pub version: String,
    /// The mix the timeline files are titled after; the engine calls it "Main" when none is named.
    pub branch: Option<String>,
    /// Also write the processed audio stems.
    pub processed_audio: bool,
    /// The configured exports folder.
    pub exports_dir: PathBuf,
    /// The media folders, which the exports folder must not be inside.
    pub media_roots: Vec<PathBuf>,
    /// The films folder, which the exports folder must not be inside either (a library scan of the films would take
    /// in the handoff's copies).
    pub films_dir: PathBuf,
    /// How the Mac sees cutroom's folders, when it differs.
    pub path_map: Option<PathMap>,
}

/// The finished job.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct HandoffResult {
    /// The folder's name in the exports folder.
    pub folder: String,
    /// The folder as the Mac sees it, which the timeline files link to.
    pub mac_folder: String,
    /// Files written.
    pub files: usize,
    /// Bytes of footage and audio copied.
    pub bytes: u64,
    /// False on a silent timeline; absent when audio was not asked for.
    pub processed_audio: Option<bool>,
}

/// An engine file path as a path inside the folder: relative, with no `.`, `..` or empty part.
fn entry_path(path: &str) -> Result<PathBuf, ExportError> {
    let inside = !path.is_empty()
        && !path.contains(['\0', '\\'])
        && path.split('/').all(|part| !matches!(part, "" | "." | ".."))
        && Path::new(path).components().all(|c| matches!(c, Component::Normal(_)));
    if inside {
        Ok(PathBuf::from(path))
    } else {
        Err(ExportError::Engine(format!("it named a file outside the handoff folder: {path:?}")))
    }
}

enum Planned<'a> {
    Text(PathBuf, &'a str),
    Copy(PathBuf, &'a Path),
}

/// Checks every entry before anything is written, and counts the bytes to copy.
async fn plan<'a>(folder: &Path, files: &'a [HandoffFile]) -> Result<(Vec<Planned<'a>>, u64), ExportError> {
    let mut seen = HashSet::new();
    let mut planned = Vec::with_capacity(files.len());
    let mut bytes = 0_u64;
    for file in files {
        let (path, entry) = match file {
            HandoffFile::Text { path, text } => {
                let relative = entry_path(path)?;
                (path, Planned::Text(folder.join(relative), text))
            }
            HandoffFile::Copy { path, source, size } => {
                let relative = entry_path(path)?;
                let found = fs::metadata(source).await.map_err(ExportError::io("read a source file"))?;
                if !source.is_absolute() || !found.is_file() {
                    return Err(ExportError::Engine(format!("the source of {path:?} is not a file")));
                }
                bytes = bytes.saturating_add(*size);
                (path, Planned::Copy(folder.join(relative), source))
            }
        };
        if !seen.insert(path.as_str()) {
            return Err(ExportError::Engine(format!("it named {path:?} twice")));
        }
        planned.push(entry);
    }
    Ok((planned, bytes))
}

async fn create_parent(path: &Path) -> Result<(), ExportError> {
    let Some(parent) = path.parent() else {
        return Ok(());
    };
    fs::create_dir_all(parent).await.map_err(ExportError::io("create a folder in the handoff"))
}

async fn create_new(path: &Path) -> Result<fs::File, ExportError> {
    fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)
        .await
        .map_err(ExportError::io("create a handoff file"))
}

/// Copies in chunks so a long copy reports progress and can be cancelled.
async fn copy(
    source: &Path,
    dest: &Path,
    control: &dyn JobControl,
    mut copied: impl FnMut(u64) + Send,
) -> Result<(), ExportError> {
    let mut from = fs::File::open(source).await.map_err(ExportError::io("open a source file"))?;
    let mut to = create_new(dest).await?;
    let mut chunk = vec![0; COPY_CHUNK];
    loop {
        if control.cancelled() {
            return Err(ExportError::Cancelled);
        }
        let read = from.read(&mut chunk).await.map_err(ExportError::io("read a source file"))?;
        if read == 0 {
            break;
        }
        to.write_all(&chunk[..read]).await.map_err(ExportError::io("copy into the handoff"))?;
        copied(read as u64);
    }
    to.flush().await.map_err(ExportError::io("copy into the handoff"))
}

/// Writes the bundle into the new, empty `folder`.
async fn write_bundle(
    folder: &Path,
    bundle: &HandoffBundle,
    path_map: Option<&PathMap>,
    control: &dyn JobControl,
) -> Result<u64, ExportError> {
    let (planned, total) = plan(folder, &bundle.files).await?;
    let mut done = 0_u64;
    for entry in planned {
        if control.cancelled() {
            return Err(ExportError::Cancelled);
        }
        match entry {
            Planned::Text(dest, text) => {
                let text = path_map.map_or_else(|| text.into(), |map| map.rewrite_file_urls(text));
                create_parent(&dest).await?;
                let mut file = create_new(&dest).await?;
                file.write_all(text.as_bytes()).await.map_err(ExportError::io("write a timeline file"))?;
                file.flush().await.map_err(ExportError::io("write a timeline file"))?;
            }
            Planned::Copy(dest, source) => {
                create_parent(&dest).await?;
                copy(source, &dest, control, |bytes| {
                    done += bytes;
                    #[expect(clippy::cast_precision_loss, reason = "a progress fraction")]
                    let fraction = done as f64 / total.max(1) as f64;
                    control.progress(PREPARE_SHARE + fraction.min(1.0) * (1.0 - PREPARE_SHARE));
                })
                .await?;
            }
        }
    }
    Ok(done)
}

/// The folder as the Mac sees it.
fn mac_folder(folder: &Path, path_map: Option<&PathMap>) -> Result<String, ExportError> {
    let server = folder.to_str().ok_or_else(|| ExportError::NotConfigured("the exports folder is not UTF-8".into()))?;
    match path_map {
        None => Ok(server.to_owned()),
        Some(map) => map.mac_path(server).ok_or_else(|| {
            ExportError::NotConfigured("the exports folder is outside the folder the Final Cut path map covers".into())
        }),
    }
}

async fn fill<E: ExportEngine>(
    engine: &E,
    inputs: &HandoffInputs,
    folder: &Path,
    control: &dyn JobControl,
) -> Result<HandoffResult, ExportError> {
    let path_map = inputs.path_map.as_ref();
    let mac = mac_folder(folder, path_map)?;
    let branch = inputs.branch.as_deref();
    let asked = engine.handoff(&inputs.project_id, &inputs.version, branch, &mac, inputs.processed_audio);
    let bundle = cancellable(control, asked).await?;
    control.progress(PREPARE_SHARE);
    let written = write_bundle(folder, &bundle, path_map, control).await;
    if let Some(staging) = &bundle.staging
        && let Err(error) = engine.release_handoff(staging).await
    {
        tracing::warn!(%error, "could not release the handoff staging folder");
    }
    Ok(HandoffResult {
        folder: folder.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(),
        mac_folder: mac,
        files: bundle.files.len(),
        bytes: written?,
        processed_audio: bundle.processed_audio,
    })
}

/// The handoff job. A folder that could not be completed is removed.
///
/// # Errors
///
/// [`ExportError`] when the folders are unusable, the engine fails or names a file outside the
/// folder, the job is cancelled or a file cannot be written.
pub async fn run_handoff<E: ExportEngine>(
    engine: &E,
    inputs: &HandoffInputs,
    control: &dyn JobControl,
) -> Result<HandoffResult, ExportError> {
    let keep =
        Keep { media_roots: &inputs.media_roots, exempt: None, outside: Some((inputs.films_dir.as_path(), "films")) };
    check_output_dir(&inputs.exports_dir, keep, "exports").await?;
    let cut = engine.cut(&inputs.project_id, &inputs.version).await?;
    fs::create_dir_all(&inputs.exports_dir).await.map_err(ExportError::io("create the exports folder"))?;
    let stem = dated_stem(&cut.project_name, &today());
    let folder = reserve_folder(&inputs.exports_dir, &stem).await?;
    let filled = fill(engine, inputs, &folder, control).await;
    if filled.is_err()
        && let Err(error) = fs::remove_dir_all(&folder).await
    {
        tracing::warn!(%error, "could not remove an unfinished handoff folder");
    }
    if filled.is_ok() {
        control.progress(1.0);
    }
    filled
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::exports::fake::{Control, FakeEngine, Scratch};

    fn inputs(dir: &Path, path_map: Option<PathMap>) -> HandoffInputs {
        HandoffInputs {
            project_id: "p1".into(),
            version: "v7".into(),
            branch: None,
            processed_audio: true,
            exports_dir: dir.join("exports"),
            media_roots: vec![dir.join("media")],
            films_dir: dir.join("films"),
            path_map,
        }
    }

    fn text(path: &str, text: &str) -> HandoffFile {
        HandoffFile::Text { path: path.into(), text: text.into() }
    }

    fn source(dir: &Path, path: &str, content: &[u8]) -> HandoffFile {
        let source = dir.join("engine-media.mov");
        std::fs::write(&source, content).expect("source");
        HandoffFile::Copy { path: path.into(), source, size: content.len() as u64 }
    }

    #[test]
    fn entries_stay_inside_the_folder() {
        for bad in ["", "/etc/x", "../x", "Media/../../x", "Media//x", "./x", "a\\..\\x", "x/", "a\0"] {
            assert!(entry_path(bad).is_err(), "{bad:?}");
        }
        assert_eq!(entry_path("Media/a..b.mov").expect("ok"), Path::new("Media/a..b.mov"));
    }

    #[tokio::test]
    async fn the_engine_is_asked_for_the_mix_being_handed_off() {
        let dir = Scratch::new("handoff-mix");
        let engine = FakeEngine::new();
        let mut asked = inputs(dir.path(), None);
        asked.branch = Some("9:16".into());

        run_handoff(&engine, &asked, &Control::default()).await.expect("handoff");

        assert_eq!(engine.handoff_mix().as_deref(), Some("9:16"));
    }

    #[tokio::test]
    async fn writes_the_tree_and_links_the_mac_path() {
        let dir = Scratch::new("handoff-ok");
        let exports = dir.path().join("exports");
        let map = PathMap::new(exports.to_str().expect("utf8"), "/Volumes/appdata/exports").expect("valid");
        let server_url = format!("file://{}/x.mov", exports.to_str().expect("utf8"));
        let mut engine = FakeEngine::new();
        engine.bundle = HandoffBundle {
            files: vec![
                text("Lake.fcpxml", &format!("<a src=\"{server_url}\"/>")),
                source(dir.path(), "Media/IMG_1.MOV", b"footage"),
                text("Read me.txt", "read me"),
            ],
            staging: Some("s1".into()),
            processed_audio: Some(true),
        };
        let control = Control::default();

        let done = run_handoff(&engine, &inputs(dir.path(), map), &control).await.expect("handoff");

        let name = format!("Lake trip {}", today());
        assert_eq!(done.folder, name);
        assert_eq!(done.mac_folder, format!("/Volumes/appdata/exports/{name}"));
        assert_eq!((done.files, done.bytes, done.processed_audio), (3, 7, Some(true)));
        assert_eq!(engine.handoff_folder().as_deref(), Some(done.mac_folder.as_str()));
        let folder = exports.join(&name);
        let read = |path: &str| std::fs::read_to_string(folder.join(path)).expect("read");
        assert_eq!(read("Lake.fcpxml"), "<a src=\"file:///Volumes/appdata/exports/x.mov\"/>");
        assert_eq!(read("Media/IMG_1.MOV"), "footage");
        assert_eq!(read("Read me.txt"), "read me");
        assert_eq!(engine.staging_released(), ["s1"]);
        assert_eq!(control.last_progress(), 1.0);
    }

    #[tokio::test]
    async fn footage_is_never_copied_among_the_originals() {
        let dir = Scratch::new("handoff-media");
        let engine = FakeEngine::new();
        let mut bad = inputs(dir.path(), None);
        bad.exports_dir = dir.path().join("media/exports");

        let error = run_handoff(&engine, &bad, &Control::default()).await.expect_err("refused");

        assert!(matches!(error, ExportError::NotConfigured(_)));
        assert!(!bad.exports_dir.exists());
    }

    #[tokio::test]
    async fn the_handoff_folder_is_never_inside_the_films_folder() {
        let dir = Scratch::new("handoff-films");
        let mut bad = inputs(dir.path(), None);
        bad.exports_dir = dir.path().join("films/handoff");

        let error = run_handoff(&FakeEngine::new(), &bad, &Control::default()).await.expect_err("refused");

        assert!(matches!(error, ExportError::NotConfigured(_)), "{error:?}");
        assert!(!bad.exports_dir.exists());
    }

    #[tokio::test]
    async fn an_escaping_entry_writes_nothing() {
        let dir = Scratch::new("handoff-escape");
        let mut engine = FakeEngine::new();
        engine.bundle = HandoffBundle {
            files: vec![text("ok.txt", "x"), text("../escaped.txt", "x")],
            staging: Some("s1".into()),
            processed_audio: None,
        };

        let error = run_handoff(&engine, &inputs(dir.path(), None), &Control::default()).await.expect_err("refused");

        assert!(matches!(error, ExportError::Engine(_)));
        assert!(!dir.path().join("exports/escaped.txt").exists());
        let left = std::fs::read_dir(dir.path().join("exports")).expect("list").count();
        assert_eq!(left, 0, "the half-made folder is removed");
        assert_eq!(engine.staging_released(), ["s1"]);
    }

    #[tokio::test]
    async fn the_same_entry_twice_is_refused() {
        let dir = Scratch::new("handoff-twice");
        let mut engine = FakeEngine::new();
        engine.bundle =
            HandoffBundle { files: vec![text("a.txt", "1"), text("a.txt", "2")], staging: None, processed_audio: None };

        let error = run_handoff(&engine, &inputs(dir.path(), None), &Control::default()).await.expect_err("refused");

        assert!(matches!(error, ExportError::Engine(_)));
    }

    #[tokio::test]
    async fn a_map_that_misses_the_exports_folder_stops_before_the_engine() {
        let dir = Scratch::new("handoff-map");
        let engine = FakeEngine::new();
        let map = PathMap::new("/somewhere/else", "/Volumes/x").expect("valid");

        let error = run_handoff(&engine, &inputs(dir.path(), map), &Control::default()).await.expect_err("refused");

        assert!(matches!(error, ExportError::NotConfigured(_)));
        assert_eq!(engine.handoff_folder(), None);
    }
}
