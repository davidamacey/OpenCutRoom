//! Durable jobs with a bounded lane per kind.
//!
//! Long work (render and copy a film, pull an album, generate a video) never runs inside a request. A route submits a
//! job and answers `202 {"job": Job}`; the browser polls `GET /api/jobs/{id}`.
//!
//! # Using it from another crate
//!
//! 1. At start, register each kind once with its lane size and time limit:
//!
//!    ```text
//!    jobs.register(JobKind { name: "film_export", concurrency: 1, timeout: Duration::from_secs(6 * 3600) });
//!    ```
//!
//! 2. In a handler, submit the body. It gets a [`JobContext`] (input, a [`Progress`] reporter and a cancellation
//!    token) and returns JSON or a [`JobFailure`] (one sentence the user reads):
//!
//!    ```text
//!    let job = jobs.submit("film_export", Some(project), input, |ctx| async move {
//!        ctx.progress.set(0.1, "Rendering");
//!        tokio::select! {
//!            r = render(&ctx.input) => Ok(serde_json::to_value(r?)?),
//!            () = ctx.cancel.cancelled() => Err(JobFailure::new("Cancelled.")),
//!        }
//!    }).await?;
//!    ```
//!
//! # Guarantees
//!
//! - Every job is a row in `jobs` before its body runs; [`Jobs::start`] marks rows left queued or running by a previous
//!   run as failed (bodies are not resumed).
//! - At most `concurrency` bodies of a kind run at once; the rest wait queued. At most `max_pending` jobs are queued or
//!   running in total; beyond that [`Jobs::submit`] answers [`Error::Busy`].
//! - Cancel triggers the body's token, gives it [`CANCEL_GRACE`] to stop, then drops it; what it returns is discarded
//!   and the job ends `cancelled`. A body that runs past its kind's timeout is stopped the same way and fails. Either
//!   way the job's result is what the body last gave [`Partial`], if anything.
//! - A panic in a body fails that job only.
//! - An end that cannot be recorded because the database is away is tried again until it is, or until `cutroom` stops.
//!   Meanwhile the job shows as running and counts towards `max_pending`; its lane is free.
//! - The first end recorded for a job stands: a cancel that arrives as it finishes does not replace its result.
//! - Progress is written at most every [`PROGRESS_INTERVAL`].

use std::collections::HashMap;
use std::future::Future;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, PoisonError, RwLock};
use std::time::Duration;

use tokio::sync::{Semaphore, oneshot, watch};
use tokio_util::sync::CancellationToken;
use tokio_util::task::TaskTracker;
use uuid::Uuid;

use crate::store::jobs::JobOutcome;
pub use crate::store::jobs::{Job, JobFilter, JobState};
use crate::{Error, Page, PageRequest, Result, Store};

/// How long a cancelled body may take to stop by itself before it is dropped.
pub const CANCEL_GRACE: Duration = Duration::from_secs(5);
/// Shortest time between two progress writes of one job.
pub const PROGRESS_INTERVAL: Duration = Duration::from_millis(500);

/// The first and the longest pause between two tries to write what must not be lost.
const RETRY_FIRST: Duration = Duration::from_millis(200);
const RETRY_MAX: Duration = Duration::from_secs(10);
/// How often such a write may fail for another reason than a database that is away, such as a disk that is full.
const REFUSALS_MAX: u32 = 6;
/// The pauses between the tries once `cutroom` stops.
const LAST_PAUSES: [Duration; 2] = [Duration::from_millis(200), Duration::from_secs(1)];

/// A kind of job and its lane.
#[derive(Clone, Copy, Debug)]
pub struct JobKind {
    /// Stored name, for example `film_export`.
    pub name: &'static str,
    /// How many of this kind run at once (at least 1).
    pub concurrency: usize,
    /// Longest a body may run.
    pub timeout: Duration,
}

/// What a job body receives.
#[derive(Debug)]
pub struct JobContext {
    /// The job's public id.
    pub id: Uuid,
    /// The engine project, if the job has one.
    pub project: Option<String>,
    /// The input given to [`Jobs::submit`].
    pub input: serde_json::Value,
    /// Reports progress.
    pub progress: Progress,
    /// Keeps what the job has finished so far.
    pub partial: Partial,
    /// Cancelled when the user cancels the job or `cutroom` stops.
    pub cancel: CancellationToken,
}

/// Reports a job's progress; cheap to call often (writes are coalesced).
#[derive(Clone, Debug)]
pub struct Progress {
    tx: Arc<watch::Sender<(f64, Option<String>)>>,
}

impl Progress {
    /// Sets progress (0 to 1) and, optionally, a short line about the current step.
    pub fn set(&self, fraction: f64, message: impl Into<Option<String>>) {
        let message = message.into();
        self.tx.send_replace((fraction, message));
    }
}

/// What a job has finished so far. It is stored with the job's next progress report, so a restart keeps it, and it becomes the job's result when the job is cancelled, runs past its time or fails;
/// a job that succeeds answers with what its body returns.
#[derive(Clone, Debug, Default)]
pub struct Partial(Arc<Mutex<Option<serde_json::Value>>>);

impl Partial {
    /// Keeps `result` in place of the one kept before.
    pub fn set(&self, result: serde_json::Value) {
        *self.0.lock().unwrap_or_else(PoisonError::into_inner) = Some(result);
    }

    fn peek(&self) -> Option<serde_json::Value> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner).clone()
    }

    fn take(&self) -> Option<serde_json::Value> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner).take()
    }
}

/// Why a job body failed: one sentence the user reads.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct JobFailure(String);

impl JobFailure {
    /// A failure with this message.
    #[must_use]
    pub fn new(message: impl Into<String>) -> Self {
        Self(message.into())
    }

    /// The message.
    #[must_use]
    pub fn message(&self) -> &str {
        &self.0
    }
}

impl<E: std::error::Error> From<E> for JobFailure {
    fn from(error: E) -> Self {
        Self(error.to_string())
    }
}

/// Polls in a row that may go unanswered before a long job gives up.
pub const POLL_FAILURES: u32 = 6;

/// Counts a long job's unanswered polls, so that one missed answer does not end hours of work.
#[derive(Debug, Default)]
pub struct FailedPolls(u32);

impl FailedPolls {
    /// Takes one poll's outcome: `Ok(Some)` is an answer, which starts the count again; `Ok(None)` is a failure that
    /// is forgiven, after which the caller pauses and asks again.
    ///
    /// # Errors
    /// The poll's own error once [`POLL_FAILURES`] in a row went unanswered.
    pub fn take<T, E: std::fmt::Display>(
        &mut self,
        poll: std::result::Result<T, E>,
    ) -> std::result::Result<Option<T>, E> {
        match poll {
            Ok(answer) => {
                self.0 = 0;
                Ok(Some(answer))
            }
            Err(error) => {
                self.0 += 1;
                if self.0 >= POLL_FAILURES {
                    return Err(error);
                }
                tracing::warn!(%error, failed = self.0, "a poll went unanswered");
                Ok(None)
            }
        }
    }
}

#[derive(Clone)]
struct Lane {
    semaphore: Arc<Semaphore>,
    timeout: Duration,
}

struct Inner {
    store: Store,
    lanes: RwLock<HashMap<&'static str, Lane>>,
    running: Mutex<HashMap<Uuid, CancellationToken>>,
    tracker: TaskTracker,
    shutdown: CancellationToken,
    pending: AtomicUsize,
    max_pending: usize,
}

/// One of the `max_pending` places, given back when dropped.
struct Place(Arc<Inner>);

impl Place {
    fn take(inner: &Arc<Inner>) -> Option<Self> {
        let place = Self(Arc::clone(inner));
        (inner.pending.fetch_add(1, Ordering::AcqRel) < inner.max_pending).then_some(place)
    }
}

impl Drop for Place {
    fn drop(&mut self) {
        self.0.pending.fetch_sub(1, Ordering::AcqRel);
    }
}

/// The job runner. Cheap to clone.
#[derive(Clone)]
pub struct Jobs {
    inner: Arc<Inner>,
}

impl std::fmt::Debug for Jobs {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Jobs").field("pending", &self.inner.pending.load(Ordering::Relaxed)).finish_non_exhaustive()
    }
}

const STOPPED: &str = "cutroom stopped before the job finished.";

impl Jobs {
    /// Starts the runner and fails jobs a previous run left unfinished.
    ///
    /// # Errors
    /// [`Error::Db`] when the sweep fails.
    pub async fn start(store: Store, max_pending: usize) -> Result<Self> {
        let swept = store.fail_unfinished_jobs(STOPPED).await?;
        if swept > 0 {
            tracing::info!(swept, "failed jobs left unfinished by the previous run");
        }
        Ok(Self {
            inner: Arc::new(Inner {
                store,
                lanes: RwLock::new(HashMap::new()),
                running: Mutex::new(HashMap::new()),
                tracker: TaskTracker::new(),
                shutdown: CancellationToken::new(),
                pending: AtomicUsize::new(0),
                max_pending: max_pending.max(1),
            }),
        })
    }

    /// Registers (or replaces) a kind's lane.
    pub fn register(&self, kind: JobKind) {
        let lane = Lane { semaphore: Arc::new(Semaphore::new(kind.concurrency.max(1))), timeout: kind.timeout };
        self.inner.lanes.write().unwrap_or_else(PoisonError::into_inner).insert(kind.name, lane);
    }

    /// Stores a queued job and runs `body` when its lane has room.
    ///
    /// # Errors
    /// [`Error::UnknownJobKind`] for an unregistered kind, [`Error::Busy`] when `max_pending` jobs are already
    /// queued or running, [`Error::Db`].
    pub async fn submit<F, Fut>(
        &self,
        kind: &str,
        project: Option<String>,
        input: serde_json::Value,
        body: F,
    ) -> Result<Job>
    where
        F: FnOnce(JobContext) -> Fut + Send + 'static,
        Fut: Future<Output = std::result::Result<serde_json::Value, JobFailure>> + Send + 'static,
    {
        let lane = self
            .inner
            .lanes
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .get(kind)
            .cloned()
            .ok_or_else(|| Error::UnknownJobKind(kind.to_owned()))?;
        if self.inner.shutdown.is_cancelled() {
            return Err(Error::Busy("cutroom is stopping"));
        }
        let place = Place::take(&self.inner).ok_or(Error::Busy("too many jobs are waiting"))?;
        let kind = kind.to_owned();
        let (stored, answer) = oneshot::channel();
        // The row and the run are one task: the caller may be dropped at its await (a client that disconnects), which
        // must not leave a queued row that nothing runs.
        self.inner.tracker.spawn(async move {
            let inner = Arc::clone(&place.0);
            let id = Uuid::new_v4();
            let (key, job) = match inner.store.insert_job(id, kind, project.clone(), input.clone()).await {
                Ok(inserted) => inserted,
                Err(e) => {
                    stored.send(Err(e)).ok();
                    // A commit whose answer was lost has left the row, and nothing will run it. The place is kept until
                    // that is settled, which bounds how many are at it.
                    keep_trying(&inner, id, "remove a job that was not started", || inner.store.discard_job(id)).await;
                    return;
                }
            };
            let job_token = inner.shutdown.child_token();
            inner.running.lock().unwrap_or_else(PoisonError::into_inner).insert(id, job_token.clone());
            stored.send(Ok(job)).ok();
            let ctx_parts = (id, project, input);
            let outcome = execute(&inner, key, &lane, job_token, ctx_parts, body).await;
            // Hours of work must not be lost to a database that is away.
            let recorded =
                keep_trying(&inner, id, "record how a job ended", || inner.store.finish_job(key, outcome.clone()))
                    .await;
            if let Some(None) = recorded {
                tracing::debug!(job = %id, "the job had already ended");
            }
            inner.running.lock().unwrap_or_else(PoisonError::into_inner).remove(&id);
        });
        // The sender goes unused only when the runtime ends under the task.
        answer.await.unwrap_or(Err(Error::Busy("cutroom is stopping")))
    }

    /// A job by public id.
    ///
    /// # Errors
    /// [`Error::NotFound`].
    pub async fn get(&self, id: Uuid) -> Result<Job> {
        Ok(self.inner.store.job(id).await?.1)
    }

    /// Jobs newest first.
    ///
    /// # Errors
    /// [`Error::Invalid`] for an unknown cursor.
    pub async fn list(&self, filter: JobFilter, page: PageRequest) -> Result<Page<Job>> {
        self.inner.store.list_jobs(filter, page).await
    }

    /// Asks a job to stop. Answers the job as it is now; it ends `cancelled` shortly after.
    ///
    /// # Errors
    /// [`Error::NotFound`]; [`Error::Conflict`] when the job has already finished.
    pub async fn cancel(&self, id: Uuid) -> Result<Job> {
        let (key, job) = self.inner.store.job(id).await?;
        if job.state.is_finished() {
            return Err(already_finished());
        }
        let token = self.inner.running.lock().unwrap_or_else(PoisonError::into_inner).get(&id).cloned();
        if let Some(token) = token {
            token.cancel();
            Ok(job)
        } else {
            let cancelled = JobOutcome { state: JobState::Cancelled, result: None, error: None };
            self.inner.store.finish_job(key, cancelled).await?.ok_or_else(already_finished)
        }
    }

    /// Cancels every job and waits up to `grace` for them to record how they ended.
    pub async fn shutdown(&self, grace: Duration) {
        self.inner.shutdown.cancel();
        self.inner.tracker.close();
        if tokio::time::timeout(grace, self.inner.tracker.wait()).await.is_err() {
            tracing::warn!("some jobs did not stop in time; the next start marks them failed");
        }
    }
}

/// Repeats `write` until it works: for as long as the database is away, [`REFUSALS_MAX`] times when it fails for another
/// reason, and only [`LAST_PAUSES`] more once `cutroom` stops. `None` when it gave up; the next start then marks the job
/// failed, if its row is there.
async fn keep_trying<T, F>(inner: &Inner, id: Uuid, what: &'static str, write: impl Fn() -> F) -> Option<T>
where
    F: Future<Output = Result<T>>,
{
    let mut pause = RETRY_FIRST;
    let mut refusals = 0;
    let mut last = LAST_PAUSES.into_iter();
    loop {
        let error = match write().await {
            Ok(done) => return Some(done),
            Err(error) => error,
        };
        if !matches!(error, Error::Busy(_)) {
            refusals += 1;
        }
        let stopping = inner.shutdown.is_cancelled();
        let next = if stopping { last.next() } else { Some(pause) };
        let Some(wait) = next.filter(|_| refusals < REFUSALS_MAX) else {
            tracing::error!(%error, job = %id, "could not {what}; it is left for the next start");
            return None;
        };
        tracing::warn!(%error, job = %id, "could not {what}; trying again");
        tokio::select! {
            () = tokio::time::sleep(wait) => {}
            () = inner.shutdown.cancelled(), if !stopping => {}
        }
        pause = (pause * 3).min(RETRY_MAX);
    }
}

fn already_finished() -> Error {
    Error::Conflict("the job has already finished".into())
}

fn failed(message: impl Into<String>) -> JobOutcome {
    JobOutcome { state: JobState::Failed, result: None, error: Some(message.into()) }
}

fn stopped(inner: &Inner) -> JobOutcome {
    if inner.shutdown.is_cancelled() {
        failed(STOPPED)
    } else {
        JobOutcome { state: JobState::Cancelled, result: None, error: None }
    }
}

async fn execute<F, Fut>(
    inner: &Inner,
    key: i64,
    lane: &Lane,
    token: CancellationToken,
    (id, project, input): (Uuid, Option<String>, serde_json::Value),
    body: F,
) -> JobOutcome
where
    F: FnOnce(JobContext) -> Fut + Send + 'static,
    Fut: Future<Output = std::result::Result<serde_json::Value, JobFailure>> + Send + 'static,
{
    let permit = tokio::select! {
        biased;
        () = token.cancelled() => return stopped(inner),
        permit = Arc::clone(&lane.semaphore).acquire_owned() => match permit {
            Ok(p) => p,
            Err(_) => return failed("the job lane was closed."),
        },
    };
    match inner.store.set_job_running(key).await {
        Ok(true) => {}
        // Cancelled in the row before its token was known. That end is recorded; this one will not replace it.
        Ok(false) => return stopped(inner),
        Err(e) => return failed(format!("could not start: {e}")),
    }
    let (tx, rx) = watch::channel((0.0, None));
    let partial = Partial::default();
    let flusher = tokio::spawn(flush_progress(inner.store.clone(), key, rx, partial.clone()));
    let ctx = JobContext {
        id,
        project,
        input,
        progress: Progress { tx: Arc::new(tx) },
        partial: partial.clone(),
        cancel: token.clone(),
    };
    let mut handle = tokio::spawn(body(ctx));
    let mut outcome = tokio::select! {
        joined = &mut handle => match joined {
            Ok(Ok(result)) if !token.is_cancelled() => {
                JobOutcome { state: JobState::Succeeded, result: Some(result), error: None }
            }
            Ok(_) if token.is_cancelled() => stopped(inner),
            Ok(Err(failure)) => failed(failure.0),
            Ok(Ok(_)) => stopped(inner),
            Err(e) => {
                tracing::error!(job = %id, error = %e, "job body panicked or was aborted");
                failed("the job stopped unexpectedly.")
            }
        },
        () = token.cancelled() => {
            wind_down(&mut handle).await;
            stopped(inner)
        }
        () = tokio::time::sleep(lane.timeout) => {
            // The body hears of it first, to remove its part files and release what it holds elsewhere.
            token.cancel();
            wind_down(&mut handle).await;
            failed(format!("the job took longer than {} minutes.", lane.timeout.as_secs().div_ceil(60)))
        }
    };
    drop(permit);
    if outcome.state != JobState::Succeeded {
        outcome.result = partial.take();
    }
    if tokio::time::timeout(PROGRESS_INTERVAL * 4, flusher).await.is_err() {
        tracing::warn!(job = %id, "progress writer did not stop in time");
    }
    outcome
}

/// Gives a cancelled body [`CANCEL_GRACE`] to stop by itself, then drops it.
async fn wind_down<T>(body: &mut tokio::task::JoinHandle<T>) {
    if tokio::time::timeout(CANCEL_GRACE, &mut *body).await.is_err() {
        body.abort();
    }
}

async fn flush_progress(store: Store, key: i64, mut rx: watch::Receiver<(f64, Option<String>)>, partial: Partial) {
    while rx.changed().await.is_ok() {
        let (fraction, message) = rx.borrow_and_update().clone();
        if let Err(e) = store.set_job_progress(key, fraction, message, partial.peek()).await {
            tracing::warn!(error = %e, "could not record job progress");
        }
        tokio::time::sleep(PROGRESS_INTERVAL).await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::test_support::{self, Fault};

    async fn jobs(max_pending: usize) -> (Jobs, tempfile::TempDir) {
        let (store, dir) = test_support::store().await;
        let jobs = Jobs::start(store, max_pending).await.unwrap();
        jobs.register(JobKind { name: "k", concurrency: 1, timeout: Duration::from_secs(30) });
        (jobs, dir)
    }

    async fn wait_finished(jobs: &Jobs, id: Uuid) -> Job {
        let mut job = jobs.get(id).await.unwrap();
        // Longer than CANCEL_GRACE: a body that ignores its token lives that long.
        for _ in 0..800 {
            if job.state.is_finished() {
                break;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
            job = jobs.get(id).await.unwrap();
        }
        assert!(job.state.is_finished(), "job {id} did not finish");
        job
    }

    #[test]
    fn polls_are_forgiven_until_six_in_a_row_go_unanswered() {
        let mut polls = FailedPolls::default();
        for _ in 1..POLL_FAILURES {
            assert_eq!(polls.take::<(), _>(Err("no answer")), Ok(None));
        }
        assert_eq!(polls.take::<_, &str>(Ok(7)), Ok(Some(7)), "an answer starts the count again");
        for _ in 1..POLL_FAILURES {
            assert_eq!(polls.take::<(), _>(Err("no answer")), Ok(None));
        }
        assert_eq!(polls.take::<(), _>(Err("gone")), Err("gone"));
    }

    #[tokio::test]
    async fn a_job_succeeds_with_its_result() {
        let (jobs, _dir) = jobs(8).await;
        let job = jobs
            .submit("k", Some("p".into()), serde_json::json!({ "n": 2 }), |ctx| async move {
                ctx.progress.set(0.5, Some("half".to_owned()));
                Ok(serde_json::json!({ "double": ctx.input["n"].as_i64().unwrap_or(0) * 2 }))
            })
            .await
            .unwrap();
        assert_eq!(job.state, JobState::Queued);
        let done = wait_finished(&jobs, job.id).await;
        assert_eq!(done.state, JobState::Succeeded);
        assert_eq!(done.result, Some(serde_json::json!({ "double": 4 })));
        assert!((done.progress - 1.0).abs() < f64::EPSILON);
    }

    #[tokio::test]
    async fn failures_and_panics_fail_only_their_job() {
        let (jobs, _dir) = jobs(8).await;
        let failing = jobs
            .submit("k", None, serde_json::Value::Null, |_| async { Err(JobFailure::new("Hearth is not reachable.")) })
            .await
            .unwrap();
        let panicking = jobs
            .submit("k", None, serde_json::Value::Null, |ctx| async move {
                assert!(ctx.input.is_object(), "the body panics");
                Ok(serde_json::Value::Null)
            })
            .await
            .unwrap();
        let after = jobs.submit("k", None, serde_json::Value::Null, |_| async { Ok(1.into()) }).await.unwrap();
        assert_eq!(wait_finished(&jobs, failing.id).await.error.as_deref(), Some("Hearth is not reachable."));
        assert_eq!(wait_finished(&jobs, panicking.id).await.state, JobState::Failed);
        assert_eq!(wait_finished(&jobs, after.id).await.state, JobState::Succeeded);
    }

    #[tokio::test]
    async fn cancel_stops_a_running_job_and_a_queued_one() {
        let (jobs, _dir) = jobs(8).await;
        let running = jobs
            .submit("k", None, serde_json::Value::Null, |ctx| async move {
                ctx.cancel.cancelled().await;
                Ok(serde_json::json!("discarded"))
            })
            .await
            .unwrap();
        let queued = jobs.submit("k", None, serde_json::Value::Null, |_| async { Ok(1.into()) }).await.unwrap();
        jobs.cancel(queued.id).await.unwrap();
        jobs.cancel(running.id).await.unwrap();
        let running = wait_finished(&jobs, running.id).await;
        assert_eq!(running.state, JobState::Cancelled);
        assert_eq!(running.result, None);
        assert_eq!(wait_finished(&jobs, queued.id).await.state, JobState::Cancelled);
        assert!(matches!(jobs.cancel(running.id).await, Err(Error::Conflict(_))));
    }

    /// A cancel can reach the row before the runner has the job's token.
    #[tokio::test]
    async fn a_job_whose_row_was_cancelled_never_runs() {
        let (jobs, _dir) = jobs(8).await;
        let running = jobs
            .submit("k", None, serde_json::Value::Null, |ctx| async move {
                ctx.cancel.cancelled().await;
                Ok(serde_json::Value::Null)
            })
            .await
            .unwrap();
        let ran = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let flag = Arc::clone(&ran);
        let queued = jobs
            .submit("k", None, serde_json::Value::Null, |_| async move {
                flag.store(true, Ordering::SeqCst);
                Ok(1.into())
            })
            .await
            .unwrap();
        jobs.inner.running.lock().unwrap().remove(&queued.id);
        jobs.cancel(queued.id).await.unwrap();
        jobs.cancel(running.id).await.unwrap();
        wait_finished(&jobs, running.id).await;
        jobs.shutdown(Duration::from_secs(5)).await;
        assert!(!ran.load(Ordering::SeqCst), "the body of a cancelled job ran");
        assert_eq!(jobs.get(queued.id).await.unwrap().state, JobState::Cancelled);
    }

    #[tokio::test]
    async fn an_end_the_database_refuses_at_first_is_recorded_once_it_can_be() {
        let (jobs, _dir) = jobs(8).await;
        let sql = |sql: &'static str| jobs.inner.store.execute(sql);
        sql("CREATE TRIGGER refuse BEFORE UPDATE ON jobs WHEN NEW.state = 'succeeded' \
             BEGIN SELECT RAISE(ABORT, 'disk full'); END")
        .await
        .unwrap();
        let (ended, end) = oneshot::channel();
        let job = jobs
            .submit("k", None, serde_json::Value::Null, |_| async {
                ended.send(()).ok();
                Ok(serde_json::json!("kept"))
            })
            .await
            .unwrap();
        end.await.unwrap();
        // Long enough for the first try to be refused.
        tokio::time::sleep(Duration::from_millis(50)).await;
        assert_eq!(jobs.get(job.id).await.unwrap().state, JobState::Running);
        sql("DROP TRIGGER refuse").await.unwrap();
        let done = wait_finished(&jobs, job.id).await;
        assert_eq!((done.state, done.result), (JobState::Succeeded, Some(serde_json::json!("kept"))));
    }

    /// Starts a job that waits for its turn to end, and ends it while the database is down.
    async fn ended_during_an_outage(jobs: &Jobs) -> Uuid {
        let (end, ends) = oneshot::channel::<()>();
        let (started, running) = oneshot::channel();
        let job = jobs
            .submit("k", None, serde_json::Value::Null, |_| async {
                started.send(()).ok();
                ends.await.ok();
                Ok(serde_json::json!("kept"))
            })
            .await
            .unwrap();
        running.await.unwrap();
        jobs.inner.store.fail_with(Fault::Down);
        end.send(()).unwrap();
        job.id
    }

    #[tokio::test(start_paused = true)]
    async fn an_end_is_recorded_after_a_long_outage_and_the_lane_is_free_meanwhile() {
        let (jobs, _dir) = jobs(8).await;
        let id = ended_during_an_outage(&jobs).await;
        tokio::time::sleep(Duration::from_secs(3600)).await;
        let lane = jobs.inner.lanes.read().unwrap()["k"].semaphore.clone();
        assert_eq!(lane.available_permits(), 1, "a job that has ended keeps the others of its kind waiting");
        jobs.inner.store.fail_with(Fault::None);
        tokio::time::sleep(RETRY_MAX * 2).await;
        let done = jobs.get(id).await.unwrap();
        assert_eq!((done.state, done.result), (JobState::Succeeded, Some(serde_json::json!("kept"))));
    }

    #[tokio::test(start_paused = true)]
    async fn an_end_that_cannot_be_recorded_does_not_hold_up_the_stop() {
        let (jobs, _dir) = jobs(8).await;
        ended_during_an_outage(&jobs).await;
        tokio::time::sleep(Duration::from_secs(1)).await;
        let stopping = tokio::time::Instant::now();
        jobs.shutdown(Duration::from_secs(10)).await;
        assert!(stopping.elapsed() < Duration::from_secs(3), "{:?}", stopping.elapsed());
        assert!(jobs.inner.tracker.is_empty(), "a job is still trying");
    }

    /// The commit went through and its answer did not: the submit fails, so nothing may be left waiting to run.
    #[tokio::test(start_paused = true)]
    async fn a_submit_whose_answer_was_lost_leaves_no_job() {
        let (jobs, _dir) = jobs(1).await;
        jobs.inner.store.fail_with(Fault::AnswerLost);
        let lost = jobs.submit("k", None, serde_json::Value::Null, |_| async { Ok(1.into()) }).await;
        assert!(matches!(lost, Err(Error::Busy(_))), "{lost:?}");
        tokio::time::sleep(Duration::from_secs(60)).await;
        jobs.inner.store.fail_with(Fault::None);
        tokio::time::sleep(RETRY_MAX * 2).await;
        let left = jobs.list(JobFilter::default(), PageRequest::first()).await.unwrap().items;
        assert_eq!(left, [], "a queued job that nothing runs");
        jobs.submit("k", None, serde_json::Value::Null, |_| async { Ok(1.into()) }).await.expect("its place is kept");
    }

    #[tokio::test]
    async fn the_queue_is_bounded_and_kinds_must_be_registered() {
        let (jobs, _dir) = jobs(1).await;
        let held = jobs
            .submit("k", None, serde_json::Value::Null, |ctx| async move {
                ctx.cancel.cancelled().await;
                Ok(serde_json::Value::Null)
            })
            .await
            .unwrap();
        let full = jobs.submit("k", None, serde_json::Value::Null, |_| async { Ok(1.into()) }).await;
        assert!(matches!(full, Err(Error::Busy(_))));
        let unknown = jobs.submit("nope", None, serde_json::Value::Null, |_| async { Ok(1.into()) }).await;
        assert!(matches!(unknown, Err(Error::UnknownJobKind(_))));
        jobs.shutdown(Duration::from_secs(5)).await;
        let held = jobs.get(held.id).await.unwrap();
        assert_eq!(held.state, JobState::Failed);
        assert_eq!(held.error.as_deref(), Some(STOPPED));
    }

    /// A client that disconnects during the submit makes axum drop the handler, and this future with it.
    #[tokio::test]
    async fn a_submit_dropped_part_way_still_runs_its_job_and_frees_its_place() {
        let (jobs, _dir) = jobs(1).await;
        let mut submit =
            Box::pin(jobs.submit("k", None, serde_json::Value::Null, |_| async { Ok(serde_json::json!("ran")) }));
        tokio::select! {
            biased;
            _ = &mut submit => panic!("the submit ended at its first poll"),
            () = std::future::ready(()) => {}
        }
        drop(submit);
        let next = tokio::time::timeout(Duration::from_secs(5), async {
            loop {
                match jobs.submit("k", None, serde_json::Value::Null, |_| async { Ok(1.into()) }).await {
                    Err(Error::Busy(_)) => tokio::time::sleep(Duration::from_millis(10)).await,
                    other => break other.unwrap(),
                }
            }
        })
        .await
        .expect("the dropped submit kept its place in the queue");
        wait_finished(&jobs, next.id).await;
        let rows = jobs.list(JobFilter::default(), PageRequest::first()).await.unwrap().items;
        assert_eq!(rows.len(), 2);
        assert!(rows.iter().all(|job| job.state == JobState::Succeeded), "{rows:?}");
    }

    #[tokio::test]
    async fn a_job_past_its_timeout_is_told_to_stop_before_it_is_dropped() {
        let (jobs, _dir) = jobs(8).await;
        jobs.register(JobKind { name: "slow", concurrency: 1, timeout: Duration::from_millis(50) });
        let (tidied, seen) = tokio::sync::oneshot::channel();
        let job = jobs
            .submit("slow", None, serde_json::Value::Null, |ctx| async move {
                ctx.cancel.cancelled().await;
                // Stands for what a body does on cancel: remove its part file, release its render.
                let _ = tidied.send(());
                Ok(serde_json::Value::Null)
            })
            .await
            .unwrap();
        seen.await.expect("the body was dropped before it could tidy up");
        let done = wait_finished(&jobs, job.id).await;
        assert_eq!(done.state, JobState::Failed);
        assert!(done.error.unwrap_or_default().contains("longer than"));
    }

    #[tokio::test]
    async fn a_job_that_does_not_succeed_keeps_what_it_had_finished() {
        let (jobs, _dir) = jobs(8).await;
        jobs.register(JobKind { name: "slow", concurrency: 1, timeout: Duration::from_millis(50) });
        let until_told = |ctx: JobContext| async move {
            ctx.partial.set(serde_json::json!(["a"]));
            ctx.partial.set(serde_json::json!(["a", "b"]));
            ctx.cancel.cancelled().await;
            Ok(serde_json::json!("discarded"))
        };
        let cancelled = jobs.submit("k", None, serde_json::Value::Null, until_told).await.unwrap();
        while jobs.get(cancelled.id).await.unwrap().state != JobState::Running {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        jobs.cancel(cancelled.id).await.unwrap();
        let timed_out = jobs.submit("slow", None, serde_json::Value::Null, until_told).await.unwrap();
        let failing = |ctx: JobContext| async move {
            ctx.partial.set(serde_json::json!(["a", "b"]));
            Err(JobFailure::new("The third did not work."))
        };
        let failed = jobs.submit("k", None, serde_json::Value::Null, failing).await.unwrap();
        for (id, state) in
            [(cancelled.id, JobState::Cancelled), (timed_out.id, JobState::Failed), (failed.id, JobState::Failed)]
        {
            let job = wait_finished(&jobs, id).await;
            assert_eq!((job.state, job.result), (state, Some(serde_json::json!(["a", "b"]))));
        }
    }

    #[tokio::test]
    async fn what_a_running_job_has_finished_is_stored_with_its_progress() {
        let (jobs, _dir) = jobs(8).await;
        let sent = |ctx: JobContext| async move {
            ctx.partial.set(serde_json::json!({"op_job_id": "j1"}));
            ctx.progress.set(0.5, None);
            ctx.cancel.cancelled().await;
            Ok(serde_json::Value::Null)
        };
        let job = jobs.submit("k", None, serde_json::Value::Null, sent).await.unwrap();
        let kept = async {
            loop {
                if let Some(result) = jobs.get(job.id).await.unwrap().result {
                    return result;
                }
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
        };
        let kept = tokio::time::timeout(Duration::from_secs(5), kept).await.expect("nothing was stored");
        assert_eq!(kept, serde_json::json!({"op_job_id": "j1"}));
        jobs.cancel(job.id).await.unwrap();
    }

    #[tokio::test]
    async fn a_job_past_its_timeout_fails() {
        let (jobs, _dir) = jobs(8).await;
        jobs.register(JobKind { name: "slow", concurrency: 1, timeout: Duration::from_millis(50) });
        let job = jobs
            .submit("slow", None, serde_json::Value::Null, |_| async {
                tokio::time::sleep(Duration::from_secs(60)).await;
                Ok(serde_json::Value::Null)
            })
            .await
            .unwrap();
        let done = wait_finished(&jobs, job.id).await;
        assert_eq!(done.state, JobState::Failed);
        assert!(done.error.unwrap_or_default().contains("longer than"));
    }
}
