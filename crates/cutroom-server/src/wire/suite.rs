//! The suite (`cutroom-suite`): `OpenProcessor` from the settings, pulls and the reading of media facts on the job runner,
//! and the record of where each pulled item went.

use std::collections::HashSet;
use std::path::Path;
use std::time::Duration;

use cutroom_core::store::suite_links::{LibraryFacts, SuiteLink as StoredLink};
use cutroom_core::{JobContext, JobFailure, JobKind, JobState, Jobs, Partial, Store, now_ms};
use cutroom_engine::{ClientError, EngineClient};
use cutroom_suite::facts::LIBRARY_SERVICE as SERVICE;
use cutroom_suite::privacy::ItemDetail;
use cutroom_suite::{
    EngineReads, FactsContext, OpClient, OpConfig, PullContext, PullEngine, PullJob, PullResult, SuiteError, SuiteLink,
    SuiteState, Tools,
};
use reqwest::Method;
use serde_json::{Value, json};

use crate::state::AppState;

/// Timeout of copying a file from the engine.
const ENGINE_FILE: Duration = Duration::from_secs(30 * 60);
/// The job kind of a pull.
pub const PULL_KIND: &str = cutroom_tools::PULL_JOB_KIND;
/// The job kind that reads what is known about a project's media.
const FACTS_KIND: &str = "media_facts";
/// How long after a failed reading of facts the next one may start.
const FACTS_RETRY_MS: i64 = 5 * 60 * 1000;
/// Most records one lookup returns.
const LINKS_MAX: u32 = 50;
/// Timeout of an engine call a pull makes (an import copies nothing: the file is already on this computer).
const ENGINE_CALL: Duration = Duration::from_secs(120);

/// One pull at a time (it copies originals), each up to two hours; one reading of facts at a time beside it.
pub fn register(jobs: &Jobs) {
    jobs.register(JobKind { name: FACTS_KIND, concurrency: 1, timeout: Duration::from_secs(2 * 60 * 60) });
    jobs.register(JobKind { name: PULL_KIND, concurrency: 1, timeout: Duration::from_secs(2 * 60 * 60) });
}

/// What a pull asks of the server: the engine, over the server's client, and the record of what it imported.
pub(super) struct PullClient<'a> {
    pub(super) engine: &'a EngineClient,
    pub(super) store: &'a Store,
    pub(super) partial: &'a Partial,
}

#[expect(clippy::needless_pass_by_value, reason = "the shape `map_err` takes")]
fn engine_error(error: ClientError) -> SuiteError {
    SuiteError::Engine(error.to_string())
}

/// The same for a read, where "not found" is about what the caller asked for.
fn read_error(error: ClientError) -> SuiteError {
    match error {
        ClientError::Status { status: 404, message, .. } => SuiteError::NotFound(message),
        other => engine_error(other),
    }
}

/// What a pull already knows of an item. The library is asked for the rest when the facts are first read.
fn pulled_facts(item: &ItemDetail) -> LibraryFacts {
    LibraryFacts {
        file_name: Some(item.file_name.clone()),
        caption: item.caption.clone(),
        place: item.place.clone(),
        taken_local: item.taken_local.clone(),
        ..LibraryFacts::default()
    }
}

impl PullClient<'_> {
    /// Makes `result` what the job answers if it is stopped now.
    fn keep(&self, result: &PullResult) {
        match serde_json::to_value(result) {
            Ok(value) => self.partial.set(value),
            Err(error) => tracing::warn!(%error, "could not keep what a pull has done so far"),
        }
    }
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
            .engine
            .call(Method::POST, &format!("/projects/{project}/media/import"), Some(&body), ENGINE_CALL)
            .await
            .map_err(engine_error)?;
        answer["media"]["id"]
            .as_str()
            .map(str::to_owned)
            .ok_or_else(|| SuiteError::Engine("the engine's import answer named no media".into()))
    }

    /// Links the item, so the library view can say "already in project X", and keeps the result so far.
    async fn imported(&self, project: &str, result: &PullResult) {
        let Some(item) = result.items.last() else { return };
        let link = StoredLink {
            project: project.to_owned(),
            media_id: item.media_id.clone(),
            service: SERVICE.to_owned(),
            remote_id: item.source.image_id.clone(),
            op_project: Some(result.op_project.clone()),
            created_at: 0,
        };
        let facts = (project.to_owned(), SERVICE.to_owned(), item.source.image_id.clone(), pulled_facts(&item.source));
        if let Err(error) = self.store.upsert_suite_links(vec![link]).await {
            tracing::warn!(%error, "could not record a pulled item");
        } else if let Err(error) = self.store.set_library_facts(facts.0, facts.1, facts.2, facts.3).await {
            tracing::warn!(%error, "could not record what is known of a pulled item");
        }
        self.keep(result);
    }

    async fn describe_media(&self, project: &str, media_id: &str, facts: &str) -> Result<(), SuiteError> {
        let path = format!("/projects/{project}/media/{media_id}/facts");
        let body = json!({ "facts": facts });
        let written = self.engine.call::<Value>(Method::PUT, &path, Some(&body), ENGINE_CALL).await;
        written.map(drop).map_err(engine_error)
    }

    async fn timeline(&self, project: &str) -> Result<Value, SuiteError> {
        let path = format!("/projects/{project}?view=workspace");
        let mut answer: Value = self.engine.call(Method::GET, &path, None, ENGINE_CALL).await.map_err(engine_error)?;
        Ok(answer["timeline"].take())
    }

    async fn propose_change(&self, project: &str, body: &Value) -> Result<(), SuiteError> {
        let path = format!("/projects/{project}/changes");
        let _: Value = self.engine.call(Method::POST, &path, Some(body), ENGINE_CALL).await.map_err(engine_error)?;
        Ok(())
    }
}

/// The `OpenProcessor` client for these settings.
pub(super) fn op_client(settings: &cutroom_core::Settings) -> Result<OpClient, SuiteError> {
    let base_url = settings.openprocessor_url.clone().ok_or(SuiteError::NotConfigured)?;
    let api_key = settings.openprocessor_key.as_ref().map(|k| k.expose().to_owned());
    OpClient::new(&OpConfig { base_url, api_key })
}

async fn run(state: AppState, job: PullJob, ctx: JobContext) -> Result<Value, JobFailure> {
    let client = op_client(&state.settings.get()).map_err(JobFailure::from)?;
    let imports = state.config.data_dir.join("imports");
    let engine = PullClient { engine: &state.engine_client, store: &state.store, partial: &ctx.partial };
    let pulled = pull(&client, &engine, &imports, &job, &ctx).await?;
    // Asks the library for the rest and tells the engine, before the first request about the new files.
    if let Err(error) = state.start_facts(&job.project_id).await {
        tracing::warn!(%error, "could not start reading what is known of the pulled files");
    }
    Ok(pulled)
}

async fn pull(
    client: &OpClient,
    engine: &PullClient<'_>,
    imports: &Path,
    job: &PullJob,
    ctx: &JobContext,
) -> Result<Value, JobFailure> {
    let progress = ctx.progress.clone();
    let report = move |p: cutroom_suite::Progress| {
        #[expect(clippy::cast_precision_loss, reason = "item counts are far below 2^52")]
        let fraction = if p.total == 0 { 0.0 } else { p.done as f64 / p.total as f64 };
        progress.set(fraction, p.current);
    };
    let cancel = ctx.cancel.clone();
    let cancelled = move || cancel.is_cancelled();
    let pull =
        PullContext { client, engine, imports, project: &job.project_id, progress: &report, cancelled: &cancelled };
    let result = cutroom_suite::run_pull(pull, &job.request).await.map_err(JobFailure::from)?;
    engine.keep(&result);
    serde_json::to_value(&result).map_err(JobFailure::from)
}

async fn read_facts(state: AppState, project: String, ctx: JobContext) -> Result<Value, JobFailure> {
    // Without a library, the videos are still measured.
    let client = op_client(&state.settings.get()).ok();
    let imports = state.config.data_dir.join("imports");
    let progress = ctx.progress.clone();
    let report = move |fraction: f64, item: Option<String>| progress.set(fraction, item);
    let tools = Tools { engine: &state, ffmpeg: &state.config.ffmpeg, imports: &imports, cancel: &ctx.cancel };
    let reading =
        FactsContext { client: client.as_ref(), tools, store: &state.store, project: &project, progress: &report };
    let result = cutroom_suite::run_facts(reading).await.map_err(JobFailure::from)?;
    serde_json::to_value(&result).map_err(JobFailure::from)
}

/// The project's last reading of facts: whether it is still going (then the job), or failed too recently to try again.
async fn last_reading(store: &Store, project: &str) -> Result<Reading, SuiteError> {
    let last = store.recent_jobs_of_kinds(&[FACTS_KIND], Some(project.to_owned()), 1).await;
    let last = last.map_err(|e| SuiteError::Internal(e.to_string()))?.pop();
    Ok(match last {
        Some(job) if !job.state.is_finished() => Reading::Going(Box::new(job)),
        Some(job) if job.state != JobState::Succeeded && now_ms() - job.updated_at < FACTS_RETRY_MS => Reading::Failed,
        _ => Reading::Over,
    })
}

enum Reading {
    Going(Box<cutroom_core::Job>),
    Failed,
    Over,
}

pub(super) fn queued(job: cutroom_core::Result<cutroom_core::Job>) -> Result<Value, SuiteError> {
    match job {
        Ok(job) => serde_json::to_value(job).map_err(|e| SuiteError::Internal(e.to_string())),
        Err(cutroom_core::Error::Busy(why)) => Err(SuiteError::Busy(why.to_owned())),
        Err(other) => Err(SuiteError::Internal(other.to_string())),
    }
}

impl EngineReads for AppState {
    async fn read(&self, path: &str) -> Result<Value, SuiteError> {
        self.engine_client.call(Method::GET, path, None, ENGINE_CALL).await.map_err(read_error)
    }

    async fn open(&self, path: &str) -> Result<reqwest::Response, SuiteError> {
        self.engine_client.stream(path, ENGINE_FILE).await.map_err(read_error)
    }

    async fn put(&self, path: &str, body: &Value) -> Result<(), SuiteError> {
        let written = self.engine_client.call::<Value>(Method::PUT, path, Some(body), ENGINE_CALL).await;
        written.map(drop).map_err(engine_error)
    }
}

/// The engine's project ids now, or `None` when the engine does not answer.
async fn engine_projects(client: &EngineClient) -> Option<HashSet<String>> {
    let answer: Value = client.call(Method::GET, "/projects", None, Duration::from_secs(20)).await.ok()?;
    let ids = answer["projects"].as_array()?.iter().filter_map(|p| p["id"].as_str().map(str::to_owned)).collect();
    Some(ids)
}

impl SuiteState for AppState {
    fn store(&self) -> &Store {
        &self.store
    }

    async fn start_facts(&self, project: &str) -> Result<Option<Value>, SuiteError> {
        match last_reading(&self.store, project).await? {
            Reading::Going(job) => return queued(Ok(*job)).map(Some),
            Reading::Failed => return Ok(None),
            Reading::Over => {}
        }
        let (state, project) = (self.clone(), project.to_owned());
        let of = Some(project.clone());
        let job = self.jobs.submit(FACTS_KIND, of, Value::Null, move |ctx| read_facts(state, project, ctx)).await;
        // A full queue is no reason to refuse what is known already.
        match queued(job) {
            Err(SuiteError::Busy(_)) => Ok(None),
            job => job.map(Some),
        }
    }

    fn op_client(&self) -> impl Future<Output = Result<OpClient, SuiteError>> + Send {
        std::future::ready(op_client(&self.settings.get()))
    }

    async fn submit_pull(&self, job: PullJob) -> Result<Value, SuiteError> {
        let input = serde_json::to_value(&job).map_err(|e| SuiteError::Internal(e.to_string()))?;
        let state = self.clone();
        let project = Some(job.project_id.clone());
        queued(self.jobs.submit(PULL_KIND, project, input, move |ctx| run(state, job, ctx)).await)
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

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use axum::extract::Path as Id;
    use axum::routing::{get, post};
    use axum::{Json, Router};
    use cutroom_core::{Job, JobFilter, JobState, Jobs, PageRequest, Secret};
    use cutroom_engine::{EngineHandle, EngineReady, EngineStatus};
    use cutroom_suite::PullRequest;
    use tokio::sync::{Notify, watch};

    use super::*;
    use crate::app_tests::harness;
    use crate::state::SettingsCache;

    async fn serve(app: Router) -> u16 {
        let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
        let port = listener.local_addr().unwrap().port();
        tokio::spawn(async move { axum::serve(listener, app).await });
        port
    }

    /// A library in which every id is a photo.
    async fn library() -> OpClient {
        OpClient::new(&OpConfig { base_url: library_url().await, api_key: None }).unwrap()
    }

    async fn library_url() -> String {
        let detail = |Id(id): Id<String>| async move {
            Json(json!({ "image_id": id, "media_kind": "photo", "file_name": "a.jpg", "file_size_bytes": 1,
                "capture": { "taken_local": format!("2026-01-01T00:00:0{id}") } }))
        };
        let app = Router::new()
            .route("/curation/projects/family/library/photos/{id}", get(detail))
            .route("/curation/projects/family/images/{id}/file", get(|| async { "x" }));
        format!("http://127.0.0.1:{}", serve(app).await)
    }

    /// An engine that imports photos 1 and 2 and never answers about photo 3, which it tells `stuck`.
    async fn engine(stuck: Arc<Notify>) -> (EngineClient, watch::Sender<EngineStatus>) {
        let import = move |Json(body): Json<Value>| {
            let stuck = Arc::clone(&stuck);
            async move {
                let name = body["name"].as_str().unwrap_or_default().to_owned();
                if name.contains("_3.") {
                    stuck.notify_one();
                    std::future::pending::<()>().await;
                }
                Json(json!({ "media": { "id": format!("media {name}") } }))
            }
        };
        let port = serve(Router::new().route("/api/projects/p1/media/import", post(import))).await;
        let ready = EngineReady { port, editor_token: Secret::new("editor"), version: None };
        let (status, handle) = watch::channel(EngineStatus::Ready(ready));
        (EngineClient::new(EngineHandle::from_receiver(handle), reqwest::Client::new()), status)
    }

    async fn ended(jobs: &Jobs, id: uuid::Uuid) -> Job {
        let poll = async {
            loop {
                let job = jobs.get(id).await.unwrap();
                if job.state.is_finished() {
                    return job;
                }
                tokio::time::sleep(Duration::from_millis(50)).await;
            }
        };
        // The body does not hear the cancel, so it gets its whole grace.
        tokio::time::timeout(2 * cutroom_core::jobs::CANCEL_GRACE, poll).await.expect("the pull did not end")
    }

    #[tokio::test]
    async fn a_pull_cut_off_at_its_third_item_keeps_the_record_of_two() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(&dir.path().join("t.sqlite")).await.unwrap();
        let jobs = Jobs::start(store.clone(), 4).await.unwrap();
        register(&jobs);
        let stuck = Arc::new(Notify::new());
        let (client, (engine, _status)) = (library().await, engine(Arc::clone(&stuck)).await);
        let request = PullRequest {
            op_project: Some("family".into()),
            item_ids: ["1", "2", "3"].map(str::to_owned).to_vec(),
            ..PullRequest::default()
        };
        let pulling = PullJob { project_id: "p1".into(), request };
        let (records, imports) = (store.clone(), dir.path().join("imports"));
        let body = |ctx: JobContext| async move {
            let engine = PullClient { engine: &engine, store: &records, partial: &ctx.partial };
            pull(&client, &engine, &imports, &pulling, &ctx).await
        };
        let job = jobs.submit(PULL_KIND, Some("p1".into()), Value::Null, body).await.unwrap();
        tokio::time::timeout(Duration::from_secs(10), stuck.notified()).await.expect("no third import");
        jobs.cancel(job.id).await.unwrap();

        let job = ended(&jobs, job.id).await;
        assert_eq!(job.state, JobState::Cancelled);
        let mut linked = Vec::new();
        for id in ["1", "2", "3"] {
            linked.push(store.suite_links_of(SERVICE.into(), id.into(), 5).await.unwrap().len());
        }
        assert_eq!(linked, [1, 1, 0]);
        let known =
            store.library_facts("p1".into(), SERVICE.into(), &["media 2026-01-01_0000_1.jpg".into()]).await.unwrap();
        assert_eq!(known[0].facts.taken_local.as_deref(), Some("2026-01-01T00:00:01"));
        assert_eq!(known[0].facts.read_at, None, "the library is still to be asked for the rest");
        let kept = job.result.expect("the job says nothing of what it copied");
        let copied: Vec<_> =
            kept["items"].as_array().unwrap().iter().map(|i| i["source"]["image_id"].clone()).collect();
        assert_eq!(copied, ["1", "2"]);
    }

    /// So that the engine has the library's words before the first request about the new files.
    #[tokio::test]
    async fn a_pull_is_followed_by_the_reading_of_what_is_known() {
        let mut harness = harness(false).await;
        let (client, _status) = engine(Arc::new(Notify::new())).await;
        harness.state.engine_client = client;
        let openprocessor_url = Some(library_url().await);
        let settings = cutroom_core::Settings { openprocessor_url, ..cutroom_core::Settings::default() };
        harness.state.settings = SettingsCache::new(settings);
        let request =
            PullRequest { op_project: Some("family".into()), item_ids: vec!["1".into()], ..PullRequest::default() };
        harness.state.submit_pull(PullJob { project_id: "p1".into(), request }).await.unwrap();

        let read = async {
            loop {
                let jobs = &harness.state.jobs;
                let jobs = jobs.list(JobFilter::default(), PageRequest::first()).await.unwrap().items;
                if jobs.iter().any(|job| job.kind == FACTS_KIND) {
                    return;
                }
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
        };
        tokio::time::timeout(Duration::from_secs(10), read).await.expect("no reading of facts after the pull");
    }

    #[tokio::test]
    async fn facts_are_not_read_twice_at_once_nor_again_right_after_failing() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(&dir.path().join("t.sqlite")).await.unwrap();
        let jobs = Jobs::start(store.clone(), 4).await.unwrap();
        register(&jobs);
        let last = async || last_reading(&store, "p1").await.unwrap();
        assert!(matches!(last().await, Reading::Over));

        let going = Arc::new(Notify::new());
        let end = Arc::clone(&going);
        let body = |_| async move {
            end.notified().await;
            Err(JobFailure::new("the library is away"))
        };
        let job = jobs.submit(FACTS_KIND, Some("p1".into()), Value::Null, body).await.unwrap();
        assert!(matches!(last().await, Reading::Going(found) if found.id == job.id));
        going.notify_one();
        assert_eq!(ended(&jobs, job.id).await.state, JobState::Failed);
        assert!(matches!(last().await, Reading::Failed));

        let job = jobs.submit(FACTS_KIND, Some("p1".into()), Value::Null, |_| async { Ok(Value::Null) }).await.unwrap();
        ended(&jobs, job.id).await;
        assert!(matches!(last().await, Reading::Over));
    }
}
