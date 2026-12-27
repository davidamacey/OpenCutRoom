//! What is written to the library when the editor presses a button, and the reads that follow it. Every write carries
//! the write key and nothing else does; without that key there is no [`WriteClient`], whatever the read key may do.
//! No name, path or id of a cutroom project goes along.

use std::fmt;
use std::time::Duration;

use cutroom_core::Secret;
use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::Value;

use super::client::{OpClient, OpConfig};
use super::read::segment;
use crate::SuiteError;

/// How long a write that only queues work may take.
const WRITE_TIMEOUT: Duration = Duration::from_secs(30);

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
}

/// The client for what a button press sends to the library.
#[derive(Clone)]
pub struct WriteClient {
    op: OpClient,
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
        let op = OpClient::new(&OpConfig { base_url, api_key: Some(key.to_owned()) })?;
        Ok(Self { op })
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
}
