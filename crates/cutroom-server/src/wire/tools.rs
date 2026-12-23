//! The Open `WebUI` tool server (`cutroom-tools`): the engine's address, the privacy-safe default model, and the jobs
//! it reports on or starts.

use cutroom_core::{Job, JobFilter, JobState as CoreState, PageRequest, Store};
use cutroom_engine::exports::{ExportError, Quality};
use cutroom_engine::providers::{DefaultReason, DefaultView};
use cutroom_tools::{EngineEndpoint, FilmQuality, HostError, HostJob, JobState, ModelChoice, Tools, ToolsHost};

use crate::state::AppState;
use crate::wire::exports::{FILM_KIND, HANDOFF_KIND, start_film};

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
        let filter = JobFilter { project: Some(project.to_owned()) };
        let page =
            self.jobs.list(filter, PageRequest { cursor: None, limit: 200 }).await.map_err(|e| store_error(&e))?;
        let active = page.items.into_iter().filter(|j| !j.state.is_finished()).map(host_job);
        Ok(active.take(usize::try_from(limit).unwrap_or(usize::MAX)).collect())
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
}

#[cfg(test)]
mod tests {
    use cutroom_engine::providers::{AgentId, ModelChoice as Pick};

    use super::*;

    fn view(choice: Option<Pick>, reason: DefaultReason) -> DefaultView {
        DefaultView { choice, reason, owner_choice: None, local: reason == DefaultReason::Local, options: Vec::new() }
    }

    #[tokio::test]
    async fn an_old_export_is_still_listed_behind_a_thousand_newer_jobs() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(&dir.path().join("t.sqlite")).await.unwrap();
        let input = serde_json::Value::Null;
        let (_, film) = store.insert_job(FILM_KIND.into(), Some("p".into()), input.clone()).await.unwrap();
        for _ in 0..1000 {
            store.insert_job("gen_image".into(), Some("p".into()), input.clone()).await.unwrap();
        }
        for project in [Some("p"), None] {
            let listed = recent_exports(&store, project, 5).await.unwrap();
            assert_eq!(listed.iter().map(|j| j.id.clone()).collect::<Vec<_>>(), [film.id.to_string()], "{project:?}");
        }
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
