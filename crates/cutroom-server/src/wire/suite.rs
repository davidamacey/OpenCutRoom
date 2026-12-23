//! The suite (`cutroom-suite`): `OpenProcessor` from the settings, pulls on the job runner, and the record of where
//! each pulled item went.

use std::collections::HashSet;
use std::path::Path;
use std::time::Duration;

use cutroom_core::store::suite_links::SuiteLink as StoredLink;
use cutroom_core::{JobFailure, JobKind};
use cutroom_engine::EngineClient;
use cutroom_suite::{
    OpClient, OpConfig, PullContext, PullEngine, PullJob, PullResult, SuiteError, SuiteLink, SuiteState,
};
use reqwest::Method;
use serde_json::{Value, json};

use crate::state::AppState;

/// The job kind of a pull.
pub const PULL_KIND: &str = "op_pull";
/// The service name links are recorded under.
const SERVICE: &str = "openprocessor";
/// Most records one lookup returns.
const LINKS_MAX: u32 = 50;
/// Timeout of an engine call a pull makes (an import copies nothing: the file is already on this computer).
const ENGINE_CALL: Duration = Duration::from_secs(120);

/// One pull at a time (it copies originals), each up to two hours.
pub fn register(jobs: &cutroom_core::Jobs) {
    jobs.register(JobKind { name: PULL_KIND, concurrency: 1, timeout: Duration::from_secs(2 * 60 * 60) });
}

/// The engine calls a pull makes, over the server's engine client.
pub struct PullClient<'a>(pub &'a EngineClient);

#[expect(clippy::needless_pass_by_value, reason = "the shape `map_err` takes")]
fn engine_error(error: cutroom_engine::ClientError) -> SuiteError {
    SuiteError::Engine(error.to_string())
}

impl PullEngine for PullClient<'_> {
    async fn import_media(
        &self,
        project: &str,
        path: &Path,
        name: &str,
        import_id: &str,
    ) -> Result<String, SuiteError> {
        let body = json!({ "path": path.to_string_lossy(), "name": name, "importId": import_id });
        let answer: Value = self
            .0
            .call(Method::POST, &format!("/projects/{project}/media/import"), Some(&body), ENGINE_CALL)
            .await
            .map_err(engine_error)?;
        answer["media"]["id"]
            .as_str()
            .map(str::to_owned)
            .ok_or_else(|| SuiteError::Engine("the engine's import answer named no media".into()))
    }

    async fn timeline(&self, project: &str) -> Result<Value, SuiteError> {
        let path = format!("/projects/{project}?view=workspace");
        let mut answer: Value = self.0.call(Method::GET, &path, None, ENGINE_CALL).await.map_err(engine_error)?;
        Ok(answer["timeline"].take())
    }

    async fn propose_change(&self, project: &str, body: &Value) -> Result<(), SuiteError> {
        let path = format!("/projects/{project}/changes");
        let _: Value = self.0.call(Method::POST, &path, Some(body), ENGINE_CALL).await.map_err(engine_error)?;
        Ok(())
    }
}

/// The `OpenProcessor` client for these settings.
fn op_client(settings: &cutroom_core::Settings) -> Result<OpClient, SuiteError> {
    let base_url = settings.openprocessor_url.clone().ok_or(SuiteError::NotConfigured)?;
    let api_key = settings.openprocessor_key.as_ref().map(|k| k.expose().to_owned());
    OpClient::new(&OpConfig { base_url, api_key })
}

/// Records where each pulled item went, so the library view can say "already in project X".
async fn record(state: &AppState, project: &str, result: &PullResult) {
    let links = result
        .items
        .iter()
        .map(|item| StoredLink {
            project: project.to_owned(),
            media_id: item.media_id.clone(),
            service: SERVICE.to_owned(),
            remote_id: item.source.image_id.clone(),
            op_project: Some(result.op_project.clone()),
            created_at: 0,
        })
        .collect();
    if let Err(error) = state.store.upsert_suite_links(links).await {
        tracing::warn!(%error, "could not record the pulled items");
    }
}

async fn run(state: AppState, job: PullJob, ctx: cutroom_core::JobContext) -> Result<Value, JobFailure> {
    let client = op_client(&state.settings.get()).map_err(JobFailure::from)?;
    let imports = state.config.data_dir.join("imports");
    let progress = ctx.progress.clone();
    let report = move |p: cutroom_suite::Progress| {
        #[expect(clippy::cast_precision_loss, reason = "item counts are far below 2^52")]
        let fraction = if p.total == 0 { 0.0 } else { p.done as f64 / p.total as f64 };
        progress.set(fraction, p.current);
    };
    let cancel = ctx.cancel.clone();
    let cancelled = move || cancel.is_cancelled();
    let engine = PullClient(&state.engine_client);
    let pull = PullContext {
        client: &client,
        engine: &engine,
        imports: &imports,
        project: &job.project_id,
        progress: &report,
        cancelled: &cancelled,
    };
    let result = cutroom_suite::run_pull(pull, &job.request).await.map_err(JobFailure::from)?;
    record(&state, &job.project_id, &result).await;
    serde_json::to_value(&result).map_err(JobFailure::from)
}

/// The engine's project ids now, or `None` when the engine does not answer.
async fn engine_projects(client: &EngineClient) -> Option<HashSet<String>> {
    let answer: Value = client.call(Method::GET, "/projects", None, Duration::from_secs(20)).await.ok()?;
    let ids = answer["projects"].as_array()?.iter().filter_map(|p| p["id"].as_str().map(str::to_owned)).collect();
    Some(ids)
}

impl SuiteState for AppState {
    fn op_client(&self) -> impl Future<Output = Result<OpClient, SuiteError>> + Send {
        std::future::ready(op_client(&self.settings.get()))
    }

    async fn submit_pull(&self, job: PullJob) -> Result<Value, SuiteError> {
        let input = serde_json::to_value(&job).map_err(|e| SuiteError::Internal(e.to_string()))?;
        let state = self.clone();
        let project = Some(job.project_id.clone());
        let queued = self.jobs.submit(PULL_KIND, project, input, move |ctx| run(state, job, ctx)).await;
        match queued {
            Ok(job) => serde_json::to_value(job).map_err(|e| SuiteError::Internal(e.to_string())),
            Err(cutroom_core::Error::Busy(why)) => {
                Err(SuiteError::Internal(format!("Busy: {why}. Try again shortly.")))
            }
            Err(other) => Err(SuiteError::Internal(other.to_string())),
        }
    }

    async fn pull_links(&self, image_id: &str) -> Result<Vec<SuiteLink>, SuiteError> {
        let links = self
            .store
            .suite_links_of(SERVICE.to_owned(), image_id.to_owned(), LINKS_MAX)
            .await
            .map_err(|e| SuiteError::Internal(e.to_string()))?;
        // A link to a project the engine no longer has says nothing; if the engine is down, keep them all.
        let live = engine_projects(&self.engine_client).await;
        Ok(links
            .into_iter()
            .filter(|link| live.as_ref().is_none_or(|ids| ids.contains(&link.project)))
            .map(|link| SuiteLink {
                project_id: link.project,
                media_id: link.media_id,
                op_project: link.op_project.unwrap_or_default(),
                image_id: link.remote_id,
            })
            .collect())
    }
}
