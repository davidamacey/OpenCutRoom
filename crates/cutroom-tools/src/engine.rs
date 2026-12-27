//! The few engine calls the tools make (Scarlet v0.1.1666), reading only the fields they answer with. Every other
//! field the engine sends (paths, settings, operations, timelines) is dropped here and can never reach an answer.

use cutroom_core::id::safe_segment;
use reqwest::{Method, StatusCode};
use serde::Deserialize;
use serde::de::DeserializeOwned;

use crate::error::ToolError;
use crate::host::{EngineEndpoint, ModelChoice};
use crate::text;

/// Largest answer read. A long project's change history is the big one.
const MAX_ANSWER: usize = 32 * 1024 * 1024;

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Summary {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub archived: bool,
    #[serde(default)]
    pub media_count: u64,
    pub duration: Option<f64>,
    #[serde(default)]
    pub pending_changes: u64,
    #[serde(default)]
    pub activity: Vec<Activity>,
    pub updated_at: Option<String>,
}

#[derive(Debug, Deserialize)]
pub(crate) struct Activity {
    pub kind: String,
    pub fraction: Option<f64>,
    #[serde(default)]
    pub paused: bool,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ProjectView {
    pub head: Option<String>,
    pub chat_model: Option<ModelChoice>,
    #[serde(default)]
    pub media: Vec<Media>,
}

#[derive(Debug, Deserialize)]
pub(crate) struct Media {
    pub kind: String,
    pub name: String,
    #[serde(default)]
    pub missing: bool,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Change {
    pub description: String,
    pub created_at: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Task {
    pub id: String,
    pub kind: String,
    pub state: String,
    pub agent: String,
    #[serde(default)]
    pub instruction: String,
    #[serde(default)]
    pub context: TaskContext,
    pub question: Option<String>,
    pub created_at: Option<String>,
}

impl Task {
    /// What the person asked, without the thread history the engine adds to `instruction`.
    pub(crate) fn request(&self) -> &str {
        self.context.message.as_deref().unwrap_or(&self.instruction)
    }
}

#[derive(Debug, Default, Deserialize)]
pub(crate) struct TaskContext {
    pub message: Option<String>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Skill {
    pub id: String,
    pub name: String,
    pub bundled_name: Option<String>,
    #[serde(default = "enabled")]
    pub enabled: bool,
}

fn enabled() -> bool {
    true
}

#[derive(Deserialize)]
struct Projects {
    projects: Vec<Summary>,
}
#[derive(Deserialize)]
struct Project {
    project: ProjectView,
}
#[derive(Deserialize)]
struct Changes {
    changes: Vec<Change>,
}
#[derive(Deserialize)]
struct Tasks {
    tasks: Vec<Task>,
}
#[derive(Deserialize)]
struct Skills {
    skills: Vec<Skill>,
}
#[derive(Deserialize)]
struct Created {
    task: Task,
}
#[derive(Deserialize)]
struct NewProjectAnswer {
    project: Made,
}
#[derive(Deserialize)]
struct Made {
    id: String,
}
#[derive(Deserialize)]
struct Refusal {
    error: RefusalBody,
}
#[derive(Deserialize)]
struct RefusalBody {
    message: String,
}

/// An id that is safe to put into an engine URL.
pub(crate) fn id<'a>(value: &'a str, what: &str) -> Result<&'a str, ToolError> {
    if !safe_segment(value) || value.len() > 64 {
        return Err(ToolError::Invalid(format!("That is not a {what} id.")));
    }
    Ok(value)
}

/// One call's view of the engine.
pub(crate) struct Engine<'a> {
    http: &'a reqwest::Client,
    endpoint: EngineEndpoint,
}

impl<'a> Engine<'a> {
    pub(crate) fn new(http: &'a reqwest::Client, endpoint: Option<EngineEndpoint>) -> Result<Self, ToolError> {
        endpoint.map(|endpoint| Self { http, endpoint }).ok_or(ToolError::EngineDown)
    }

    pub(crate) async fn projects(&self) -> Result<Vec<Summary>, ToolError> {
        Ok(self.get::<Projects>("/projects").await?.projects)
    }

    pub(crate) async fn project(&self, project: &str) -> Result<ProjectView, ToolError> {
        Ok(self.get::<Project>(&format!("/projects/{}?view=project", id(project, "project")?)).await?.project)
    }

    /// Changes rendered and waiting for the editor.
    pub(crate) async fn ready_changes(&self, project: &str) -> Result<Vec<Change>, ToolError> {
        let path = format!("/projects/{}/changes?state=ready", id(project, "project")?);
        Ok(self.get::<Changes>(&path).await?.changes)
    }

    pub(crate) async fn tasks(&self, project: &str) -> Result<Vec<Task>, ToolError> {
        Ok(self.get::<Tasks>(&format!("/projects/{}/tasks", id(project, "project")?)).await?.tasks)
    }

    pub(crate) async fn skills(&self, project: &str) -> Result<Vec<Skill>, ToolError> {
        Ok(self.get::<Skills>(&format!("/skills?projectId={}", id(project, "project")?)).await?.skills)
    }

    pub(crate) async fn create_task(&self, project: &str, body: &serde_json::Value) -> Result<Task, ToolError> {
        let path = format!("/projects/{}/tasks", id(project, "project")?);
        Ok(self.send::<Created>(Method::POST, &path, Some(body)).await?.task)
    }

    /// Makes an empty project and answers its id.
    pub(crate) async fn create_project(&self, name: &str) -> Result<String, ToolError> {
        let body = serde_json::json!({ "name": name });
        Ok(self.send::<NewProjectAnswer>(Method::POST, "/projects", Some(&body)).await?.project.id)
    }

    async fn get<T: DeserializeOwned>(&self, path: &str) -> Result<T, ToolError> {
        self.send(Method::GET, path, None).await
    }

    async fn send<T: DeserializeOwned>(
        &self,
        method: Method,
        path: &str,
        body: Option<&serde_json::Value>,
    ) -> Result<T, ToolError> {
        let url = format!("{}/api{path}", self.endpoint.base_url.trim_end_matches('/'));
        let mut request = self.http.request(method, url).bearer_auth(&self.endpoint.token);
        if let Some(body) = body {
            request = request.json(body);
        }
        let mut response = request.send().await.map_err(|error| failed(&error))?;
        let status = response.status();
        let mut bytes = Vec::new();
        while let Some(chunk) = response.chunk().await.map_err(|error| failed(&error))? {
            if bytes.len() + chunk.len() > MAX_ANSWER {
                return Err(ToolError::Engine("its answer is too large.".into()));
            }
            bytes.extend_from_slice(&chunk);
        }
        if status == StatusCode::NOT_FOUND {
            return Err(ToolError::NotFound("such project".into()));
        }
        if !status.is_success() {
            let said = serde_json::from_slice::<Refusal>(&bytes).map(|r| r.error.message);
            let said = said.map_or_else(|_| format!("status {}.", status.as_u16()), |m| text::excerpt(&m, 200));
            return Err(ToolError::Engine(said));
        }
        serde_json::from_slice(&bytes).map_err(|error| {
            tracing::warn!(%error, path, "the engine's answer did not have the expected shape");
            ToolError::Engine("its answer was not understood.".into())
        })
    }
}

fn failed(error: &reqwest::Error) -> ToolError {
    tracing::warn!(timeout = error.is_timeout(), connect = error.is_connect(), "engine call failed");
    if error.is_connect() { ToolError::EngineDown } else { ToolError::Engine("it did not answer in time.".into()) }
}

#[cfg(test)]
mod tests {
    use super::id;

    #[test]
    fn engine_ids_are_plain_and_at_most_64_long() {
        assert!(id("a-B_9", "project").is_ok());
        assert!(id(&"a".repeat(64), "project").is_ok());
        for bad in ["", &"a".repeat(65), "a.b", "a/b", "é"] {
            assert!(id(bad, "project").is_err(), "{bad}");
        }
    }
}
