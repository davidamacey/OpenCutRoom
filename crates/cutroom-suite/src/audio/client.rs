//! A connection to the engine: who this app is to it, what it offers, and calls that wait their turn.
//!
//! On connecting it reads `AdminService.Capacity`, as rule 4 of the contract asks, and no call is made for a feature
//! the engine does not list. What to do after a refusal is the engine's to say (`google.rpc.ErrorInfo`
//! and `RetryInfo`, <https://grpc.io/docs/guides/error/>): wait, within [`PATIENCE`]; try again, [`TRIES`] times at most;
//! or stop.
//! tonic: <https://docs.rs/tonic/0.14.11/tonic/transport/struct.Endpoint.html> and `service::Interceptor`.

use std::time::Duration;

use tokio::time::Instant;
use tokio_util::sync::CancellationToken;
use tonic::metadata::{Ascii, MetadataValue};
use tonic::service::Interceptor;
use tonic::service::interceptor::InterceptedService;
use tonic::transport::{Channel, Endpoint};
use tonic::{Code, Request, Response, Status, Streaming};

use super::abilities::{Ability, Offers, reason_words};
use super::config::Share;
use super::error::{Next, next_step};
use super::proto::admin_service_client::AdminServiceClient;
use super::proto::jobs_service_client::JobsServiceClient;
use super::proto::media_service_client::MediaServiceClient;
use super::proto::{CapacityRequest, CapacityResponse, ListModelSetsRequest, ModelSetState, ModelSetStatus, Priority};
use super::state::{AbilityState, ServiceState};
use super::{EngineConfig, EngineError};

/// The contract this client was written for (`ot_engine.v1`).
const CONTRACT_MAJOR: u32 = 1;
/// The engine's `server.max_message_bytes`.
const MAX_MESSAGE: usize = 16 * 1024 * 1024;
/// How long connecting may take.
const CONNECT: Duration = Duration::from_secs(5);
/// How long a small request may take.
pub(super) const REQUEST: Duration = Duration::from_secs(30);
/// Longest wait for the next message of a stream: a model may have to load first, and a waiting job says so once a
/// minute.
const IDLE: Duration = Duration::from_secs(600);
/// Longest wait in all for a busy engine to take a call.
pub(super) const PATIENCE: Duration = Duration::from_secs(1800);
/// The same for one that is away: starting, stopping or gone.
const AWAY: Duration = Duration::from_secs(120);
/// How often work is begun that the engine may fail again: each failure it does not say passes is counted.
pub(super) const TRIES: u32 = 5;

/// Puts the secret on every call.
#[derive(Clone, Debug)]
pub(super) struct Bearer(Option<MetadataValue<Ascii>>);

impl Interceptor for Bearer {
    fn call(&mut self, mut request: Request<()>) -> Result<Request<()>, Status> {
        if let Some(value) = &self.0 {
            request.metadata_mut().insert("authorization", value.clone());
        }
        Ok(request)
    }
}

/// The transport of every generated client here.
pub(super) type Wire = InterceptedService<Channel, Bearer>;

#[derive(serde::Deserialize)]
struct Health {
    #[serde(default)]
    features: Vec<String>,
    #[serde(default)]
    engine_version: Option<String>,
}

/// One connection to the engine.
#[derive(Debug)]
pub struct Engine {
    /// `None` when only its HTTP address answers.
    wire: Option<Wire>,
    pub(super) config: EngineConfig,
    offers: Offers,
}

fn bearer(config: &EngineConfig, secret: Option<cutroom_core::Secret>) -> Result<Bearer, EngineError> {
    let Some(secret) = secret else {
        return if config.client.is_some() {
            Err(EngineError::Missing("The secret of this app's client of the audio engine is not set.".into()))
        } else {
            Ok(Bearer(None))
        };
    };
    let mut value = MetadataValue::try_from(format!("Bearer {}", secret.expose()))
        .map_err(|_| EngineError::Missing("The audio engine's secret has characters that cannot be sent.".into()))?;
    value.set_sensitive(true);
    Ok(Bearer(Some(value)))
}

/// What `/healthz` says, for an engine that has no `Capacity` or whose gRPC address does not answer. It needs no key.
async fn health(config: &EngineConfig) -> Result<Offers, EngineError> {
    let url = config.http()?;
    let client = cutroom_core::net::client_builder(&url).connect_timeout(CONNECT).timeout(REQUEST).build();
    let request = client.map_err(EngineError::unreachable)?.get(format!("{url}/healthz"));
    let answer = request.send().await.and_then(reqwest::Response::error_for_status);
    let health: Health = answer.map_err(EngineError::unreachable)?.json().await.map_err(EngineError::unreachable)?;
    Ok(Offers::from_features(health.features, health.engine_version))
}

async fn capacity(wire: Wire) -> Result<CapacityResponse, Status> {
    let mut admin = AdminServiceClient::new(wire).max_decoding_message_size(MAX_MESSAGE);
    let mut request = Request::new(CapacityRequest {});
    request.set_timeout(REQUEST);
    match tokio::time::timeout(REQUEST, admin.capacity(request)).await {
        Ok(answer) => answer.map(Response::into_inner),
        Err(_) => Err(Status::unavailable("no answer in time")),
    }
}

impl Engine {
    /// Connects and reads what the engine offers.
    ///
    /// # Errors
    /// [`EngineError`] when it does not answer, refuses the key, or speaks another contract.
    pub async fn connect(config: &EngineConfig) -> Result<Self, EngineError> {
        let bearer = bearer(config, config.secret().await?)?;
        let endpoint = Endpoint::from_shared(config.grpc()?).map_err(|_| EngineError::NotConfigured)?;
        let engine = |wire, offers| Self { wire, config: config.clone(), offers };
        let channel = match endpoint.connect_timeout(CONNECT).connect().await {
            Ok(channel) => channel,
            Err(error) => {
                tracing::debug!(%error, "the audio engine's gRPC address does not answer");
                return Ok(engine(None, health(config).await?));
            }
        };
        let wire = InterceptedService::new(channel, bearer);
        match capacity(wire.clone()).await {
            Ok(capacity) => {
                let major = capacity.contract_version.unwrap_or_default().major;
                if major != CONTRACT_MAJOR {
                    return Err(EngineError::Missing(format!(
                        "This audio engine speaks version {major} of its contract; this app speaks {CONTRACT_MAJOR}."
                    )));
                }
                Ok(engine(Some(wire), Offers::from_capacity(capacity)))
            }
            Err(status) if status.code() == Code::Unimplemented => Ok(engine(Some(wire), health(config).await?)),
            Err(status) if status.code() == Code::Unavailable => Ok(engine(None, health(config).await?)),
            Err(status) => Err(EngineError::from_status(&status)),
        }
    }

    /// Whether this app may use the engine's HTTP routes: only with the engine's own secret.
    fn has_http(&self) -> bool {
        self.config.client.is_none()
    }

    /// Why work through the shared folder cannot be done; `None` when it can.
    pub(super) fn no_jobs(&self) -> Option<&'static str> {
        if self.wire.is_none() {
            Some("The audio engine's gRPC address does not answer.")
        } else if self.config.share.is_none() {
            Some("No folder is shared with the audio engine.")
        } else {
            None
        }
    }

    /// Whether sound can go to the engine through the shared folder.
    pub(super) fn takes_files(&self) -> bool {
        self.no_jobs().is_none()
    }

    /// Why `ability` cannot be used now; `None` when it can.
    #[must_use]
    pub fn missing(&self, ability: Ability) -> Option<String> {
        self.offers.missing(ability).or_else(|| {
            let over_http = matches!(ability, Ability::Words | Ability::Speakers) && self.has_http();
            self.no_jobs().filter(|_| !over_http).map(str::to_owned)
        })
    }

    /// Whether the engine lists `feature`.
    pub(super) fn lists(&self, feature: &str) -> bool {
        self.offers.lists(feature)
    }

    /// Refuses, before anything is sent, what the engine does not offer.
    pub(super) fn require(&self, ability: Ability) -> Result<(), EngineError> {
        self.missing(ability).map_or(Ok(()), |reason| Err(EngineError::Missing(reason)))
    }

    /// What it offers, ability by ability.
    #[must_use]
    pub fn state(&self) -> ServiceState {
        let abilities = Ability::ALL.map(|ability| match self.missing(ability) {
            None => AbilityState::ready(ability.name()),
            Some(reason) => AbilityState::missing(ability.name(), reason),
        });
        ServiceState {
            reached: true,
            key_accepted: self.wire.is_some().then_some(true),
            version: self.offers.version.clone(),
            abilities: abilities.into(),
        }
    }

    /// The model sets the engine has installed, by name; one it could not start serving says why.
    ///
    /// # Errors
    /// [`EngineError`], also for an engine that does not say.
    pub async fn installed_models(&self) -> Result<Vec<String>, EngineError> {
        let mut admin = self.admin()?;
        let mut request = Request::new(ListModelSetsRequest {});
        request.set_timeout(REQUEST);
        let answer = admin.list_model_sets(request).await.map_err(|status| EngineError::from_status(&status))?;
        let installed = answer.into_inner().sets.into_iter().filter(|set| set.state() == ModelSetState::Installed);
        let named = |set: ModelSetStatus| match (set.off_reason.as_str(), reason_words(&set.off_reason)) {
            // The other reasons are its operator's choices.
            ("load_failed" | "does_not_fit" | "no_job", Some(why)) => format!("{} ({why})", set.name),
            _ => set.name,
        };
        Ok(installed.map(named).collect())
    }

    fn wire(&self) -> Result<Wire, EngineError> {
        let missing = || EngineError::Missing("The audio engine's gRPC address does not answer.".into());
        self.wire.clone().ok_or_else(missing)
    }

    /// The version the engine names.
    pub(super) fn version(&self) -> Option<&str> {
        self.offers.version.as_deref()
    }

    pub(super) fn admin(&self) -> Result<AdminServiceClient<Wire>, EngineError> {
        Ok(AdminServiceClient::new(self.wire()?).max_decoding_message_size(MAX_MESSAGE))
    }

    pub(super) fn jobs(&self) -> Result<JobsServiceClient<Wire>, EngineError> {
        Ok(JobsServiceClient::new(self.wire()?).max_decoding_message_size(MAX_MESSAGE))
    }

    pub(super) fn media(&self) -> Result<MediaServiceClient<Wire>, EngineError> {
        Ok(MediaServiceClient::new(self.wire()?).max_decoding_message_size(MAX_MESSAGE))
    }

    pub(super) fn share(&self) -> Result<&Share, EngineError> {
        let missing = || EngineError::Missing("No folder is shared with the audio engine.".into());
        self.config.share.as_ref().ok_or_else(missing)
    }

    /// The class of work a user waits for. A named client is refused above its own class, which is bulk.
    pub(super) fn priority(&self) -> i32 {
        let class = if self.config.client.is_some() { Priority::Bulk } else { Priority::Interactive };
        class.into()
    }
}

/// Waits `time`, or answers [`EngineError::Cancelled`].
pub(super) async fn pause(time: Duration, cancel: &CancellationToken) -> Result<(), EngineError> {
    tokio::select! {
        () = cancel.cancelled() => Err(EngineError::Cancelled),
        () = tokio::time::sleep(time) => Ok(()),
    }
}

/// Since when one piece of work has been refused, and how often it was lost.
pub(super) struct Patience {
    since: Option<Instant>,
    lost: u32,
}

impl Patience {
    pub(super) fn new() -> Self {
        Self { since: None, lost: 0 }
    }

    /// Waits as `status` says before the work is asked for again, or gives the failure when it is final. A wait the
    /// limit does not allow is not begun.
    pub(super) async fn wait(&mut self, status: &Status, cancel: &CancellationToken) -> Result<(), EngineError> {
        let (wait, limit) = match next_step(status) {
            Next::Wait(wait) if status.code() == Code::ResourceExhausted => (wait, PATIENCE),
            Next::Wait(wait) => (wait, AWAY),
            Next::Count(wait) => {
                self.lost += 1;
                (wait, if self.lost < TRIES { PATIENCE } else { Duration::ZERO })
            }
            Next::Stop => return Err(EngineError::from_status(status)),
        };
        if self.since.get_or_insert_with(Instant::now).elapsed() + wait > limit {
            return Err(EngineError::from_status(status));
        }
        pause(wait, cancel).await
    }

    /// Makes `call` until the engine takes it.
    pub(super) async fn call<T, F>(
        &mut self,
        cancel: &CancellationToken,
        call: impl Fn() -> F,
    ) -> Result<T, EngineError>
    where
        F: Future<Output = Result<Response<T>, Status>>,
    {
        loop {
            let status = tokio::select! {
                () = cancel.cancelled() => return Err(EngineError::Cancelled),
                answer = call() => match answer {
                    Ok(answer) => return Ok(answer.into_inner()),
                    Err(status) => status,
                },
            };
            self.wait(&status, cancel).await?;
        }
    }
}

/// Makes `call` until the engine takes it.
pub(super) async fn when_free<T, F>(cancel: &CancellationToken, call: impl Fn() -> F) -> Result<T, EngineError>
where
    F: Future<Output = Result<Response<T>, Status>>,
{
    Patience::new().call(cancel, call).await
}

/// The next message of a stream, or a cancel, or silence. Dropping the stream ends the call.
pub(super) async fn next<T>(
    stream: &mut Streaming<T>,
    cancel: &CancellationToken,
) -> Result<Result<Option<T>, Status>, EngineError> {
    tokio::select! {
        () = cancel.cancelled() => Err(EngineError::Cancelled),
        message = tokio::time::timeout(IDLE, stream.message()) => message.map_err(EngineError::unreachable),
    }
}
