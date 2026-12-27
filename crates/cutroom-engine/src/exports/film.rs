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
/// The engine's progress once every section is drawn (its own ceiling, less float rounding). It then reports nothing
/// until the film is written, while it finishes the sound mix and joins the sections.
const ASSEMBLING: f64 = 0.9699;
/// The stall window for that silent last step, which grows with the film's length and the disk's speed.
pub(super) const ASSEMBLY_STALL: Duration = Duration::from_secs(2 * 60 * 60);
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
        let window = if self.furthest >= ASSEMBLING { ASSEMBLY_STALL } else { RENDER_STALL };
        if self.stalled >= window {
            return Err(ExportError::Stalled(window));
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

/// Refuses a render drawn with other settings than the mix's own, so a film never carries a mix's name in another
/// shape: the mix may have been set anew between reading its settings and asking for the render.
fn check_shape(inputs: &FilmInputs, expected: Option<Shape>, render: &Render) -> Result<(), ExportError> {
    match (&inputs.mix, expected) {
        (Some(mix), Some(expected)) if render.settings != Some(expected) => Err(ExportError::Invalid(format!(
            "the engine drew this film with other settings than {mix} has. Export it again"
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
mod tests;
