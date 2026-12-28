//! Jobs of the engine. A job has our own id, so the same job is found again after a lost connection: `Get` for its
//! result, else `Submit`, which reattaches. A result is held until it was read (`Collect`), and a job this app gives up
//! on is cancelled in the engine.

use std::time::Duration;

use prost::Message;
use tokio_util::sync::CancellationToken;
use tonic::{Code, Status, Streaming};

use super::client::{Engine, PATIENCE, REQUEST, TRIES, next, pause, when_free};
use super::error::{Next, is_answer, job_status, next_step};
use super::proto::{
    CancelRequest, CollectRequest, GetRequest, GetResponse, JobEvent, JobResult, ProgressStage, ResultChunk,
    SubmitRequest, SubmitResponse, job_event,
};
use super::{EngineError, Progress};

/// The longest one job may take, with every wait: the engine's own deadline for a long recording.
const JOB_LIMIT: Duration = Duration::from_secs(6 * 3600);
/// The wait before a job whose connection was lost is picked up again.
const RECONNECT: Duration = Duration::from_secs(1);
/// How long the engine may take to hear that a job is no longer wanted: less than a cancelled job here has to end.
const CANCEL_LIMIT: Duration = Duration::from_secs(3);
/// The largest result taken from the engine.
const MAX_RESULT: usize = 256 * 1024 * 1024;
const COLLECT: &str = "jobs.collect";

/// How a stream of a job's events ended.
enum End {
    Done(Box<JobResult>),
    /// With a failure of the job.
    Failed(Status),
    /// Cancelled in the engine by somebody else.
    Stopped,
    /// Without an end: the connection was lost.
    Broken,
}

trait HasEvent {
    fn event(self) -> Option<JobEvent>;
}

impl HasEvent for SubmitResponse {
    fn event(self) -> Option<JobEvent> {
        self.event
    }
}

impl HasEvent for GetResponse {
    fn event(self) -> Option<JobEvent> {
        self.event
    }
}

/// The parts of a result that was too large for one message.
#[derive(Default)]
struct Parts {
    data: Vec<u8>,
    next: u32,
}

impl Parts {
    fn take(&mut self, part: &ResultChunk) -> Result<Option<JobResult>, EngineError> {
        if part.seq != self.next || self.data.len() + part.data.len() > MAX_RESULT {
            return Err(EngineError::failed("its result arrived damaged."));
        }
        self.next += 1;
        self.data.extend_from_slice(&part.data);
        if !part.last {
            return Ok(None);
        }
        let result = JobResult::decode(self.data.as_slice());
        result.map(Some).map_err(|_| EngineError::failed("its result could not be read."))
    }
}

fn report(event: super::proto::Progress, progress: Progress<'_>) {
    let step = if event.waiting == 0 {
        match event.stage() {
            ProgressStage::Transcribe => "Transcribing",
            ProgressStage::Diarize => "Listening for who speaks",
            _ => "Reading the sound",
        }
    } else {
        "Waiting for the audio engine"
    };
    progress(event.fraction, step);
}

/// A lost connection, as against an answer about the job.
fn is_broken(status: &Status) -> bool {
    !is_answer(status) && matches!(status.code(), Code::Unavailable | Code::Unknown | Code::Internal | Code::Cancelled)
}

async fn follow<T: HasEvent>(
    mut stream: Streaming<T>,
    progress: Progress<'_>,
    cancel: &CancellationToken,
) -> Result<End, EngineError> {
    let mut parts = Parts::default();
    loop {
        let message = match next(&mut stream, cancel).await? {
            Ok(Some(message)) => message,
            Ok(None) => return Ok(End::Broken),
            Err(status) if is_broken(&status) => return Ok(End::Broken),
            Err(status) => return Ok(End::Failed(status)),
        };
        match message.event().and_then(|event| event.kind) {
            Some(job_event::Kind::Progress(event)) => report(event, progress),
            Some(job_event::Kind::Result(result)) => return Ok(End::Done(result)),
            Some(job_event::Kind::ResultChunk(part)) => {
                if let Some(result) = parts.take(&part)? {
                    return Ok(End::Done(Box::new(result)));
                }
            }
            Some(job_event::Kind::Error(error)) => return Ok(End::Failed(job_status(&error))),
            Some(job_event::Kind::Cancelled(_)) => return Ok(End::Stopped),
            Some(job_event::Kind::Accepted(_) | job_event::Kind::AnalysisPart(_)) | None => {}
        }
    }
}

impl Engine {
    /// Runs `request` to its result. The request's file has to stay in the shared folder until this returns.
    ///
    /// # Errors
    /// [`EngineError`]. The engine is then told that the job is no longer wanted.
    pub(super) async fn run_job(
        &self,
        mut request: SubmitRequest,
        progress: Progress<'_>,
        cancel: &CancellationToken,
    ) -> Result<JobResult, EngineError> {
        request.hold_until_collected = self.lists(COLLECT);
        if request.hold_until_collected {
            request.required_features.push(COLLECT.into());
        }
        let result = tokio::time::timeout(JOB_LIMIT, self.finish(&request, progress, cancel))
            .await
            .unwrap_or_else(|_| Err(EngineError::failed("the job took too long.")));
        let (job_id, held) = (request.job_id, request.hold_until_collected);
        if result.is_err() {
            self.give_up(job_id).await;
        } else if held {
            self.collect(job_id).await;
        }
        result
    }

    async fn finish(
        &self,
        request: &SubmitRequest,
        progress: Progress<'_>,
        cancel: &CancellationToken,
    ) -> Result<JobResult, EngineError> {
        let jobs = self.jobs()?;
        let submit = || {
            let (mut jobs, request) = (jobs.clone(), request.clone());
            async move { jobs.submit(request).await }
        };
        let (mut lost, mut waited) = (0, Duration::ZERO);
        loop {
            let mut end = follow(when_free(cancel, submit).await?, progress, cancel).await?;
            if matches!(end, End::Broken) {
                pause(RECONNECT, cancel).await?;
                end = self.look(&request.job_id, progress, cancel).await?;
            }
            let (step, failure) = match end {
                End::Done(result) => return Ok(*result),
                End::Stopped => return Err(EngineError::failed("the job was stopped there.")),
                End::Broken => {
                    let failure = EngineError::failed("the job did not finish after several tries.");
                    (Next::Count(Duration::ZERO), failure)
                }
                End::Failed(status) => (next_step(&status), EngineError::from_status(&status)),
            };
            let wait = match step {
                Next::Wait(wait) => {
                    waited += wait;
                    (waited <= PATIENCE).then_some(wait)
                }
                Next::Count(wait) => {
                    lost += 1;
                    (lost < TRIES).then_some(wait)
                }
                Next::Stop => None,
            };
            pause(wait.ok_or(failure)?, cancel).await?;
        }
    }

    /// How a job stands, without starting it. One the engine does not know, or that still runs, is [`End::Broken`].
    async fn look(&self, job_id: &str, progress: Progress<'_>, cancel: &CancellationToken) -> Result<End, EngineError> {
        let mut jobs = self.jobs()?;
        let asked = tokio::time::timeout(REQUEST, jobs.get(GetRequest { job_id: job_id.to_owned() })).await;
        match asked {
            Ok(Ok(stream)) => follow(stream.into_inner(), progress, cancel).await,
            Ok(Err(_)) | Err(_) => Ok(End::Broken),
        }
    }

    /// Says the result was read, so the engine may drop it. It drops it by itself later when this does not arrive.
    async fn collect(&self, job_id: String) {
        let Ok(mut jobs) = self.jobs() else { return };
        let told = tokio::time::timeout(REQUEST, jobs.collect(CollectRequest { job_ids: vec![job_id] })).await;
        if !matches!(told, Ok(Ok(_))) {
            tracing::debug!("the audio engine was not told that a result was read");
        }
    }

    async fn give_up(&self, job_id: String) {
        let Ok(mut jobs) = self.jobs() else { return };
        let told = tokio::time::timeout(CANCEL_LIMIT, jobs.cancel(CancelRequest { job_id })).await;
        if !matches!(told, Ok(Ok(_))) {
            tracing::warn!("the audio engine was not told to stop a job");
        }
    }
}
