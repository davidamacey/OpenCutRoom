//! The finished film: render it, copy it to the films folder with a sidecar, and hand the folder
//! to `OpenProcessor`.

use std::path::{Path, PathBuf};
use std::time::Duration;

use cutroom_core::FailedPolls;
use cutroom_core::id::safe_segment;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tokio::fs;
use tokio::time::Instant;

use super::engine::{CutInfo, ExportEngine, ExportOptions, MAIN_MIX, Render, RenderSpec, RenderState, Shape};
use super::names::{dated_stem, reserve_film, today};
use super::{ExportError, JobControl, Keep, cancellable, check_output_dir};

/// A render is stopped when it stalls, not because it is long (as render managers do): this long at work without its
/// progress advancing. Time waiting behind the engine's other renders does not count.
pub(super) const RENDER_STALL: Duration = Duration::from_secs(30 * 60);
/// A safety net for a render that creeps or never leaves the queue, far past an honest feature on a CPU. The film
/// lane's timeout sits above it, so that there is time left to fetch the file.
pub const RENDER_CEILING: Duration = Duration::from_secs(48 * 60 * 60);
/// A part untouched this long belongs to no running export: a download writes all the time.
const STALE_PART: Duration = Duration::from_secs(60 * 60);
/// Longest the job waits for the engine to measure a finished film; the film is kept either way.
pub const REPORT_LIMIT: Duration = Duration::from_secs(30 * 60);
/// How long one wait call holds on.
const RENDER_WAIT: Duration = Duration::from_secs(20);
/// Least time between two wait calls, for an engine that answers at once.
const RENDER_POLL: Duration = Duration::from_millis(500);
/// The pause after a wait call that got no answer.
const RENDER_RETRY: Duration = Duration::from_secs(5);
/// The share of the progress bar the render takes.
const RENDER_SHARE: f64 = 0.9;
/// The share reached once the film is written; the rest is its report.
const FILM_SHARE: f64 = 0.95;
/// How long one report call holds on.
const REPORT_WAIT: Duration = Duration::from_secs(30);

/// The export page's MP4 levels.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize, utoipa::ToSchema)]
#[serde(rename_all = "lowercase")]
pub enum Quality {
    /// A smaller file for sharing a draft.
    Compressed,
    /// Looks like the original in a smaller file.
    High,
    /// Matches the original footage.
    Original,
}

impl Quality {
    /// The render Scarlet's own export page asks for at this level.
    fn spec(self, version: &str, owner: &str, mix: Option<&str>) -> RenderSpec {
        let (kind, quality) = match self {
            Self::Compressed => ("export", "preview"),
            Self::High => ("full", "delivery"),
            Self::Original => ("export", "delivery"),
        };
        RenderSpec {
            version: version.to_owned(),
            kind,
            quality,
            export_options: (self == Self::Original).then_some(ExportOptions { best_quality: true }),
            owner: owner.to_owned(),
            mix: mix.map(str::to_owned),
        }
    }
}

/// What the film job needs.
#[derive(Clone, Debug)]
pub struct FilmInputs {
    /// The engine project.
    pub project_id: String,
    /// The timeline version to export.
    pub version: String,
    /// The MP4 level.
    pub quality: Quality,
    /// The mix the version is of; its name goes in the file's and its settings shape the film.
    pub mix: Option<String>,
    /// Send the film to `OpenProcessor` when it is written.
    pub ingest: bool,
    /// A UUID unique to this job (the job's public id).
    pub job_id: String,
    /// The configured films folder; films are written nowhere else.
    pub films_dir: PathBuf,
    /// The read-only media folders, which the films folder must not be inside.
    pub media_roots: Vec<PathBuf>,
    /// The films folder the operator configured (`CUTROOM_FILMS_DIR`). It alone may sit inside a media folder, as the
    /// desktop default `~/Videos/OpenCutRoom` does; a folder picked in the settings may not.
    pub configured_films_dir: Option<PathBuf>,
}

/// The library a finished film is sent to.
pub trait FilmLibrary: Send + Sync {
    /// Asks the library to take in the films folder that holds `film`. `Ok(None)` when no
    /// library with write access is set up; `Ok(Some(run_id))` when a run started.
    fn ingest_film(
        &self,
        film: &Path,
        idempotency_key: &str,
    ) -> impl Future<Output = Result<Option<String>, String>> + Send;
}

/// What became of the library step.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum IngestState {
    /// The editor did not ask for it.
    NotRequested,
    /// No library key that may write; the library's own scan will find the film.
    LeftForScan,
    /// An ingest run started.
    Started {
        /// The library's run id.
        run_id: String,
    },
    /// The library refused; the film is still in the films folder.
    Failed {
        /// The library's reason.
        message: String,
    },
}

/// The finished job.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct FilmResult {
    /// The film's file name in the films folder.
    pub film: String,
    /// Its size.
    pub bytes: u64,
    /// The mix it is of.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mix: Option<String>,
    /// The engine's measurements of the finished file (its `ExportReport`), as it sends them.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub report: Option<Value>,
    /// The library step.
    pub ingest: IngestState,
}

/// The record next to a film, for later lineage. Holds no paths.
#[derive(Serialize)]
struct Sidecar<'a> {
    format: &'static str,
    app_version: &'static str,
    created_at: String,
    film: &'a str,
    bytes: u64,
    project: SidecarProject<'a>,
    timeline_version: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    mix: Option<&'a str>,
    render: SidecarRender<'a>,
    sources: &'a [super::CutSource],
}

#[derive(Serialize)]
struct SidecarProject<'a> {
    id: &'a str,
    name: &'a str,
}

#[derive(Serialize)]
struct SidecarRender<'a> {
    id: &'a str,
    quality: Quality,
}

/// Refuses a films folder that is not a full path or is among the originals. The operator's own (`configured`) may sit
/// inside a media folder.
///
/// # Errors
///
/// [`ExportError::NotConfigured`].
pub async fn check_films_dir(
    films: &Path,
    media_roots: &[PathBuf],
    configured: Option<&Path>,
) -> Result<(), ExportError> {
    let keep = Keep { media_roots, exempt: configured, outside: None };
    check_output_dir(films, keep, "films").await
}

async fn check(inputs: &FilmInputs) -> Result<(), ExportError> {
    check_films_dir(&inputs.films_dir, &inputs.media_roots, inputs.configured_films_dir.as_deref()).await?;
    let id = &inputs.job_id;
    // A UUID has no `_`.
    if !safe_segment(id) || id.contains('_') {
        return Err(ExportError::Invalid("the job id is not a UUID".into()));
    }
    Ok(())
}

/// Watches a render that is still going, one look at a time.
struct Watchdog {
    started: Instant,
    looked: Instant,
    /// The furthest the render has got. An engine that starts a render over has to pass it again.
    furthest: f64,
    stalled: Duration,
}

impl Watchdog {
    fn new() -> Self {
        let now = Instant::now();
        Self { started: now, looked: now, furthest: 0.0, stalled: Duration::ZERO }
    }

    fn look(&mut self, render: &Render) -> Result<(), ExportError> {
        let now = Instant::now();
        let since = now.duration_since(std::mem::replace(&mut self.looked, now));
        if render.progress > self.furthest {
            self.furthest = render.progress;
            self.stalled = Duration::ZERO;
        } else if render.state == RenderState::Running {
            self.stalled += since;
        }
        if self.stalled >= RENDER_STALL {
            return Err(ExportError::Stalled);
        }
        if now.duration_since(self.started) >= RENDER_CEILING {
            return Err(ExportError::Timeout);
        }
        Ok(())
    }
}

async fn wait_for<E: ExportEngine>(
    engine: &E,
    mut render: Render,
    control: &dyn JobControl,
) -> Result<Render, ExportError> {
    let mut watchdog = Watchdog::new();
    let mut polls = FailedPolls::default();
    loop {
        match render.state {
            RenderState::Done => return Ok(render),
            RenderState::Failed => {
                let why = render.error.unwrap_or_else(|| "no reason given".into());
                return Err(ExportError::Render(why));
            }
            RenderState::Cancelled => {
                return Err(ExportError::Render("the engine cancelled it".into()));
            }
            RenderState::Queued | RenderState::Running => {}
        }
        watchdog.look(&render)?;
        control.progress(render.progress.clamp(0.0, 1.0) * RENDER_SHARE);
        let asked = Instant::now();
        let answer = match cancellable(control, engine.wait_render(&render.id, RENDER_WAIT)).await {
            Err(ExportError::Cancelled) => return Err(ExportError::Cancelled),
            answer => answer,
        };
        let pause = match polls.take(answer)? {
            Some(next) => {
                render = next;
                if !matches!(render.state, RenderState::Queued | RenderState::Running) {
                    continue;
                }
                RENDER_POLL.saturating_sub(asked.elapsed())
            }
            None => RENDER_RETRY,
        };
        cancellable(control, async {
            tokio::time::sleep(pause).await;
            Ok(())
        })
        .await?;
    }
}

/// Refuses a render drawn with other settings than the mix's own, which is what the engine does with a mix that is
/// not open when it does not read the name (it draws with the open mix's).
fn check_shape(inputs: &FilmInputs, expected: Option<Shape>, render: &Render) -> Result<(), ExportError> {
    match (&inputs.mix, expected) {
        (Some(mix), Some(expected)) if render.settings != Some(expected) => Err(ExportError::Invalid(format!(
            "the engine draws with the settings of the mix open in the editor, and {mix} is set differently. \
             Open {mix} in the editor and export it from there"
        ))),
        _ => Ok(()),
    }
}

/// The engine's measurements of the finished render, waiting while it reads the file. A report that cannot be had
/// never costs the film: it says why instead. `None` once the job is cancelled.
async fn measure<E: ExportEngine>(
    engine: &E,
    inputs: &FilmInputs,
    render_id: &str,
    control: &dyn JobControl,
) -> Option<Value> {
    let started = Instant::now();
    let mut polls = FailedPolls::default();
    loop {
        let asked = Instant::now();
        let call = engine.export_report(&inputs.project_id, render_id, REPORT_WAIT);
        let pause = match cancellable(control, call).await {
            Err(ExportError::Cancelled) => return None,
            answer => match polls.take(answer) {
                Ok(Some(report)) if report["state"] != "measuring" || started.elapsed() >= REPORT_LIMIT => {
                    return Some(report);
                }
                Ok(Some(_)) => RENDER_POLL.saturating_sub(asked.elapsed()),
                Ok(None) => RENDER_RETRY,
                Err(error) => return Some(json!({ "state": "unavailable", "problem": error.to_string() })),
            },
        };
        let paused = cancellable(control, async {
            tokio::time::sleep(pause).await;
            Ok(())
        });
        paused.await.ok()?;
    }
}

/// Renders, writes the film and measures it, releasing the render whatever happens: the engine reads the report from
/// its own copy of the file.
async fn make<E: ExportEngine>(
    engine: &E,
    inputs: &FilmInputs,
    cut: &CutInfo,
    part: &Path,
    control: &dyn JobControl,
) -> Result<(PathBuf, FilmResult), ExportError> {
    let expected = match &inputs.mix {
        Some(mix) => Some(engine.mix_shape(&inputs.project_id, mix).await?),
        None => None,
    };
    let spec = inputs.quality.spec(&inputs.version, &inputs.job_id, inputs.mix.as_deref());
    let requested = engine.request_render(&inputs.project_id, &spec).await?;
    let render_id = requested.id.clone();
    let made = async {
        check_shape(inputs, expected, &requested)?;
        let render = wait_for(engine, requested, control).await?;
        control.progress(RENDER_SHARE);
        cancellable(control, engine.download_render(&render.id, part)).await?;
        let (film, bytes) = publish(inputs, cut, &render, part).await?;
        control.progress(FILM_SHARE);
        let mut result = FilmResult {
            film: film.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(),
            bytes,
            mix: inputs.mix.clone(),
            report: None,
            ingest: IngestState::NotRequested,
        };
        // The film is there from now on, whatever becomes of the job.
        control.published(&result);
        result.report = measure(engine, inputs, &render.id, control).await;
        if control.cancelled() {
            return Err(ExportError::Cancelled);
        }
        Ok((film, result))
    }
    .await;
    if let Err(error) = engine.release_render(&render_id, &inputs.job_id).await {
        tracing::warn!(%error, "could not release an export render");
    }
    made
}

/// Gives the downloaded `part` its final name and writes the sidecar beside it.
async fn publish(
    inputs: &FilmInputs,
    cut: &CutInfo,
    render: &Render,
    part: &Path,
) -> Result<(PathBuf, u64), ExportError> {
    let bytes = fs::metadata(part).await.map_err(ExportError::io("read the downloaded film"))?.len();
    if bytes == 0 {
        return Err(ExportError::Render("the engine sent an empty file".into()));
    }
    let name = match inputs.mix.as_deref() {
        Some(mix) if mix != MAIN_MIX => format!("{} - {mix}", cut.project_name),
        _ => cut.project_name.clone(),
    };
    let stem = dated_stem(&name, &today());
    let (film, sidecar) = reserve_film(&inputs.films_dir, &stem).await?;
    let name = film.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let record = Sidecar {
        format: "opencutroom_film/1",
        app_version: env!("CARGO_PKG_VERSION"),
        created_at: jiff::Timestamp::now().to_string(),
        film: &name,
        bytes,
        project: SidecarProject { id: &inputs.project_id, name: &cut.project_name },
        timeline_version: &render.version,
        mix: inputs.mix.as_deref(),
        render: SidecarRender { id: &render.id, quality: inputs.quality },
        sources: &cut.sources,
    };
    let written = async {
        let json = serde_json::to_vec_pretty(&record).map_err(|e| ExportError::io("write the sidecar")(e.into()))?;
        fs::write(&sidecar, json).await.map_err(ExportError::io("write the sidecar"))?;
        fs::rename(part, &film).await.map_err(ExportError::io("name the film"))
    }
    .await;
    if let Err(error) = written {
        discard(&sidecar).await;
        discard(&film).await;
        return Err(error);
    }
    Ok((film, bytes))
}

/// Removes a file this job made and no longer wants.
async fn discard(path: &Path) {
    match fs::remove_file(path).await {
        Ok(()) => {}
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => tracing::warn!(%error, "could not remove an unfinished export file"),
    }
}

/// Removes the parts that a killed export left in the films folder. Nothing else is touched.
async fn sweep_parts(films: &Path) {
    let mut entries = match fs::read_dir(films).await {
        Ok(entries) => entries,
        Err(error) => {
            tracing::warn!(%error, "could not look for unfinished exports");
            return;
        }
    };
    loop {
        let entry = match entries.next_entry().await {
            Ok(Some(entry)) => entry,
            Ok(None) => return,
            Err(error) => {
                tracing::warn!(%error, "could not look for unfinished exports");
                return;
            }
        };
        let path = entry.path();
        let ours =
            path.extension().is_some_and(|e| e == "part") && entry.file_name().to_string_lossy().starts_with(".film-");
        let idle = entry.metadata().await.and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok());
        if ours && idle.is_some_and(|idle| idle >= STALE_PART) {
            discard(&path).await;
        }
    }
}

/// The film job.
///
/// # Errors
///
/// [`ExportError`] when the folder is unusable, the engine fails, the job is cancelled or a file
/// cannot be written. A library refusal is not an error: it is reported in the result.
pub async fn run_film<E: ExportEngine, L: FilmLibrary>(
    engine: &E,
    library: &L,
    inputs: &FilmInputs,
    control: &dyn JobControl,
) -> Result<FilmResult, ExportError> {
    check(inputs).await?;
    let cut = engine.cut(&inputs.project_id, &inputs.version).await?;
    fs::create_dir_all(&inputs.films_dir).await.map_err(ExportError::io("create the films folder"))?;
    sweep_parts(&inputs.films_dir).await;
    // Not an .mp4 name, so a library scan never takes a half-written film.
    let part = inputs.films_dir.join(format!(".film-{}.part", inputs.job_id));
    let (film, mut result) = match make(engine, inputs, &cut, &part, control).await {
        Ok(done) => done,
        Err(error) => {
            discard(&part).await;
            return Err(error);
        }
    };
    result.ingest = if inputs.ingest {
        let key = format!("cutroom-film-{}", inputs.job_id);
        match library.ingest_film(&film, &key).await {
            Ok(Some(run_id)) => IngestState::Started { run_id },
            Ok(None) => IngestState::LeftForScan,
            Err(message) => IngestState::Failed { message },
        }
    } else {
        IngestState::NotRequested
    };
    control.progress(1.0);
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::exports::fake::{Control, FakeEngine, FakeLibrary, Pace, Scratch, TALL, WIDE};
    use crate::exports::{HandoffBundle, Shape};

    fn inputs(dir: &Path, ingest: bool) -> FilmInputs {
        FilmInputs {
            project_id: "p1".into(),
            version: "v7".into(),
            quality: Quality::Original,
            mix: None,
            ingest,
            job_id: "0f6c9a52-7d0e-4f0a-9a57-1f2f6e4b8c11".into(),
            films_dir: dir.join("films"),
            media_roots: vec![dir.join("media")],
            configured_films_dir: None,
        }
    }

    fn names(dir: &Path) -> Vec<String> {
        let mut names: Vec<String> = std::fs::read_dir(dir)
            .expect("list")
            .map(|e| e.expect("entry").file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        names
    }

    #[test]
    fn each_level_asks_for_scarlets_own_render() {
        let compressed = Quality::Compressed.spec("v1", "o", None);
        assert_eq!((compressed.kind, compressed.quality), ("export", "preview"));
        let high = Quality::High.spec("v1", "o", None);
        assert_eq!((high.kind, high.quality, high.export_options), ("full", "delivery", None));
        assert_eq!(
            serde_json::to_value(Quality::Original.spec("v1", "o", None)).expect("json"),
            serde_json::json!({"version": "v1", "kind": "export", "quality": "delivery",
                "exportOptions": {"bestQuality": true}, "owner": "o"})
        );
    }

    #[tokio::test]
    async fn writes_the_film_and_its_sidecar_then_ingests() {
        let dir = Scratch::new("film-ok");
        let engine = FakeEngine::new();
        let library = FakeLibrary::new(Ok(Some("run-1".into())));
        let control = Control::default();

        let done = run_film(&engine, &library, &inputs(dir.path(), true), &control).await.expect("export");

        let stem = format!("Lake trip {}", today());
        assert_eq!(done.film, format!("{stem}.mp4"));
        assert_eq!(done.bytes, 5);
        assert_eq!(done.ingest, IngestState::Started { run_id: "run-1".into() });
        let films = dir.path().join("films");
        assert_eq!(names(&films), [format!("{stem}.json"), format!("{stem}.mp4")]);
        let sidecar: serde_json::Value =
            serde_json::from_slice(&std::fs::read(films.join(format!("{stem}.json"))).expect("read")).expect("json");
        assert_eq!(sidecar["format"], "opencutroom_film/1");
        assert_eq!(sidecar["film"], done.film);
        assert_eq!(sidecar["bytes"], 5);
        assert_eq!(sidecar["project"], serde_json::json!({"id": "p1", "name": "Lake: trip"}));
        assert_eq!(sidecar["timeline_version"], "v7");
        assert_eq!(sidecar["render"], serde_json::json!({"id": "r1", "quality": "original"}));
        assert_eq!(sidecar["sources"], serde_json::json!([{"media_id": "m1", "name": "IMG_1.MOV"}]));
        assert_eq!(engine.released(), ["r1"]);
        assert_eq!(library.films(), [films.join(&done.film)]);
        assert_eq!(control.last_progress(), 1.0);
    }

    #[tokio::test]
    async fn a_second_export_keeps_the_first() {
        let dir = Scratch::new("film-twice");
        let engine = FakeEngine::new();
        let library = FakeLibrary::new(Ok(None));
        let control = Control::default();
        let inputs = inputs(dir.path(), true);

        let first = run_film(&engine, &library, &inputs, &control).await.expect("first");
        let second = run_film(&engine, &library, &inputs, &control).await.expect("second");

        assert_eq!(second.film, format!("Lake trip {} 2.mp4", today()));
        assert_ne!(first.film, second.film);
        assert_eq!(second.ingest, IngestState::LeftForScan);
        assert_eq!(names(&inputs.films_dir).len(), 4);
    }

    #[tokio::test]
    async fn a_library_refusal_keeps_the_film() {
        let dir = Scratch::new("film-refused");
        let engine = FakeEngine::new();
        let library = FakeLibrary::new(Err("busy".into()));

        let done = run_film(&engine, &library, &inputs(dir.path(), true), &Control::default()).await.expect("export");

        assert_eq!(done.ingest, IngestState::Failed { message: "busy".into() });
        assert!(dir.path().join("films").join(done.film).exists());
    }

    #[tokio::test]
    async fn a_failed_render_leaves_nothing_behind() {
        let dir = Scratch::new("film-failed");
        let engine = FakeEngine::failing("no space");
        let library = FakeLibrary::new(Ok(None));

        let error =
            run_film(&engine, &library, &inputs(dir.path(), true), &Control::default()).await.expect_err("fails");

        assert_eq!(error.to_string(), "the render failed: no space");
        assert_eq!(names(&dir.path().join("films")), [] as [String; 0]);
        assert_eq!(engine.released(), ["r1"]);
        assert_eq!(library.films(), [] as [std::path::PathBuf; 0]);
    }

    #[tokio::test]
    async fn a_cancelled_job_releases_the_render() {
        let dir = Scratch::new("film-cancel");
        let engine = FakeEngine::new();
        let control = Control::default();
        control.cancel();

        let error = run_film(&engine, &FakeLibrary::new(Ok(None)), &inputs(dir.path(), false), &control)
            .await
            .expect_err("cancelled");

        assert!(matches!(error, ExportError::Cancelled));
        assert_eq!(engine.released(), ["r1"]);
        assert_eq!(names(&dir.path().join("films")), [] as [String; 0]);
    }

    #[tokio::test]
    async fn films_never_go_among_the_originals() {
        let dir = Scratch::new("film-media");
        let engine = FakeEngine::new();
        let mut bad = inputs(dir.path(), false);
        bad.films_dir = dir.path().join("media/films");

        let error =
            run_film(&engine, &FakeLibrary::new(Ok(None)), &bad, &Control::default()).await.expect_err("refused");

        assert!(matches!(error, ExportError::NotConfigured(_)));
        assert!(!bad.films_dir.exists());

        bad.films_dir = dir.path().join("films/../media/films");
        let error =
            run_film(&engine, &FakeLibrary::new(Ok(None)), &bad, &Control::default()).await.expect_err("refused");
        assert!(matches!(error, ExportError::NotConfigured(_)));
    }

    #[tokio::test]
    async fn the_configured_films_folder_may_sit_in_a_media_folder_but_no_other_may() {
        // The desktop default: ~/Videos/OpenCutRoom, with ~/Videos a media folder.
        let dir = Scratch::new("film-configured");
        let engine = FakeEngine::new();
        let mut desktop = inputs(dir.path(), false);
        desktop.films_dir = dir.path().join("media/OpenCutRoom");
        desktop.configured_films_dir = Some(desktop.films_dir.clone());
        run_film(&engine, &FakeLibrary::new(Ok(None)), &desktop, &Control::default()).await.expect("exported");

        let mut other = desktop.clone();
        other.films_dir = dir.path().join("media/Holiday");
        let error =
            run_film(&engine, &FakeLibrary::new(Ok(None)), &other, &Control::default()).await.expect_err("refused");
        assert!(matches!(error, ExportError::NotConfigured(_)));

        let mut root = desktop.clone();
        root.films_dir = dir.path().join("media");
        root.configured_films_dir = Some(root.films_dir.clone());
        let error =
            run_film(&engine, &FakeLibrary::new(Ok(None)), &root, &Control::default()).await.expect_err("refused");
        assert!(matches!(error, ExportError::NotConfigured(_)), "a media folder itself is never the films folder");
    }

    /// The fake engine, whose next wait call gets no answer.
    struct Flaky {
        engine: FakeEngine,
        unanswered: std::sync::atomic::AtomicBool,
    }

    impl ExportEngine for Flaky {
        async fn cut(&self, project: &str, version: &str) -> Result<CutInfo, ExportError> {
            self.engine.cut(project, version).await
        }

        async fn mix_shape(&self, project: &str, mix: &str) -> Result<Shape, ExportError> {
            self.engine.mix_shape(project, mix).await
        }

        async fn export_report(&self, project: &str, id: &str, wait: Duration) -> Result<Value, ExportError> {
            self.engine.export_report(project, id, wait).await
        }

        async fn request_render(&self, project: &str, spec: &RenderSpec) -> Result<Render, ExportError> {
            self.engine.request_render(project, spec).await
        }

        async fn wait_render(&self, id: &str, wait: Duration) -> Result<Render, ExportError> {
            if self.unanswered.swap(false, std::sync::atomic::Ordering::SeqCst) {
                return Err(ExportError::Engine("the engine did not answer".into()));
            }
            self.engine.wait_render(id, wait).await
        }

        async fn release_render(&self, id: &str, owner: &str) -> Result<(), ExportError> {
            self.engine.release_render(id, owner).await
        }

        async fn download_render(&self, id: &str, dest: &Path) -> Result<(), ExportError> {
            self.engine.download_render(id, dest).await
        }

        async fn handoff(
            &self,
            project: &str,
            version: &str,
            branch: Option<&str>,
            folder: &str,
            processed_audio: bool,
        ) -> Result<HandoffBundle, ExportError> {
            self.engine.handoff(project, version, branch, folder, processed_audio).await
        }

        async fn release_handoff(&self, staging: &str) -> Result<(), ExportError> {
            self.engine.release_handoff(staging).await
        }
    }

    #[tokio::test]
    async fn one_unanswered_poll_does_not_end_the_render() {
        let dir = Scratch::new("film-flaky");
        let engine = Flaky { engine: FakeEngine::new(), unanswered: true.into() };

        let done = run_film(&engine, &FakeLibrary::new(Ok(None)), &inputs(dir.path(), false), &Control::default())
            .await
            .expect("exported");

        assert_eq!(done.bytes, 5);
    }

    #[tokio::test]
    async fn a_job_id_that_is_not_a_uuid_is_refused() {
        for bad in [String::new(), "../x".into(), "a_b".into(), "a.b".into(), "a".repeat(129)] {
            let dir = Scratch::new("film-job-id");
            let mut inputs = inputs(dir.path(), false);
            inputs.job_id = bad.clone();
            let refused = check(&inputs).await;
            assert!(matches!(refused, Err(ExportError::Invalid(_))), "{bad}: {refused:?}");
        }
    }

    #[tokio::test]
    async fn parts_left_by_a_killed_export_are_swept() {
        let dir = Scratch::new("film-sweep");
        let films = dir.path().join("films");
        std::fs::create_dir_all(&films).expect("films");
        let old = std::time::SystemTime::now() - Duration::from_secs(2 * 60 * 60);
        let age = |name: &str| {
            let file = std::fs::File::create(films.join(name)).expect("create");
            file.set_modified(old).expect("age");
        };
        age(".film-dead.part");
        age("Holiday.mp4");
        age("notes.part");
        // Another export writing now.
        std::fs::write(films.join(".film-live.part"), b"x").expect("write");

        run_film(&FakeEngine::new(), &FakeLibrary::new(Ok(None)), &inputs(dir.path(), false), &Control::default())
            .await
            .expect("exported");

        let left = names(&films);
        assert!(!left.contains(&".film-dead.part".to_owned()), "{left:?}");
        for kept in [".film-live.part", "Holiday.mp4", "notes.part"] {
            assert!(left.contains(&kept.to_owned()), "{kept} is gone: {left:?}");
        }
    }

    /// Exports through an engine whose render reports what `pace` says, and tells how long it took.
    async fn paced(name: &str, pace: Pace) -> (Result<FilmResult, ExportError>, Duration, Vec<String>) {
        let dir = Scratch::new(name);
        let engine = FakeEngine::paced(pace);
        let started = Instant::now();
        let outcome =
            run_film(&engine, &FakeLibrary::new(Ok(None)), &inputs(dir.path(), false), &Control::default()).await;
        assert_eq!(engine.released(), ["r1"]);
        (outcome, started.elapsed(), names(&dir.path().join("films")))
    }

    const MINUTE: Duration = Duration::from_secs(60);
    const HOUR: Duration = Duration::from_secs(60 * 60);
    const STALLED: &str = "the render made no progress for 30 minutes";

    #[tokio::test(start_paused = true)]
    async fn a_render_that_keeps_advancing_may_take_longer_than_six_hours() {
        let eight_hours = |t: Duration| {
            let state = if t < 8 * HOUR { RenderState::Running } else { RenderState::Done };
            (state, t.div_duration_f64(8 * HOUR))
        };
        let (outcome, took, files) = paced("film-long", eight_hours).await;

        outcome.expect("exported");
        assert!(took >= 8 * HOUR, "{took:?}");
        assert_eq!(files.len(), 2);
    }

    #[tokio::test(start_paused = true)]
    async fn a_render_whose_progress_stands_still_is_stopped() {
        let stuck_after_an_hour = |t: Duration| (RenderState::Running, t.min(HOUR).div_duration_f64(2 * HOUR));
        let (outcome, took, files) = paced("film-stuck", stuck_after_an_hour).await;

        assert_eq!(outcome.expect_err("stopped").to_string(), STALLED);
        assert!((HOUR + 30 * MINUTE..HOUR + 31 * MINUTE).contains(&took), "{took:?}");
        assert_eq!(files, [] as [String; 0]);
    }

    #[tokio::test(start_paused = true)]
    async fn a_render_that_advances_for_ever_is_stopped_at_the_ceiling() {
        // Looked at directly: two days of wait calls would be most of a million timer ticks.
        let mut watchdog = Watchdog::new();
        let mut render = Render {
            id: "r1".into(),
            version: "v7".into(),
            state: RenderState::Running,
            progress: 0.0,
            error: None,
            settings: None,
        };
        let started = Instant::now();
        let mut stopped = None;
        while stopped.is_none() && started.elapsed() < 100 * HOUR {
            tokio::time::advance(20 * MINUTE).await;
            render.progress += 0.001;
            stopped = watchdog.look(&render).err();
        }

        let stopped = stopped.expect("stopped").to_string();
        assert_eq!(stopped, "the render did not finish within 48 hours");
        assert_eq!(started.elapsed(), 48 * HOUR);
    }

    #[tokio::test(start_paused = true)]
    async fn waiting_in_the_engines_queue_is_not_a_stall() {
        let queued_for_six_hours = |t: Duration| match t {
            t if t < 6 * HOUR => (RenderState::Queued, 0.0),
            t if t < 7 * HOUR => (RenderState::Running, t.saturating_sub(6 * HOUR).div_duration_f64(HOUR)),
            _ => (RenderState::Done, 1.0),
        };
        let (outcome, _, _) = paced("film-queued", queued_for_six_hours).await;

        outcome.expect("exported");
    }

    #[tokio::test(start_paused = true)]
    async fn going_back_to_the_queue_does_not_restart_the_stall_window() {
        // Ten minutes running, ten queued, over and over, never past the same point.
        let flapping = |t: Duration| {
            let running = (t.as_secs() / 600).is_multiple_of(2);
            if running { (RenderState::Running, 0.4) } else { (RenderState::Queued, 0.0) }
        };
        let (outcome, took, _) = paced("film-flapping", flapping).await;

        assert_eq!(outcome.expect_err("stopped").to_string(), STALLED);
        assert!(took < 2 * HOUR, "{took:?}");
    }

    fn of_mix(dir: &Path, mix: &str) -> FilmInputs {
        FilmInputs { mix: Some(mix.into()), ..inputs(dir, false) }
    }

    #[tokio::test]
    async fn a_finished_film_carries_the_engines_report_read_before_the_render_is_released() {
        let dir = Scratch::new("film-report");
        let engine = FakeEngine::new();
        let report = json!({"state": "ready", "renderId": "r1", "matches": {"integratedLufs": false}});
        *engine.reports.lock().expect("lock") = vec![json!({"state": "measuring", "renderId": "r1"}), report.clone()];

        let done = run_film(&engine, &FakeLibrary::new(Ok(None)), &inputs(dir.path(), false), &Control::default())
            .await
            .expect("exported");

        assert_eq!(done.report, Some(report));
        assert_eq!(engine.log(), ["report", "report", "release"]);
    }

    #[tokio::test]
    async fn a_report_the_engine_cannot_make_keeps_the_film_and_says_why() {
        let dir = Scratch::new("film-no-report");
        let engine = FakeEngine::new();
        engine.reports.lock().expect("lock").clear();

        let done = run_film(&engine, &FakeLibrary::new(Ok(None)), &inputs(dir.path(), false), &Control::default())
            .await
            .expect("exported");

        assert!(dir.path().join("films").join(&done.film).exists());
        let report = done.report.expect("a report");
        assert_eq!(report["state"], "unavailable");
        assert_eq!(report["problem"], "the engine did not do it: no report");
        assert_eq!(engine.released(), ["r1"]);
    }

    #[tokio::test(start_paused = true)]
    async fn a_report_that_never_finishes_is_given_up_on() {
        let dir = Scratch::new("film-slow-report");
        let engine = FakeEngine::new();
        *engine.reports.lock().expect("lock") = vec![json!({"state": "measuring"})];
        let started = Instant::now();

        let done = run_film(&engine, &FakeLibrary::new(Ok(None)), &inputs(dir.path(), false), &Control::default())
            .await
            .expect("exported");

        assert_eq!(done.report.expect("a report")["state"], "measuring");
        assert!((REPORT_LIMIT..REPORT_LIMIT + MINUTE).contains(&started.elapsed()), "{:?}", started.elapsed());
    }

    #[tokio::test]
    async fn a_mix_names_its_film_and_is_asked_of_the_engine() {
        let dir = Scratch::new("film-mix");
        let engine = FakeEngine::shaped(TALL, TALL);

        let done = run_film(&engine, &FakeLibrary::new(Ok(None)), &of_mix(dir.path(), "9:16"), &Control::default())
            .await
            .expect("exported");

        assert_eq!(done.film, format!("Lake trip - 9 16 {}.mp4", today()));
        assert_eq!(done.mix.as_deref(), Some("9:16"));
        assert_eq!(engine.render_mix().as_deref(), Some("9:16"));
    }

    #[tokio::test]
    async fn the_main_mix_keeps_the_plain_name() {
        let dir = Scratch::new("film-main");

        let done =
            run_film(&FakeEngine::new(), &FakeLibrary::new(Ok(None)), &of_mix(dir.path(), "main"), &Control::default())
                .await
                .expect("exported");

        assert_eq!(done.film, format!("Lake trip {}.mp4", today()));
    }

    #[tokio::test]
    async fn a_mix_drawn_in_another_shape_than_its_own_is_refused_and_leaves_nothing() {
        let dir = Scratch::new("film-wrong-shape");
        // The engine drew with the open mix's settings.
        let engine = FakeEngine::shaped(WIDE, TALL);

        let error = run_film(&engine, &FakeLibrary::new(Ok(None)), &of_mix(dir.path(), "9:16"), &Control::default())
            .await
            .expect_err("refused");

        assert!(error.to_string().contains("Open 9:16 in the editor"), "{error}");
        assert_eq!(engine.released(), ["r1"]);
        assert_eq!(names(&dir.path().join("films")), [] as [String; 0]);
    }

    /// Cancels the job when the film is reported written, and keeps what was reported.
    #[derive(Default)]
    struct CancelOncePublished(Control, std::sync::Mutex<Vec<String>>);

    impl JobControl for CancelOncePublished {
        fn progress(&self, _: f64) {}

        fn cancelled(&self) -> bool {
            self.0.cancelled()
        }

        fn published(&self, result: &FilmResult) {
            self.1.lock().expect("lock").push(result.film.clone());
            self.0.cancel();
        }
    }

    #[tokio::test]
    async fn a_cancel_while_the_report_is_read_keeps_the_film_and_names_it() {
        let dir = Scratch::new("film-cancel-report");
        let engine = FakeEngine::new();
        let control = CancelOncePublished::default();

        let error = run_film(&engine, &FakeLibrary::new(Ok(None)), &inputs(dir.path(), true), &control)
            .await
            .expect_err("cancelled");

        assert!(matches!(error, ExportError::Cancelled));
        let named = control.1.lock().expect("lock").clone();
        assert_eq!(named, [format!("Lake trip {}.mp4", today())]);
        assert!(dir.path().join("films").join(&named[0]).exists());
        assert_eq!(engine.released(), ["r1"]);
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn a_link_into_a_media_folder_is_seen_through() {
        let dir = Scratch::new("film-link");
        std::fs::create_dir_all(dir.path().join("media/inside")).expect("media");
        std::os::unix::fs::symlink(dir.path().join("media/inside"), dir.path().join("linked")).expect("link");
        let mut bad = inputs(dir.path(), false);
        bad.films_dir = dir.path().join("linked/films");
        let error = run_film(&FakeEngine::new(), &FakeLibrary::new(Ok(None)), &bad, &Control::default())
            .await
            .expect_err("refused");
        assert!(matches!(error, ExportError::NotConfigured(_)));
    }
}
