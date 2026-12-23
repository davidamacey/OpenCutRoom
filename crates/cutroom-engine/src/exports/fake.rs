//! Test doubles of the engine, the library and a job, and a scratch folder.

use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use super::{
    CutInfo, CutSource, ExportEngine, ExportError, FilmLibrary, HandoffBundle, JobControl, Render, RenderSpec,
    RenderState,
};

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

#[derive(Default)]
struct Calls {
    released: Vec<String>,
    staging_released: Vec<String>,
    handoff_folder: Option<String>,
    handoff_mix: Option<String>,
}

pub(super) struct FakeEngine {
    failure: Option<String>,
    calls: Mutex<Calls>,
    pub(super) bundle: HandoffBundle,
}

impl FakeEngine {
    pub(super) fn new() -> Self {
        Self {
            failure: None,
            calls: Mutex::default(),
            bundle: HandoffBundle { files: Vec::new(), staging: None, processed_audio: None },
        }
    }

    pub(super) fn failing(why: &str) -> Self {
        Self { failure: Some(why.into()), ..Self::new() }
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

    fn render(&self, state: RenderState) -> Render {
        Render { id: "r1".into(), version: "v7".into(), state, progress: 0.5, error: self.failure.clone() }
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

    async fn request_render(&self, _: &str, _: &RenderSpec) -> Result<Render, ExportError> {
        Ok(self.render(RenderState::Queued))
    }

    async fn wait_render(&self, _: &str, _: Duration) -> Result<Render, ExportError> {
        Ok(self.render(if self.failure.is_some() { RenderState::Failed } else { RenderState::Done }))
    }

    async fn release_render(&self, render_id: &str, _: &str) -> Result<(), ExportError> {
        let mut calls = self.calls.lock().expect("lock");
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
