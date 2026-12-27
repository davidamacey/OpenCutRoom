//! What is written to the library when the editor presses a button, and the reads that follow it. Every write carries
//! the write key and nothing else does; without that key there is no [`WriteClient`], whatever the read key may do.
//! No name, path or id of a cutroom project goes along.

pub mod send;

use std::collections::HashMap;
use std::fmt;
use std::time::Duration;

use cutroom_core::Secret;
use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};

use super::client::{OpClient, OpConfig};
use super::read::segment;
use crate::SuiteError;
use crate::ingest::{IngestError, ingest_folder};
use crate::memory_job::TEXT_CHARS;
use crate::net::remote_text;

/// How long a write that only queues work may take.
const WRITE_TIMEOUT: Duration = Duration::from_secs(30);
/// The library's models read a batch of photos before it answers.
const BATCH_TIMEOUT: Duration = Duration::from_secs(10 * 60);
/// The tag the library keeps on what came from here.
const SOURCE_TAG: &str = "opencutroom";

/// One job of a library project.
#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub struct LibraryJob {
    /// `queued`, `running`, `paused`, `cancelling`, `completed`, `completed_with_errors`, `failed`, `cancelled` or
    /// `interrupted`.
    pub status: String,
    /// What it made.
    pub result: Value,
    /// Why it failed.
    pub error_message: Option<String>,
}

/// One bulk ingest run of a library.
#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub struct IngestProgress {
    /// `queued`, `running`, `cancelling`, `completed`, `completed_with_errors`, `failed`, `cancelled` or
    /// `interrupted`.
    pub status: String,
    /// Why it failed.
    pub error: Option<String>,
}

/// What became of one photo of a batch.
#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub(crate) struct PhotoAnswer {
    /// `success`, `duplicate` or `failed`.
    pub(crate) status: String,
    /// The path it was asked by.
    pub(crate) image_path: String,
    /// Its id in the library.
    pub(crate) image_id: String,
    /// Why it failed.
    pub(crate) error: Option<String>,
}

#[derive(Deserialize)]
struct Batch {
    results: Vec<PhotoAnswer>,
}

#[derive(Deserialize)]
struct Known {
    known_paths: HashMap<String, String>,
}

#[derive(Deserialize)]
struct JobRef {
    id: String,
}

impl OpClient {
    /// One job of a library project; a read.
    ///
    /// # Errors
    /// Transport, status and shape errors.
    pub async fn library_job(&self, project: &str, job: &str) -> Result<LibraryJob, SuiteError> {
        let path = format!("/curation/projects/{}/jobs/{}", segment(project)?, segment(job)?);
        self.get_json(&path, &[]).await
    }

    /// One bulk ingest run; a read.
    ///
    /// # Errors
    /// Transport, status and shape errors.
    pub async fn ingest_run(&self, project: &str, run: &str) -> Result<IngestProgress, SuiteError> {
        let path = format!("/curation/projects/{}/ingest/bulk/{}", segment(project)?, segment(run)?);
        self.get_json(&path, &[]).await
    }
}

/// The client for what a button press sends to the library.
#[derive(Clone)]
pub struct WriteClient {
    op: OpClient,
    base_url: String,
    key: Secret,
}

impl fmt::Debug for WriteClient {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("WriteClient").field(&self.op).finish()
    }
}

impl WriteClient {
    /// A client that writes to the library at `base_url` with its own key.
    ///
    /// # Errors
    /// [`SuiteError::NotConfigured`] without an address, [`SuiteError::NoWriteKey`] without the write key,
    /// [`SuiteError::BadBaseUrl`].
    pub fn new(base_url: Option<&str>, write_key: Option<&Secret>) -> Result<Self, SuiteError> {
        let base_url = base_url.ok_or(SuiteError::NotConfigured)?.to_owned();
        let key = write_key.map(Secret::expose).filter(|key| !key.is_empty()).ok_or(SuiteError::NoWriteKey)?;
        let op = OpClient::new(&OpConfig { base_url: base_url.clone(), api_key: Some(key.to_owned()) })?;
        Ok(Self { op, base_url, key: Secret::new(key) })
    }

    async fn post<T: DeserializeOwned>(
        &self,
        path: &str,
        body: &Value,
        idempotency_key: Option<&str>,
        timeout: Duration,
    ) -> Result<T, SuiteError> {
        self.op.post_json(path, body, idempotency_key, timeout).await
    }

    /// Asks for a memory of the words; the id of the library's job.
    ///
    /// # Errors
    /// Transport, status and shape errors.
    pub(crate) async fn memory_from_prompt(&self, project: &str, body: Value) -> Result<String, SuiteError> {
        let path = format!("/curation/projects/{}/library/memories/from_prompt", segment(project)?);
        let job: JobRef = self.post(&path, &body, None, WRITE_TIMEOUT).await?;
        Ok(job.id)
    }

    /// Starts a bulk ingest of `folder`, as the library sees it; the run's id.
    pub(crate) async fn start_ingest(&self, project: &str, folder: &str, once: &str) -> Result<String, SuiteError> {
        let started = ingest_folder(&self.base_url, self.key.expose(), segment(project)?, folder, once).await;
        started.map(|run| run.run_id).map_err(|error| match error {
            IngestError::Address => SuiteError::BadBaseUrl,
            IngestError::Http(error) => SuiteError::Transport(error),
            IngestError::Refused { status, reason } => {
                let message = remote_text(&reason, TEXT_CHARS);
                SuiteError::Upstream { status, code: "op_ingest_refused".into(), message }
            }
            IngestError::Answer => SuiteError::Upstream {
                status: 502,
                code: "op_bad_answer".into(),
                message: "it did not answer with an ingest run.".into(),
            },
        })
    }

    /// Takes in photos the library can read at these paths; one it holds already answers with its id.
    pub(crate) async fn ingest_photos(&self, project: &str, paths: &[&str]) -> Result<Vec<PhotoAnswer>, SuiteError> {
        let path = format!("/curation/projects/{}/ingest/batch", segment(project)?);
        let items: Vec<Value> = paths.iter().map(|at| json!({ "path": at, "source": SOURCE_TAG })).collect();
        let answer: Batch = self.post(&path, &json!({ "items": items }), None, BATCH_TIMEOUT).await?;
        Ok(answer.results)
    }

    /// Which of these paths the library has an item for. It is a `POST`, so it asks for the write key.
    pub(crate) async fn known_paths(
        &self,
        project: &str,
        paths: &[&str],
    ) -> Result<HashMap<String, String>, SuiteError> {
        let path = format!("/curation/projects/{}/ingest/path_lookup", segment(project)?);
        let answer: Known = self.post(&path, &json!({ "image_paths": paths }), None, WRITE_TIMEOUT).await?;
        Ok(answer.known_paths)
    }

    /// Asks for these videos to be analysed. Videos already queued or being analysed are no error.
    pub(crate) async fn analyse(&self, project: &str, images: &[&str], once: &str) -> Result<(), SuiteError> {
        let path = format!("/curation/projects/{}/library/videos/analyse", segment(project)?);
        match self.post::<Value>(&path, &json!({ "image_ids": images }), Some(once), WRITE_TIMEOUT).await {
            Err(SuiteError::Upstream { status: 422, code, .. })
                if code == "videos_already_queued" || code == "no_video_to_analyse" =>
            {
                Ok(())
            }
            answer => answer.map(drop),
        }
    }
}
