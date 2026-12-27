//! The Test button of a suite connection (`POST /api/settings/check`): one read, with the address and key the
//! settings page shows, of something that needs the key.
//!
//! - `OpenProcessor`: `GET /curation/projects` (needs `library.read`).
//! - Hearth: `GET /v1/hearth/status`.
//! - `OpenTranscribe` engine: `GET /v1/models`, which refuses a request without its secret.
//! - `OpenSpeakers`: `GET /api/models`, then its voices. It has no keys of its own; one is sent for a proxy in front.

use std::time::Duration;

use cutroom_core::net::Clients;
use cutroom_core::{SuiteConnection, SuiteService};
use cutroom_engine::transcribe::{self, AdapterConfig};
use cutroom_gen::error::GenError;
use cutroom_gen::hearth::{HearthConfig, HearthProvider};
use cutroom_gen::provider::GenerationProvider;
use cutroom_suite::op::Page;
use cutroom_suite::voice::{self, OpenSpeakers, SpeakersConfig};
use cutroom_suite::{OpClient, OpConfig, SuiteError};
use serde::Serialize;

/// Longest a test takes, so the page gets an answer before it gives up.
const DEADLINE: Duration = Duration::from_secs(10);

/// What a test found.
#[derive(Debug, PartialEq, Eq, Serialize, utoipa::ToSchema)]
pub struct ServiceCheck {
    /// It answered and took the key.
    pub ok: bool,
    /// What was found, in one sentence.
    pub message: String,
}

impl ServiceCheck {
    fn passed(message: impl Into<String>) -> Self {
        Self { ok: true, message: message.into() }
    }

    fn failed(message: impl Into<String>) -> Self {
        Self { ok: false, message: message.into() }
    }

    /// It answered, but not with this key.
    fn refused(sent_one: bool) -> Self {
        Self::failed(if sent_one {
            "It answered, but the key was not accepted."
        } else {
            "It answered, but it wants a key."
        })
    }
}

/// Tests `service` over `connection`.
pub async fn check(http: &Clients, service: SuiteService, connection: SuiteConnection) -> ServiceCheck {
    let Some(url) = connection.url else { return ServiceCheck::failed("Add the address first.") };
    let key = connection.key.map(|k| k.expose().to_owned());
    let test = async {
        match service {
            SuiteService::Openprocessor => openprocessor(url, key).await,
            SuiteService::Hearth => hearth(url, key).await,
            SuiteService::Transcribe => {
                transcribe_engine(http, AdapterConfig { url, key, model: None, named: None }).await
            }
            SuiteService::Openspeakers => openspeakers(url, key).await,
        }
    };
    tokio::time::timeout(DEADLINE, test).await.unwrap_or_else(|_| ServiceCheck::failed("It did not answer in time."))
}

async fn openprocessor(url: String, key: Option<String>) -> ServiceCheck {
    let sent_one = key.is_some();
    let client = match OpClient::new(&OpConfig { base_url: url, api_key: key }) {
        Ok(client) => client,
        Err(error) => return ServiceCheck::failed(error.to_string()),
    };
    match client.projects(&Page { cursor: None, limit: 1 }).await {
        Ok(_) => ServiceCheck::passed("Connected."),
        Err(SuiteError::Upstream { status: 401 | 403, .. }) => ServiceCheck::refused(sent_one),
        Err(error) => ServiceCheck::failed(error.to_string()),
    }
}

async fn hearth(url: String, key: Option<String>) -> ServiceCheck {
    let sent_one = key.is_some();
    let provider = match HearthProvider::new(HearthConfig::new(url, key.unwrap_or_default())) {
        Ok(provider) => provider,
        Err(error) => return ServiceCheck::failed(error.to_string()),
    };
    match provider.catalog().await {
        Ok(catalog) => {
            let count = catalog.models.len();
            let noun = if count == 1 { "model" } else { "models" };
            ServiceCheck::passed(format!("Connected: {count} image and video {noun}."))
        }
        Err(GenError::Unauthorized) => ServiceCheck::refused(sent_one),
        Err(GenError::NotFound(_)) => ServiceCheck::failed("Something answers there, but not a Hearth gateway."),
        Err(error) => ServiceCheck::failed(error.to_string()),
    }
}

async fn transcribe_engine(http: &Clients, config: AdapterConfig) -> ServiceCheck {
    match transcribe::models_status(http, &config).await {
        Ok(status) if status.is_success() => ServiceCheck::passed("Connected."),
        Ok(status) if matches!(status.as_u16(), 401 | 403) => ServiceCheck::refused(config.key.is_some()),
        Ok(status) => {
            ServiceCheck::failed(format!("It answered {}, so it is not an OpenTranscribe engine.", status.as_u16()))
        }
        Err(error) if error.is_timeout() => ServiceCheck::failed("It did not answer in time."),
        Err(_) => ServiceCheck::failed("Nothing answers at that address."),
    }
}

async fn openspeakers(url: String, key: Option<String>) -> ServiceCheck {
    let sent_one = key.is_some();
    let key = key.and_then(voice::Secret::new);
    let client = match OpenSpeakers::new(SpeakersConfig { url, key }) {
        Ok(client) => client,
        Err(error) => return ServiceCheck::failed(error.to_string()),
    };
    match client.models_status().await {
        Ok(status) if matches!(status.as_u16(), 401 | 403) => return ServiceCheck::refused(sent_one),
        Ok(status) if !status.is_success() => {
            return ServiceCheck::failed(format!("It answered {}, so it is not OpenSpeakers.", status.as_u16()));
        }
        Ok(_) => {}
        Err(error) => return ServiceCheck::failed(error.to_string()),
    }
    match client.voices().await {
        Ok(voices) => {
            let count = voices.len();
            let noun = if count == 1 { "voice" } else { "voices" };
            ServiceCheck::passed(format!("Connected: {count} {noun}."))
        }
        Err(error) => ServiceCheck::failed(error.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use axum::Router;
    use axum::http::{HeaderMap, StatusCode, header};
    use axum::response::IntoResponse;
    use axum::routing::get;
    use cutroom_core::Secret;
    use serde_json::json;

    use super::*;

    /// Every service on one address, each taking the key `good`.
    async fn services() -> String {
        fn guarded(headers: &HeaderMap, body: serde_json::Value) -> axum::response::Response {
            if headers.get(header::AUTHORIZATION).and_then(|v| v.to_str().ok()) != Some("Bearer good") {
                return StatusCode::UNAUTHORIZED.into_response();
            }
            axum::Json(body).into_response()
        }
        let app = Router::new()
            .route("/curation/projects", get(|h: HeaderMap| async move { guarded(&h, json!({"projects": []})) }))
            .route("/v1/hearth/status", get(|h: HeaderMap| async move { guarded(&h, json!({"models": []})) }))
            .route("/v1/models", get(|h: HeaderMap| async move { guarded(&h, json!({"data": []})) }))
            .route(
                "/api/models",
                get(|h: HeaderMap| async move {
                    guarded(&h, json!([{"id": "kokoro", "name": "Kokoro", "enabled": true, "status": "available"}]))
                }),
            )
            .route(
                "/api/voices/builtin/kokoro",
                get(|h: HeaderMap| async move { guarded(&h, json!([{"id": "a", "name": "A"}])) }),
            )
            .route("/api/voices", get(|h: HeaderMap| async move { guarded(&h, json!({"voices": []})) }));
        let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        tokio::spawn(async move { axum::serve(listener, app).await });
        url
    }

    async fn run(service: SuiteService, url: Option<&str>, key: Option<&str>) -> ServiceCheck {
        let connection = SuiteConnection { url: url.map(str::to_owned), key: key.map(Secret::new) };
        let http = Clients::build(|builder| builder).unwrap();
        check(&http, service, connection).await
    }

    const ALL: [SuiteService; 4] =
        [SuiteService::Openprocessor, SuiteService::Hearth, SuiteService::Transcribe, SuiteService::Openspeakers];

    #[tokio::test]
    async fn each_service_says_whether_it_answers_and_takes_the_key() {
        let url = services().await;
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let dead = format!("http://{}", listener.local_addr().unwrap());
        drop(listener);
        for service in ALL {
            let good = run(service, Some(&url), Some("good")).await;
            assert!(good.ok && good.message.starts_with("Connected"), "{service:?}: {good:?}");
            let bad = run(service, Some(&url), Some("bad")).await;
            assert!(!bad.ok && bad.message.contains("key was not accepted"), "{service:?}: {bad:?}");
            let none = run(service, Some(&url), None).await;
            assert!(!none.ok && none.message.contains("wants a key"), "{service:?}: {none:?}");
            let down = run(service, Some(&dead), Some("good")).await;
            assert!(!down.ok && !down.message.is_empty() && !down.message.contains("good"), "{service:?}: {down:?}");
            let unset = run(service, None, None).await;
            assert_eq!(unset, ServiceCheck { ok: false, message: "Add the address first.".into() });
        }
    }

    #[tokio::test]
    async fn openspeakers_says_how_many_voices_can_speak() {
        let url = services().await;
        let found = run(SuiteService::Openspeakers, Some(&url), Some("good")).await;
        assert_eq!(found, ServiceCheck { ok: true, message: "Connected: 1 voice.".into() });
    }

    #[tokio::test]
    async fn something_else_at_the_address_is_not_a_connection() {
        let app = Router::new();
        let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        tokio::spawn(async move { axum::serve(listener, app).await });
        for service in ALL {
            let found = run(service, Some(&url), Some("good")).await;
            assert!(!found.ok && !found.message.is_empty(), "{service:?}: {found:?}");
        }
    }
}
