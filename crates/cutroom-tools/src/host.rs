//! The seam to the server: where the engine is, which model to fall back on, and the job runner.

use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use crate::error::ToolError;
use crate::keys::KeyStore;
use crate::limit::Limiter;

/// The job kind a film export must be submitted under, so a second request finds the first.
pub const FILM_JOB_KIND: &str = "film_export";
/// The job kind a pull from the library runs under, so a reel can wait for it.
pub const PULL_JOB_KIND: &str = "op_pull";
/// The environment variable [`public_url_from_env`] reads.
const PUBLIC_URL_VAR: &str = "CUTROOM_PUBLIC_URL";
/// Longest one engine call may take.
const ENGINE_TIMEOUT: Duration = Duration::from_secs(20);

/// The engine as it listens right now. The supervisor may restart it on another port with another token, so the tools
/// ask on every call.
#[derive(Clone)]
pub struct EngineEndpoint {
    /// Loopback root, for example `http://127.0.0.1:4000` (no `/api`).
    pub base_url: String,
    /// The engine's access token, sent as `Authorization: Bearer`.
    pub token: String,
}

impl std::fmt::Debug for EngineEndpoint {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("EngineEndpoint").field("base_url", &self.base_url).finish_non_exhaustive()
    }
}

/// The assistant and model a task runs on, as the engine's `ChatModel`.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ModelChoice {
    /// The engine's agent id (`claude`, `lmstudio`, ...).
    pub agent: String,
    /// The model, or the agent's default.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    /// Reasoning effort.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub effort: Option<String>,
    /// Service tier.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub service_tier: Option<String>,
}

/// Where a job is, as the server's job runner names it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "lowercase")]
pub enum JobState {
    /// Waiting for its turn.
    Queued,
    /// Working.
    Running,
    /// Done.
    Succeeded,
    /// Stopped with an error.
    Failed,
    /// Stopped on request.
    Cancelled,
}

impl JobState {
    /// Whether the job may still change.
    #[must_use]
    pub fn is_active(self) -> bool {
        matches!(self, Self::Queued | Self::Running)
    }
}

/// A job of the server, as far as the tools tell it.
#[derive(Clone, Debug, PartialEq)]
pub struct HostJob {
    /// Public id.
    pub id: String,
    /// The kind it was submitted under, for example [`FILM_JOB_KIND`].
    pub kind: String,
    /// The engine project.
    pub project: Option<String>,
    /// Where it is.
    pub state: JobState,
    /// 0 to 1.
    pub progress: f64,
    /// The job's answer once it succeeded. Only its file or folder name is passed on.
    pub result: Option<serde_json::Value>,
    /// One sentence once it failed.
    pub error: Option<String>,
    /// When it last changed (Unix milliseconds).
    pub updated_at: i64,
}

/// The film level to render, as the export page names them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize, Serialize, ToSchema)]
#[serde(rename_all = "lowercase")]
pub enum FilmQuality {
    /// A smaller file for sharing a draft.
    Compressed,
    /// Looks like the original in a smaller file.
    #[default]
    High,
    /// Matches the original footage.
    Original,
}

/// What to look for in the photo library.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LibrarySearch {
    /// Words; empty when only days are given.
    pub words: String,
    /// First day, `2026-06-14`.
    pub from: Option<String>,
    /// Last day.
    pub to: Option<String>,
    /// Library slug; the default library when absent.
    pub library: Option<String>,
    /// Most items.
    pub limit: u32,
}

/// One library item, as far as a chat model may know it: a name and a date.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, ToSchema)]
pub struct LibraryItem {
    /// Id for `cutroom_pull_items`.
    pub id: String,
    /// Name of the original file.
    pub name: String,
    /// Local capture time.
    pub date: Option<String>,
}

/// What a search found, and in which library.
#[derive(Clone, Debug, Serialize, ToSchema)]
pub struct LibraryFound {
    /// Library slug, for `cutroom_pull_items`.
    pub library: String,
    /// The items.
    pub items: Vec<LibraryItem>,
}

/// Why the server could not do it. The text is told to the person.
#[derive(Debug, thiserror::Error)]
pub enum HostError {
    /// Try again later.
    #[error("{0}")]
    Busy(String),
    /// Something must be set up or changed first.
    #[error("{0}")]
    Refused(String),
    /// It failed.
    #[error("{0}")]
    Failed(String),
}

/// What the tool routes need of the server.
pub trait ToolsHost: Clone + Send + Sync + 'static {
    /// The tool server's own state, one per process.
    fn tools(&self) -> &Tools;

    /// Where the engine is now; `None` while it is starting or stopped.
    fn engine(&self) -> Option<EngineEndpoint>;

    /// The model for a project that has none of its own. It must follow the owner's privacy rule: the local model
    /// when one is set, and never a cloud model the owner did not pick. `None` refuses the request.
    fn default_model(&self) -> impl Future<Output = Option<ModelChoice>> + Send;

    /// Queued and running jobs of one project, newest first, at most `limit`.
    fn active_jobs(&self, project: &str, limit: u32) -> impl Future<Output = Result<Vec<HostJob>, HostError>> + Send;

    /// Export jobs (film and Final Cut), newest first, at most `limit`, of one project or of all.
    fn export_jobs(
        &self,
        project: Option<&str>,
        limit: u32,
    ) -> impl Future<Output = Result<Vec<HostJob>, HostError>> + Send;

    /// Queues a film export of `version` under [`FILM_JOB_KIND`] and answers the job.
    fn start_film_export(
        &self,
        project: &str,
        version: &str,
        quality: FilmQuality,
    ) -> impl Future<Output = Result<HostJob, HostError>> + Send;

    /// Searches the photo library. A refusal when none is set up.
    fn find_library(&self, search: LibrarySearch) -> impl Future<Output = Result<LibraryFound, HostError>> + Send;

    /// Queues a copy of these library items into a project, under [`PULL_JOB_KIND`], and answers the job's id.
    fn pull_items(
        &self,
        project: &str,
        library: Option<String>,
        ids: Vec<String>,
    ) -> impl Future<Output = Result<String, HostError>> + Send;
}

/// The tool server's state: keys, rate limits, the public address and the engine's HTTP client. Cheap to clone.
#[derive(Clone, Debug)]
pub struct Tools {
    pub(crate) inner: Arc<Inner>,
}

#[derive(Debug)]
pub(crate) struct Inner {
    pub keys: KeyStore,
    pub limits: Limiter,
    pub public_url: Option<String>,
    pub http: reqwest::Client,
    /// Held while "is it already queued?" and "queue it" run, so a repeated call does not queue twice.
    pub starting: tokio::sync::Mutex<()>,
}

impl Tools {
    /// Opens the key database in `data_dir` and builds the engine client. `public_url` is the address people reach
    /// `OpenCutRoom` on, used in links (see [`public_url_from_env`]).
    ///
    /// # Errors
    /// [`ToolError::Store`] when the key database or the HTTP client cannot be set up.
    pub async fn open(data_dir: &Path, public_url: Option<String>) -> Result<Self, ToolError> {
        let http = reqwest::Client::builder()
            .connect_timeout(Duration::from_secs(3))
            .timeout(ENGINE_TIMEOUT)
            .redirect(reqwest::redirect::Policy::none())
            .no_proxy()
            .build()
            .map_err(|e| ToolError::store(&e))?;
        Ok(Self {
            inner: Arc::new(Inner {
                keys: KeyStore::open(&data_dir.join("tool_keys.sqlite")).await?,
                limits: Limiter::default(),
                public_url: public_url.map(|u| u.trim_end_matches('/').to_owned()).filter(|u| !u.is_empty()),
                http,
                starting: tokio::sync::Mutex::new(()),
            }),
        })
    }

    /// The tool keys.
    #[must_use]
    pub fn keys(&self) -> &KeyStore {
        &self.inner.keys
    }
}

/// The public address from `CUTROOM_PUBLIC_URL`, when it is an `http://` or `https://` one.
#[must_use]
pub fn public_url_from_env() -> Option<String> {
    public_url(&std::env::var(PUBLIC_URL_VAR).ok()?)
}

fn public_url(value: &str) -> Option<String> {
    let value = value.trim();
    let host = value.strip_prefix("https://").or_else(|| value.strip_prefix("http://"))?;
    (!host.is_empty() && !value.chars().any(char::is_whitespace)).then(|| value.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_web_address_becomes_a_link_base() {
        assert_eq!(public_url(" https://cut.home/ ").as_deref(), Some("https://cut.home/"));
        assert_eq!(public_url("javascript:alert(1)"), None);
        assert_eq!(public_url("http://"), None);
        assert_eq!(public_url(""), None);
    }
}
