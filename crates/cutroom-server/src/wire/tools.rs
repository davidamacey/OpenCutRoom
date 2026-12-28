//! The Open `WebUI` tool server (`cutroom-tools`): the engine's address, the privacy-safe default model, the jobs it
//! reports on or starts, and the photo library as names and dates.

use cutroom_core::{Job, JobState as CoreState, Store};
use cutroom_engine::exports::{ExportError, Quality};
use cutroom_engine::providers::{DefaultReason, DefaultView};
use cutroom_suite::op::wire::Tiles;
use cutroom_suite::op::{Filter, Page};
use cutroom_suite::{PullJob, PullRequest, SuiteError, SuiteState};
use cutroom_tools::{
    EngineEndpoint, FilmQuality, HostError, HostJob, JobState, LibraryFound, LibraryItem, LibrarySearch, ModelChoice,
    Tools, ToolsHost,
};

use crate::state::AppState;
use crate::wire::exports::{FILM_KIND, HANDOFF_KIND, start_film};
use crate::wire::suite::op_client;

fn host_job(job: Job) -> HostJob {
    HostJob {
        id: job.id.to_string(),
        kind: job.kind,
        project: job.project,
        state: match job.state {
            CoreState::Queued => JobState::Queued,
            CoreState::Running => JobState::Running,
            CoreState::Succeeded => JobState::Succeeded,
            CoreState::Failed => JobState::Failed,
            CoreState::Cancelled => JobState::Cancelled,
        },
        progress: job.progress,
        result: job.result,
        error: job.error,
        updated_at: job.updated_at,
    }
}

fn store_error(error: &cutroom_core::Error) -> HostError {
    HostError::Failed(format!("The job list could not be read: {error}"))
}

/// The newest film and handoff jobs, in one project or in all.
async fn recent_exports(store: &Store, project: Option<&str>, limit: u32) -> Result<Vec<HostJob>, HostError> {
    let jobs = store
        .recent_jobs_of_kinds(&[FILM_KIND, HANDOFF_KIND], project.map(str::to_owned), limit)
        .await
        .map_err(|e| store_error(&e))?;
    Ok(jobs.into_iter().map(host_job).collect())
}

/// A project's queued and running jobs, newest first.
async fn unfinished(store: &Store, project: &str, limit: u32) -> Result<Vec<HostJob>, HostError> {
    let jobs = store.unfinished_jobs(project.to_owned(), limit).await.map_err(|e| store_error(&e))?;
    Ok(jobs.into_iter().map(host_job).collect())
}

/// The model a tool request runs on: the owner's pick, or a local model. A cloud model the owner did not pick is
/// never chosen for a request that came from outside the editor (plan §1 privacy rule): the request is refused.
fn tool_model(view: &DefaultView) -> Option<ModelChoice> {
    if !matches!(view.reason, DefaultReason::Owner | DefaultReason::Local) {
        return None;
    }
    let choice = view.choice.as_ref()?;
    Some(ModelChoice {
        agent: choice.agent.as_str().to_owned(),
        model: choice.model.clone(),
        effort: None,
        service_tier: None,
    })
}

impl ToolsHost for AppState {
    fn tools(&self) -> &Tools {
        &self.tools
    }

    fn engine(&self) -> Option<EngineEndpoint> {
        let ready = self.engine.ready()?;
        Some(EngineEndpoint { base_url: ready.base_url(), token: ready.editor_token.expose().to_owned() })
    }

    async fn default_model(&self) -> Option<ModelChoice> {
        tool_model(&self.providers.view(false).await.default_model)
    }

    async fn active_jobs(&self, project: &str, limit: u32) -> Result<Vec<HostJob>, HostError> {
        unfinished(&self.store, project, limit).await
    }

    async fn export_jobs(&self, project: Option<&str>, limit: u32) -> Result<Vec<HostJob>, HostError> {
        recent_exports(&self.store, project, limit).await
    }

    async fn start_film_export(
        &self,
        project: &str,
        version: &str,
        quality: FilmQuality,
    ) -> Result<HostJob, HostError> {
        let quality = match quality {
            FilmQuality::Compressed => Quality::Compressed,
            FilmQuality::High => Quality::High,
            FilmQuality::Original => Quality::Original,
        };
        match start_film(self, project, version, quality).await {
            Ok(job) => Ok(host_job(job)),
            Err(ExportError::Busy) => Err(HostError::Busy("Too many jobs are waiting; try again shortly.".into())),
            Err(other) => Err(HostError::Refused(other.to_string())),
        }
    }

    async fn find_library(&self, search: LibrarySearch) -> Result<LibraryFound, HostError> {
        let client = op_client(&self.settings.get()).map_err(|e| suite_error(&e))?;
        let library = match search.library {
            Some(slug) => slug,
            None => client.default_library().await.map_err(|e| suite_error(&e))?,
        };
        let filter = Filter { taken_from: search.from, taken_to: search.to, ..Filter::default() };
        let page = Page { cursor: None, limit: search.limit };
        let found: Tiles = client.search(&library, &search.words, &filter, &page).await.map_err(|e| suite_error(&e))?;
        let mut items = Vec::new();
        // A grid tile names no file, so each is asked for; a search answers at most 20. Only the name and the day of
        // the answer are kept: nothing about where or who.
        for tile in found.photos.into_iter().take(search.limit as usize) {
            let detail = client.detail(&library, &tile.image_id).await.map_err(|e| suite_error(&e))?;
            let date = detail.capture.and_then(|c| c.taken_local);
            items.push(LibraryItem { id: tile.image_id, name: detail.file_name, date });
        }
        Ok(LibraryFound { library, items })
    }

    async fn pull_items(&self, project: &str, library: Option<String>, ids: Vec<String>) -> Result<String, HostError> {
        let request = PullRequest { op_project: library, item_ids: ids, ..PullRequest::default() };
        request.validate().map_err(|e| suite_error(&e))?;
        // Fail now, not in the job, when the library is not set up.
        op_client(&self.settings.get()).map_err(|e| suite_error(&e))?;
        let job = self.submit_pull(PullJob { project_id: project.to_owned(), request }).await;
        let job = job.map_err(|e| suite_error(&e))?;
        let id = job["id"].as_str().map(str::to_owned);
        id.ok_or_else(|| HostError::Failed("The copy was queued without an id.".into()))
    }
}

/// What a chat model is told of a suite failure: never the library's own words.
fn suite_error(error: &SuiteError) -> HostError {
    match error {
        SuiteError::NotConfigured => {
            HostError::Refused("No photo library is set up in OpenCutRoom. Set it up under Settings.".into())
        }
        SuiteError::Busy(_) => HostError::Busy("Too many jobs are waiting; try again shortly.".into()),
        other => {
            tracing::warn!(error = %other, "a tool request to the photo library failed");
            HostError::Failed("The photo library did not do it. Check it in OpenCutRoom.".into())
        }
    }
}

#[cfg(test)]
mod tests {
    use axum::routing::get;
    use axum::{Json, Router};
    use cutroom_core::store::jobs::JobOutcome;
    use cutroom_engine::providers::{AgentId, ModelChoice as Pick};
    use cutroom_tools::PULL_JOB_KIND;
    use serde_json::json;

    use super::*;
    use crate::app_tests::harness;
    use crate::state::SettingsCache;

    fn view(choice: Option<Pick>, reason: DefaultReason) -> DefaultView {
        DefaultView { choice, reason, owner_choice: None, local: reason == DefaultReason::Local, options: Vec::new() }
    }

    #[tokio::test]
    async fn a_waiting_job_is_still_reported_behind_two_hundred_finished_ones() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(&dir.path().join("t.sqlite")).await.unwrap();
        let add = |project: &str| {
            store.insert_job(uuid::Uuid::new_v4(), "gen_image".into(), Some(project.into()), serde_json::Value::Null)
        };
        let (_, waiting) = add("p").await.unwrap();
        for _ in 0..200 {
            let (key, _) = add("p").await.unwrap();
            let done = JobOutcome { state: CoreState::Succeeded, result: None, error: None };
            store.finish_job(key, done).await.unwrap();
        }
        add("q").await.unwrap();
        let listed = unfinished(&store, "p", 5).await.unwrap();
        assert_eq!(listed.iter().map(|j| j.id.clone()).collect::<Vec<_>>(), [waiting.id.to_string()]);
    }

    #[tokio::test]
    async fn an_old_export_is_still_listed_behind_a_thousand_newer_jobs() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(&dir.path().join("t.sqlite")).await.unwrap();
        let input = serde_json::Value::Null;
        let (_, film) =
            store.insert_job(uuid::Uuid::new_v4(), FILM_KIND.into(), Some("p".into()), input.clone()).await.unwrap();
        for _ in 0..1000 {
            store.insert_job(uuid::Uuid::new_v4(), "gen_image".into(), Some("p".into()), input.clone()).await.unwrap();
        }
        for project in [Some("p"), None] {
            let listed = recent_exports(&store, project, 5).await.unwrap();
            assert_eq!(listed.iter().map(|j| j.id.clone()).collect::<Vec<_>>(), [film.id.to_string()], "{project:?}");
        }
    }

    /// A library whose answers carry a place, a person and a transcript.
    async fn library() -> String {
        let tile = |id: &str| json!({"image_id": id, "media_kind": "video", "alt": "Photo in Lisbon"});
        let found = move || async move { Json(json!({"photos": [tile("a1")], "next_cursor": null})) };
        let detail = || async {
            Json(json!({
                "image_id": "a1", "media_kind": "video", "file_name": "lake.mp4",
                "capture": {"taken_local": "2026-07-01T10:00:00", "gps": {"lat": 48.858_37, "lon": 2.294_481}},
                "place": {"label": "Lisbon"}, "people": [{"person_id": "p", "name": "Ana"}],
                "caption": "she said the secret words"
            }))
        };
        let app = Router::new()
            .route("/curation/projects/family/library/search", get(found))
            .route("/curation/projects/family/library/photos/a1", get(detail));
        let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        tokio::spawn(async move { axum::serve(listener, app).await });
        url
    }

    fn search() -> LibrarySearch {
        LibrarySearch { words: "lake".into(), library: Some("family".into()), limit: 5, ..LibrarySearch::default() }
    }

    #[tokio::test]
    async fn the_library_tells_a_chat_names_and_dates_and_nothing_else() {
        let mut harness = harness(false).await;
        let openprocessor_url = Some(library().await);
        let settings = cutroom_core::Settings { openprocessor_url, ..cutroom_core::Settings::default() };
        harness.state.settings = SettingsCache::new(settings);
        let found = harness.state.find_library(search()).await.unwrap();
        assert_eq!(found.library, "family");
        let answer = serde_json::to_value(&found).unwrap();
        assert_eq!(answer["items"], json!([{"id": "a1", "name": "lake.mp4", "date": "2026-07-01T10:00:00"}]));
    }

    #[tokio::test]
    async fn a_pull_from_a_chat_is_a_job_of_the_runner() {
        let mut harness = harness(false).await;
        let settings =
            cutroom_core::Settings { openprocessor_url: Some(library().await), ..cutroom_core::Settings::default() };
        harness.state.settings = SettingsCache::new(settings);
        let id = harness.state.pull_items("p1", Some("family".into()), vec!["a1".into()]).await.unwrap();
        let job = harness.state.jobs.get(id.parse().unwrap()).await.unwrap();
        assert_eq!((job.kind.as_str(), job.project.as_deref()), (PULL_JOB_KIND, Some("p1")));
    }

    #[tokio::test]
    async fn without_a_library_the_chat_is_told_so() {
        let harness = harness(false).await;
        let said = harness.state.find_library(search()).await.unwrap_err().to_string();
        assert!(said.starts_with("No photo library is set up"), "{said}");
        assert!(harness.state.pull_items("p1", None, vec!["a1".into()]).await.is_err());
    }

    #[test]
    fn a_tool_request_never_falls_back_to_a_cloud_model_the_owner_did_not_pick() {
        let claude = Pick { agent: AgentId::Claude, model: None };
        assert_eq!(tool_model(&view(Some(claude.clone()), DefaultReason::Cloud)), None);
        let owner = tool_model(&view(Some(claude), DefaultReason::Owner)).expect("the owner's pick");
        assert_eq!(owner.agent, "claude");
        let local = Pick { agent: AgentId::Lmstudio, model: Some("glimmer".into()) };
        let local = tool_model(&view(Some(local), DefaultReason::Local)).expect("the local model");
        assert_eq!((local.agent.as_str(), local.model.as_deref()), ("lmstudio", Some("glimmer")));
        assert_eq!(tool_model(&view(None, DefaultReason::None)), None);
    }
}
