//! Generation (`cutroom-gen`): the provider from the settings, takes in the store, and jobs on the job runner.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use cutroom_core::{JobFailure, JobKind, PageRequest, Store};
use cutroom_gen::engine::{EngineConnection, HttpEngine};
use cutroom_gen::error::GenError;
use cutroom_gen::hearth::{HearthConfig, HearthProvider};
use cutroom_gen::jobs::{GenJob, JobControl};
use cutroom_gen::provider::GenerationProvider;
use cutroom_gen::routes::GenState;
use cutroom_gen::takes::{NewTake, Take, TakePage, TakesStore};
use serde_json::Value;
use uuid::Uuid;

use crate::state::AppState;

/// One generation at a time per kind (the GPU behind Hearth is shared), each up to two hours.
pub fn register(jobs: &cutroom_core::Jobs) {
    for name in GenJob::KINDS {
        jobs.register(JobKind { name, concurrency: 1, timeout: Duration::from_secs(2 * 60 * 60) });
    }
}

/// The engine client generation uses, following the engine's current address and token.
///
/// # Errors
/// When the HTTP client cannot be built.
pub fn engine(engine: cutroom_engine::EngineHandle) -> Result<HttpEngine, GenError> {
    HttpEngine::new(Arc::new(move || {
        engine
            .ready()
            .map(|ready| EngineConnection { base_url: ready.base_url(), token: ready.editor_token.expose().to_owned() })
    }))
}

/// The takes table of cutroom's store.
#[derive(Clone, Debug)]
pub struct StoreTakes(pub Store);

fn take(take: cutroom_core::store::takes::Take) -> Take {
    Take {
        id: take.id,
        project: take.project,
        clip: take.clip,
        media_id: take.media_id,
        job: take.job,
        provider: take.provider,
        model: take.model,
        prompt: take.prompt,
        used_at: take.used_at,
        created_at: take.created_at,
    }
}

fn store_error(error: cutroom_core::Error) -> GenError {
    match error {
        cutroom_core::Error::NotFound(what) => GenError::NotFound(format!("No such {what}.")),
        cutroom_core::Error::Invalid(message) => GenError::Invalid(message),
        other => GenError::Store(other.to_string()),
    }
}

impl TakesStore for StoreTakes {
    async fn insert(&self, new: NewTake) -> Result<Take, GenError> {
        let new = cutroom_core::store::takes::NewTake {
            project: new.project,
            clip: new.clip,
            media_id: new.media_id,
            job: new.job,
            provider: new.provider,
            model: new.model,
            prompt: new.prompt,
        };
        self.0.insert_take(new).await.map(take).map_err(store_error)
    }

    async fn take(&self, id: Uuid) -> Result<Take, GenError> {
        self.0.take(id).await.map(take).map_err(store_error)
    }

    async fn mark_used(&self, id: Uuid) -> Result<Take, GenError> {
        self.0.mark_take_used(id).await.map(take).map_err(store_error)
    }

    async fn list(
        &self,
        project: String,
        clip: String,
        cursor: Option<String>,
        limit: u32,
    ) -> Result<TakePage, GenError> {
        let page = PageRequest::new(cursor, Some(limit)).map_err(store_error)?;
        let page = self.0.list_takes(project, Some(clip), page).await.map_err(store_error)?;
        Ok(TakePage { items: page.items.into_iter().map(take).collect(), next_cursor: page.next_cursor })
    }

    async fn in_use(&self, project: String, clip: String, shown: Option<String>) -> Result<Option<Uuid>, GenError> {
        self.0.take_in_use(project, clip, shown).await.map_err(store_error)
    }
}

impl GenState for AppState {
    type Takes = StoreTakes;

    fn provider(&self) -> Option<Arc<dyn GenerationProvider>> {
        let settings = self.settings.get();
        let url = settings.hearth_url?;
        let key = settings.hearth_key.map(|k| k.expose().to_owned()).unwrap_or_default();
        match HearthProvider::new(HearthConfig::new(url, key)) {
            Ok(provider) => Some(Arc::new(provider)),
            Err(error) => {
                tracing::warn!(%error, "the generation client could not start");
                None
            }
        }
    }

    fn engine(&self) -> HttpEngine {
        self.gen_engine.clone()
    }

    fn previews(&self) -> cutroom_gen::library::preview::Previews {
        self.sound_previews.clone()
    }

    fn takes(&self) -> StoreTakes {
        StoreTakes(self.store.clone())
    }

    fn data_dir(&self) -> PathBuf {
        self.config.data_dir.clone()
    }

    async fn submit(&self, job: GenJob) -> Result<Value, GenError> {
        let deps = self.deps()?;
        let input = serde_json::to_value(&job).map_err(|e| GenError::Invalid(e.to_string()))?;
        let project = Some(job.project_id.clone());
        let submitted = self
            .jobs
            .submit(job.kind(), project, input, move |ctx| async move {
                let progress = ctx.progress.clone();
                let control = JobControl {
                    job_id: Some(ctx.id),
                    progress: Box::new(move |fraction, step| progress.set(fraction, Some(step.to_owned()))),
                    cancel: ctx.cancel.clone(),
                };
                let output = cutroom_gen::jobs::run(&job, &deps, &control).await.map_err(JobFailure::from)?;
                serde_json::to_value(output).map_err(JobFailure::from)
            })
            .await;
        match submitted {
            Ok(job) => serde_json::to_value(job).map_err(|e| GenError::Store(e.to_string())),
            Err(cutroom_core::Error::Busy(_)) => Err(GenError::Busy { retry_after_s: 30 }),
            Err(other) => Err(store_error(other)),
        }
    }
}
