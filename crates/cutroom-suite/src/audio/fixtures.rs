//! A fake engine on loopback for tests, here and in the crates that use this one: it speaks the real contract, answers
//! what it was told to, and remembers what it was asked.

use std::collections::{HashMap, VecDeque};
use std::io;
use std::path::Path;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use cutroom_core::Secret;
use futures_util::{StreamExt, stream};
use sha2::{Digest, Sha256};
use tonic::codegen::BoxStream;
use tonic::transport::Server;
use tonic::transport::server::TcpIncoming;
use tonic::{Code, Request, Response, Status};
use tonic_types::{ErrorDetails, StatusExt};

use super::proto::admin_service_server::{AdminService, AdminServiceServer};
use super::proto::jobs_service_server::{JobsService, JobsServiceServer};
use super::proto::media_service_server::{MediaService, MediaServiceServer};
use super::proto::{
    AudioPart, CancelRequest, CancelResponse, CapabilityStatus, CapacityRequest, CapacityResponse, CollectRequest,
    CollectResponse, ContractVersion, DenoiseRequest, DenoiseResponse, DiarizeRecord, GetRequest, GetResponse,
    JobEvent, JobResult, ListModelSetsRequest, ListModelSetsResponse, LoudnessRequest, LoudnessResponse, ModelSetState,
    ModelSetStatus, SeparateRequest, SeparateResponse, Source, SubmitRequest, SubmitResponse, job_event, source,
};
use super::{EngineConfig, Share};

/// Where the engine says the shared folder is.
const SCRATCH: &str = "/scratch/cutroom";

/// A refusal with its details, as an engine gives it.
#[derive(Clone, Debug)]
pub struct Refusal {
    /// Its status code.
    pub code: Code,
    /// The name of its reason in the contract.
    pub reason: String,
    /// The name of what to do with it; `None` from an engine before contract 1.23.
    pub action: Option<String>,
    /// The wait it names; zero names none.
    pub wait: Duration,
}

impl Refusal {
    fn status(self) -> Status {
        let action = self.action.map(|action| ("action".to_owned(), action));
        let mut details = ErrorDetails::with_error_info(self.reason, "ot-engine.v1", HashMap::from_iter(action));
        if !self.wait.is_zero() {
            details.set_retry_info(Some(self.wait));
        }
        Status::with_error_details(self.code, "refused", details)
    }
}

/// How the fake answers its next `Submit`, `Denoise` or `Separate`.
#[derive(Clone, Debug)]
pub enum Reply {
    /// Busy, for this long.
    Busy(Duration),
    /// A file begun, some progress, and then this refusal.
    Interrupted(Refusal),
    /// These events of a job, and then this refusal as the end of the stream.
    Ended(Vec<job_event::Kind>, Refusal),
    /// Refused with this code and message.
    Refused(Code, String),
    /// Refused with these details, before the stream.
    Reason(Refusal),
    /// These events of a job, and then the end of the stream.
    Events(Vec<job_event::Kind>),
    /// These bytes as the finished file.
    File(Vec<u8>),
    /// Taken, and then nothing.
    Silence,
}

/// One call the fake took.
#[derive(Clone, Debug, Default)]
pub struct Call {
    /// The method, such as `Submit`.
    pub method: &'static str,
    /// The `authorization` it came with.
    pub authorization: Option<String>,
    /// The job it was about.
    pub job_id: String,
    /// What the file it named held at that moment.
    pub sound: Option<Vec<u8>>,
    /// The request of a `Submit`.
    pub submit: Option<SubmitRequest>,
    /// The priority it asked for.
    pub priority: i32,
    /// The request of a `Separate`.
    pub separate: Option<SeparateRequest>,
}

/// The seed it says it drew for a separation that named none.
pub const DRAWN_SEED: u64 = 4242;

/// What the fake says of itself, and its answers to come.
#[derive(Debug)]
pub struct Script {
    /// The features it lists.
    pub features: Vec<String>,
    /// The capabilities that are not on: name, state, reason.
    pub off: Vec<(String, String, String)>,
    /// The major version of its contract.
    pub major: u32,
    /// The secret it takes; any when `None`.
    pub secret: Option<String>,
    /// Without it `Capacity` is not implemented, as on an engine older than the contract.
    pub capacity: bool,
    /// Answers in order; the last one is repeated.
    pub replies: VecDeque<Reply>,
    /// What `Get` answers for any job; not known when empty.
    pub known: Vec<job_event::Kind>,
    /// The model sets it says are installed.
    pub installed: Vec<String>,
    /// Those of them it does not serve: name, reason.
    pub unserved: Vec<(String, String)>,
}

impl Default for Script {
    fn default() -> Self {
        Self {
            features: Vec::new(),
            off: Vec::new(),
            major: 1,
            secret: None,
            capacity: true,
            replies: VecDeque::new(),
            known: Vec::new(),
            installed: Vec::new(),
            unserved: Vec::new(),
        }
    }
}

#[derive(Debug)]
struct State {
    script: Mutex<Script>,
    calls: Mutex<Vec<Call>>,
    share: tempfile::TempDir,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The fake engine. It stops when this is dropped.
#[derive(Debug)]
pub struct FakeEngine {
    /// Its gRPC address.
    pub grpc_url: String,
    state: Arc<State>,
    server: tokio::task::JoinHandle<()>,
}

impl Drop for FakeEngine {
    fn drop(&mut self) {
        self.server.abort();
    }
}

impl FakeEngine {
    /// Starts one that lists `features`.
    ///
    /// # Errors
    /// When no port or folder can be had.
    pub fn start(features: &[&str]) -> io::Result<Self> {
        let script = Script { features: features.iter().map(|&f| f.to_owned()).collect(), ..Script::default() };
        let state =
            Arc::new(State { script: Mutex::new(script), calls: Mutex::default(), share: tempfile::tempdir()? });
        let incoming = TcpIncoming::bind(([127, 0, 0, 1], 0).into())?;
        let grpc_url = format!("http://{}", incoming.local_addr()?);
        let service = Service(Arc::clone(&state));
        let router = Server::builder()
            .add_service(AdminServiceServer::new(service.clone()))
            .add_service(JobsServiceServer::new(service.clone()))
            .add_service(MediaServiceServer::new(service));
        let server = tokio::spawn(async move {
            // Ends with the test; an error shows there as a lost connection.
            let _ = router.serve_with_incoming(incoming).await;
        });
        Ok(Self { grpc_url, state, server })
    }

    /// What it says and answers, to be changed.
    #[must_use]
    pub fn script(&self) -> impl std::ops::DerefMut<Target = Script> + '_ {
        lock(&self.state.script)
    }

    /// Sets its answers, in order.
    pub fn answer(&self, replies: impl IntoIterator<Item = Reply>) {
        self.script().replies = replies.into_iter().collect();
    }

    /// How to reach it with the engine's own secret; nothing answers at the HTTP address.
    #[must_use]
    pub fn config(&self) -> EngineConfig {
        EngineConfig {
            http_url: "http://127.0.0.1:1".into(),
            grpc_url: Some(self.grpc_url.clone()),
            client: None,
            key: Some(Secret::new("s")),
            secret_file: None,
            share: Some(Share { local: self.share().to_owned(), engine: SCRATCH.into() }),
        }
    }

    /// The shared folder.
    #[must_use]
    pub fn share(&self) -> &Path {
        self.state.share.path()
    }

    /// The files in the shared folder now.
    ///
    /// # Errors
    /// When it cannot be read.
    pub fn shared_files(&self) -> io::Result<usize> {
        Ok(std::fs::read_dir(self.share())?.count())
    }

    /// Every call so far but the questions about the engine itself (`Capacity`, `ListModelSets`).
    #[must_use]
    pub fn calls(&self) -> Vec<Call> {
        let asked = |call: &&Call| !matches!(call.method, "Capacity" | "ListModelSets");
        lock(&self.state.calls).iter().filter(asked).cloned().collect()
    }

    /// The methods of [`Self::calls`].
    #[must_use]
    pub fn methods(&self) -> Vec<&'static str> {
        self.calls().iter().map(|call| call.method).collect()
    }
}

/// A finished job with these speakers' turns.
#[must_use]
pub fn turns(turns: &[(f64, f64, &str)]) -> job_event::Kind {
    let record =
        |&(start_s, end_s, speaker): &(f64, f64, &str)| DiarizeRecord { start_s, end_s, speaker: speaker.into() };
    let diarize_records = turns.iter().map(record).collect();
    job_event::Kind::Result(Box::new(JobResult { diarize_records, ..JobResult::default() }))
}

#[derive(Clone)]
struct Service(Arc<State>);

fn busy(wait: Duration) -> Status {
    let details = ErrorDetails::with_retry_info(Some(wait));
    Status::with_error_details(Code::ResourceExhausted, "the queue is full", details)
}

impl Service {
    fn take<T>(&self, request: &Request<T>, mut call: Call, source: Option<&Source>) -> Result<(), Status> {
        let sent = request.metadata().get("authorization").and_then(|value| value.to_str().ok()).map(str::to_owned);
        let allowed =
            lock(&self.0.script).secret.as_ref().is_none_or(|secret| sent == Some(format!("Bearer {secret}")));
        call.authorization = sent;
        call.sound = source.and_then(|source| match &source.location {
            Some(source::Location::ScratchPath(path)) => {
                std::fs::read(self.0.share.path().join(path.strip_prefix(SCRATCH)?.trim_start_matches('/'))).ok()
            }
            _ => None,
        });
        lock(&self.0.calls).push(call);
        if allowed { Ok(()) } else { Err(Status::unauthenticated("unknown secret")) }
    }

    fn reply(&self) -> Result<Reply, Status> {
        let mut script = lock(&self.0.script);
        let reply = if script.replies.len() > 1 { script.replies.pop_front() } else { script.replies.front().cloned() };
        match reply.ok_or_else(|| Status::internal("the test gave no answer"))? {
            Reply::Busy(wait) => Err(busy(wait)),
            Reply::Refused(code, message) => Err(Status::new(code, message)),
            Reply::Reason(refusal) => Err(refusal.status()),
            reply => Ok(reply),
        }
    }

    /// The reply as a stream of files' parts: some progress, two chunks and the totals.
    fn file<T: Send + 'static>(
        &self,
        part: impl Fn(Option<f64>, Vec<u8>, bool, u64, String) -> T,
    ) -> Result<BoxStream<T>, Status> {
        let bytes = match self.reply()? {
            Reply::File(bytes) => bytes,
            Reply::Interrupted(refusal) => {
                let begun = part(Some(0.1), Vec::new(), false, 0, String::new());
                let half = part(None, b"half".to_vec(), false, 0, String::new());
                return Ok(stream::iter([Ok(begun), Ok(half), Err(refusal.status())]).boxed());
            }
            _ => return Ok(stream::pending().boxed()),
        };
        let sum = Sha256::digest(&bytes).iter().map(|byte| format!("{byte:02x}")).collect::<Vec<_>>().concat();
        let size = bytes.len() as u64;
        let (first, second) = bytes.split_at(bytes.len() / 2);
        let parts = [
            part(Some(0.5), Vec::new(), false, 0, String::new()),
            part(None, first.to_vec(), false, 0, String::new()),
            part(None, second.to_vec(), true, size, sum),
        ];
        Ok(stream::iter(parts.map(Ok)).boxed())
    }
}

fn events<T: Send + 'static>(kinds: Vec<job_event::Kind>, wrap: fn(JobEvent) -> T) -> BoxStream<T> {
    stream::iter(kinds).map(move |kind| Ok(wrap(JobEvent { kind: Some(kind) }))).boxed()
}

#[tonic::async_trait]
impl AdminService for Service {
    async fn capacity(&self, request: Request<CapacityRequest>) -> Result<Response<CapacityResponse>, Status> {
        self.take(&request, Call { method: "Capacity", ..Call::default() }, None)?;
        let script = lock(&self.0.script);
        if !script.capacity {
            return Err(Status::unimplemented("Capacity"));
        }
        let off = script.off.iter().cloned();
        Ok(Response::new(CapacityResponse {
            contract_version: Some(ContractVersion { major: script.major, minor: 23 }),
            features: script.features.clone(),
            engine_version: "0.8.0".into(),
            capabilities: off
                .map(|(name, state, reason)| CapabilityStatus { name, state, reason, ..CapabilityStatus::default() })
                .collect(),
            ..CapacityResponse::default()
        }))
    }

    async fn list_model_sets(
        &self,
        request: Request<ListModelSetsRequest>,
    ) -> Result<Response<ListModelSetsResponse>, Status> {
        self.take(&request, Call { method: "ListModelSets", ..Call::default() }, None)?;
        let script = lock(&self.0.script);
        let off = |name: &String| script.unserved.iter().find(|(set, _)| set == name).map(|(_, why)| why.clone());
        let set = |name: &String| ModelSetStatus {
            name: name.clone(),
            state: ModelSetState::Installed.into(),
            off_reason: off(name).unwrap_or_default(),
            ..ModelSetStatus::default()
        };
        let sets = script.installed.iter().map(set).collect();
        Ok(Response::new(ListModelSetsResponse { sets }))
    }
}

#[tonic::async_trait]
impl JobsService for Service {
    async fn submit(&self, request: Request<SubmitRequest>) -> Result<Response<BoxStream<SubmitResponse>>, Status> {
        let job = request.get_ref().clone();
        let source = job.source.clone();
        let (job_id, priority) = (job.job_id.clone(), job.priority);
        let call = Call { method: "Submit", job_id, priority, submit: Some(job), ..Call::default() };
        self.take(&request, call, source.as_ref())?;
        Ok(Response::new(match self.reply()? {
            Reply::Events(kinds) => events(kinds, |event| SubmitResponse { event: Some(event) }),
            Reply::Ended(kinds, refusal) => {
                let told = events(kinds, |event| SubmitResponse { event: Some(event) });
                told.chain(stream::iter([Err(refusal.status())])).boxed()
            }
            _ => stream::pending().boxed(),
        }))
    }

    async fn get(&self, request: Request<GetRequest>) -> Result<Response<BoxStream<GetResponse>>, Status> {
        let job_id = request.get_ref().job_id.clone();
        self.take(&request, Call { method: "Get", job_id, ..Call::default() }, None)?;
        let known = lock(&self.0.script).known.clone();
        if known.is_empty() {
            return Err(Status::not_found("not known"));
        }
        Ok(Response::new(events(known, |event| GetResponse { event: Some(event) })))
    }

    async fn collect(&self, request: Request<CollectRequest>) -> Result<Response<CollectResponse>, Status> {
        let job_id = request.get_ref().job_ids.join(" ");
        self.take(&request, Call { method: "Collect", job_id, ..Call::default() }, None)?;
        Ok(Response::new(CollectResponse { released: 1 }))
    }

    async fn cancel(&self, request: Request<CancelRequest>) -> Result<Response<CancelResponse>, Status> {
        let job_id = request.get_ref().job_id.clone();
        self.take(&request, Call { method: "Cancel", job_id, ..Call::default() }, None)?;
        Ok(Response::new(CancelResponse { found: true }))
    }
}

#[tonic::async_trait]
impl MediaService for Service {
    async fn denoise(&self, request: Request<DenoiseRequest>) -> Result<Response<BoxStream<DenoiseResponse>>, Status> {
        let (source, priority) = (request.get_ref().source.clone(), request.get_ref().priority);
        self.take(&request, Call { method: "Denoise", priority, ..Call::default() }, source.as_ref())?;
        let part = |fraction, data, last, bytes, sha256| DenoiseResponse {
            fraction,
            data,
            last,
            bytes,
            sha256,
            ..DenoiseResponse::default()
        };
        self.file(part).map(Response::new)
    }

    async fn separate(
        &self,
        request: Request<SeparateRequest>,
    ) -> Result<Response<BoxStream<SeparateResponse>>, Status> {
        let (source, priority) = (request.get_ref().source.clone(), request.get_ref().priority);
        let asked = request.get_ref().clone();
        let seed = asked.seed.unwrap_or(DRAWN_SEED);
        let call = Call { method: "Separate", priority, separate: Some(asked), ..Call::default() };
        self.take(&request, call, source.as_ref())?;
        let part = move |fraction, data, last: bool, bytes, sha256| {
            let part = AudioPart::Target.into();
            // The contract sends the seed with the last chunk only.
            let seed = if last { seed } else { 0 };
            SeparateResponse { fraction, part, data, last, bytes, sha256, seed, ..SeparateResponse::default() }
        };
        self.file(part).map(Response::new)
    }

    async fn loudness(&self, request: Request<LoudnessRequest>) -> Result<Response<LoudnessResponse>, Status> {
        let source = request.get_ref().source.clone();
        self.take(&request, Call { method: "Loudness", ..Call::default() }, source.as_ref())?;
        Ok(Response::new(LoudnessResponse { integrated_lufs: Some(-23.0), ..LoudnessResponse::default() }))
    }
}
