//! Test doubles of the engine, the library and a job, and a scratch folder.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

use serde_json::{Value, json};
use tokio::time::Instant;

use super::{
    CutInfo, CutSource, ExportEngine, ExportError, FilmLibrary, HandoffBundle, JobControl, Render, RenderSpec,
    RenderState, Shape,
};

pub(super) const WIDE: Shape = Shape { width: 1920, height: 1080, fps: 30.0 };
pub(super) const TALL: Shape = Shape { width: 1080, height: 1920, fps: 30.0 };

/// A folder under the system temp directory, removed when dropped.
pub(super) struct Scratch(PathBuf);

impl Scratch {
    pub(super) fn new(name: &str) -> Self {
        let path = std::env::temp_dir().join(format!("cutroom-{name}-{}", std::process::id()));
        if path.exists() {
            std::fs::remove_dir_all(&path).expect("clear scratch");
        }
        std::fs::create_dir_all(&path).expect("create scratch");
        Self(path)
    }

    pub(super) fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// What a paced render reports, by the time since it was asked for.
pub(super) type Pace = fn(Duration) -> (RenderState, f64);

#[derive(Default)]
struct Calls {
    released: Vec<String>,
    staging_released: Vec<String>,
    handoff_folder: Option<String>,
    handoff_mix: Option<String>,
    render_mix: Option<String>,
    /// What happened, in order.
    log: Vec<&'static str>,
}

pub(super) struct FakeEngine {
    failure: Option<String>,
    pace: Option<Pace>,
    asked: OnceLock<Instant>,
    calls: Mutex<Calls>,
    /// The picture each render is said to be drawn with, and each mix is set to.
    pub(super) drawn: Shape,
    pub(super) mix_shape: Shape,
    /// The reports to answer with, the last one again and again; empty refuses.
    pub(super) reports: Mutex<Vec<Value>>,
    pub(super) bundle: HandoffBundle,
}

impl FakeEngine {
    pub(super) fn new() -> Self {
        Self {
            failure: None,
            pace: None,
            asked: OnceLock::new(),
            calls: Mutex::default(),
            drawn: WIDE,
            mix_shape: WIDE,
            reports: Mutex::new(vec![json!({"state": "ready", "renderId": "r1", "matches": {"size": true}})]),
            bundle: HandoffBundle { files: Vec::new(), staging: None, processed_audio: None },
        }
    }

    /// An engine that draws at `drawn` while the mix is set to `mix_shape`.
    pub(super) fn shaped(drawn: Shape, mix_shape: Shape) -> Self {
        Self { drawn, mix_shape, ..Self::new() }
    }

    pub(super) fn failing(why: &str) -> Self {
        Self { failure: Some(why.into()), ..Self::new() }
    }

    /// Each wait call holds on as long as asked, then answers what `pace` says.
    pub(super) fn paced(pace: Pace) -> Self {
        Self { pace: Some(pace), ..Self::new() }
    }

    pub(super) fn released(&self) -> Vec<String> {
        self.calls.lock().expect("lock").released.clone()
    }

    pub(super) fn staging_released(&self) -> Vec<String> {
        self.calls.lock().expect("lock").staging_released.clone()
    }

    pub(super) fn handoff_folder(&self) -> Option<String> {
        self.calls.lock().expect("lock").handoff_folder.clone()
    }

    pub(super) fn handoff_mix(&self) -> Option<String> {
        self.calls.lock().expect("lock").handoff_mix.clone()
    }

    pub(super) fn render_mix(&self) -> Option<String> {
        self.calls.lock().expect("lock").render_mix.clone()
    }

    pub(super) fn log(&self) -> Vec<&'static str> {
        self.calls.lock().expect("lock").log.clone()
    }

    fn render(&self, state: RenderState) -> Render {
        Render {
            id: "r1".into(),
            version: "v7".into(),
            state,
            progress: 0.5,
            error: self.failure.clone(),
            settings: Some(self.drawn),
        }
    }
}

#[expect(clippy::unused_async_trait_impl, reason = "a test double keeps the trait's async form")]
impl ExportEngine for FakeEngine {
    async fn cut(&self, _: &str, _: &str) -> Result<CutInfo, ExportError> {
        Ok(CutInfo {
            project_name: "Lake: trip".into(),
            sources: vec![CutSource { media_id: "m1".into(), name: "IMG_1.MOV".into() }],
        })
    }

    async fn mix_shape(&self, _: &str, _: &str) -> Result<Shape, ExportError> {
        Ok(self.mix_shape)
    }

    async fn export_report(&self, _: &str, _: &str, _: Duration) -> Result<Value, ExportError> {
        self.calls.lock().expect("lock").log.push("report");
        let mut reports = self.reports.lock().expect("lock");
        match reports.len() {
            0 => Err(ExportError::Engine("no report".into())),
            1 => Ok(reports[0].clone()),
            _ => Ok(reports.remove(0)),
        }
    }

    async fn request_render(&self, _: &str, spec: &RenderSpec) -> Result<Render, ExportError> {
        self.calls.lock().expect("lock").render_mix.clone_from(&spec.mix);
        self.asked.get_or_init(Instant::now);
        Ok(Render { progress: 0.0, ..self.render(RenderState::Queued) })
    }

    async fn wait_render(&self, _: &str, wait: Duration) -> Result<Render, ExportError> {
        if let Some(pace) = self.pace {
            tokio::time::sleep(wait).await;
            let (state, progress) = pace(self.asked.get_or_init(Instant::now).elapsed());
            return Ok(Render { progress, ..self.render(state) });
        }
        Ok(self.render(if self.failure.is_some() { RenderState::Failed } else { RenderState::Done }))
    }

    async fn release_render(&self, render_id: &str, _: &str) -> Result<(), ExportError> {
        let mut calls = self.calls.lock().expect("lock");
        calls.log.push("release");
        calls.released.push(render_id.into());
        Ok(())
    }

    async fn download_render(&self, _: &str, dest: &Path) -> Result<(), ExportError> {
        std::fs::write(dest, b"movie").map_err(ExportError::io("write"))
    }

    async fn handoff(
        &self,
        _: &str,
        _: &str,
        branch: Option<&str>,
        folder: &str,
        _: bool,
    ) -> Result<HandoffBundle, ExportError> {
        let mut calls = self.calls.lock().expect("lock");
        calls.handoff_folder = Some(folder.into());
        calls.handoff_mix = branch.map(Into::into);
        Ok(self.bundle.clone())
    }

    async fn release_handoff(&self, staging: &str) -> Result<(), ExportError> {
        let mut calls = self.calls.lock().expect("lock");
        calls.staging_released.push(staging.into());
        Ok(())
    }
}

pub(super) struct FakeLibrary {
    answer: Result<Option<String>, String>,
    films: Mutex<Vec<PathBuf>>,
}

impl FakeLibrary {
    pub(super) fn new(answer: Result<Option<String>, String>) -> Self {
        Self { answer, films: Mutex::default() }
    }

    pub(super) fn films(&self) -> Vec<PathBuf> {
        self.films.lock().expect("lock").clone()
    }
}

#[expect(clippy::unused_async_trait_impl, reason = "a test double keeps the trait's async form")]
impl FilmLibrary for FakeLibrary {
    async fn ingest_film(&self, film: &Path, _: &str) -> Result<Option<String>, String> {
        self.films.lock().expect("lock").push(film.into());
        self.answer.clone()
    }
}

#[derive(Default)]
pub(super) struct Control {
    cancelled: AtomicBool,
    progress: Mutex<f64>,
}

impl Control {
    pub(super) fn cancel(&self) {
        self.cancelled.store(true, Ordering::SeqCst);
    }

    pub(super) fn last_progress(&self) -> f64 {
        *self.progress.lock().expect("lock")
    }
}

impl JobControl for Control {
    fn progress(&self, fraction: f64) {
        *self.progress.lock().expect("lock") = fraction;
    }

    fn cancelled(&self) -> bool {
        self.cancelled.load(Ordering::SeqCst)
    }
}
