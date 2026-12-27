//! The check against stand-ins: every service on one address, and the fake audio engine.

use std::time::Duration;

use axum::Router;
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::IntoResponse;
use axum::routing::get;
use cutroom_core::Secret;
use cutroom_suite::audio::fixtures::FakeEngine;
use serde_json::{Value, json};

use super::*;

const ALL: [SuiteService; 4] = SERVICES;

/// The scopes of each key the stand-in knows.
fn scopes(key: &str) -> Option<Value> {
    Some(match key {
        "good" => json!(["library.read", "curation.read", "curation.write"]),
        "writer" => json!(["library.write", "curation.write"]),
        "narrow" => json!(["curation.read"]),
        _ => return None,
    })
}

fn bearer(headers: &HeaderMap) -> Option<&str> {
    headers.get(header::AUTHORIZATION)?.to_str().ok()?.strip_prefix("Bearer ")
}

fn guarded(headers: &HeaderMap, body: Value) -> axum::response::Response {
    if bearer(headers).and_then(scopes).is_none() {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    axum::Json(body).into_response()
}

async fn session(headers: HeaderMap) -> axum::response::Response {
    match bearer(&headers) {
        Some("service") => StatusCode::FORBIDDEN.into_response(),
        key => match key.and_then(scopes) {
            Some(scopes) => axum::Json(json!({ "kind": "key", "scopes": scopes })).into_response(),
            None => StatusCode::UNAUTHORIZED.into_response(),
        },
    }
}

async fn serve(app: Router) -> String {
    let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(listener, app).await });
    url
}

fn closed_port() -> String {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    format!("http://{}", listener.local_addr().unwrap())
}

/// Every service on one address, each taking the key `good`.
async fn services() -> String {
    let route = |body: Value| {
        get(move |h: HeaderMap| {
            let body = body.clone();
            async move { guarded(&h, body) }
        })
    };
    let app = Router::new()
        .route("/curation/auth/session", get(session))
        .route("/curation/health", route(json!({ "version": "0.7.0" })))
        .route("/curation/projects", route(json!({ "projects": [] })))
        .route(
            "/v1/hearth/status",
            route(json!({ "models": [
                { "id": "i", "name": "Flux", "kind": "image", "state": "ready" },
                { "id": "v", "name": "LTX", "kind": "video", "state": "ready" },
            ] })),
        )
        .route("/v1/models", route(json!({ "data": [] })))
        .route("/healthz", get(|| async { axum::Json(json!({ "features": ["jobs.asr"], "engine_version": "0.7.0" })) }))
        .route(
            "/api/models",
            route(json!([{"id": "kokoro", "name": "Kokoro", "enabled": true, "status": "available"}])),
        )
        .route("/api/voices/builtin/kokoro", route(json!([{"id": "a", "name": "Ada"}])))
        .route("/api/voices", route(json!({ "voices": [] })));
    serve(app).await
}

/// Settings whose engine has no gRPC address that answers.
fn settings() -> Settings {
    Settings { audio_grpc_url: Some(closed_port()), ..Settings::default() }
}

async fn run(service: SuiteService, url: Option<&str>, key: Option<&str>) -> ServiceStatus {
    let http = Clients::build(|builder| builder).unwrap();
    let settings = Settings { transcribe_url: url.map(str::to_owned), ..settings() };
    let connection = SuiteConnection { url: url.map(str::to_owned), key: key.map(Secret::new) };
    check(&http, &settings, service, connection).await
}

fn missing(status: &ServiceStatus, name: &str) -> String {
    let ability = status.abilities.iter().find(|a| a.name == name).unwrap();
    assert!(!ability.ready, "{name} is ready: {status:?}");
    ability.reason.clone().unwrap()
}

fn ready(status: &ServiceStatus, name: &str) -> bool {
    status.abilities.iter().any(|a| a.name == name && a.ready)
}

#[tokio::test]
async fn a_refused_key_a_wrong_service_and_no_answer_are_never_ready() {
    let url = services().await;
    let empty = serve(Router::new()).await;
    let forbidding = serve(Router::new().fallback(|| async { StatusCode::FORBIDDEN })).await;
    let dead = closed_port();
    for service in ALL {
        let bad = run(service, Some(&url), Some("bad")).await;
        assert!(bad.state == Readiness::Off && bad.reached, "{service:?}: {bad:?}");
        assert_eq!(bad.key_accepted, Some(false), "{service:?}: {bad:?}");
        assert!(bad.message.contains("did not accept the key"), "{service:?}: {bad:?}");
        let none = run(service, Some(&url), None).await;
        assert!(none.state == Readiness::Off && none.message.contains("wants a key"), "{service:?}: {none:?}");
        for (address, what) in [(&empty, "404"), (&forbidding, "403")] {
            let other = run(service, Some(address), Some("good")).await;
            assert!(other.state == Readiness::Off && !other.message.is_empty(), "{service:?} {what}: {other:?}");
            assert!(other.abilities.iter().all(|a| !a.ready), "{service:?} {what}: {other:?}");
        }
        let down = run(service, Some(&dead), Some("good")).await;
        assert!(down.state == Readiness::Off && !down.reached, "{service:?}: {down:?}");
        assert!(!down.message.is_empty() && !down.message.contains("good"), "{service:?}: {down:?}");
        let unset = run(service, None, None).await;
        assert!(!unset.configured && unset.message.starts_with("Not set up"), "{service:?}: {unset:?}");
    }
}

#[tokio::test]
async fn a_service_that_takes_the_key_says_what_works() {
    let url = services().await;
    let library = run(SuiteService::Openprocessor, Some(&url), Some("good")).await;
    assert_eq!(library.state, Readiness::Ready, "{library:?}");
    assert_eq!((library.key_accepted, library.version.as_deref()), (Some(true), Some("0.7.0")));
    assert_eq!(library.scopes, ["library.read", "curation.read", "curation.write"]);
    assert!(missing(&library, "write").contains("No write key"), "{library:?}");

    // The stand-in is not at one of Hearth's own addresses, so pictures have no server to go to.
    let hearth = run(SuiteService::Hearth, Some(&url), Some("good")).await;
    assert_eq!((hearth.state, hearth.models.as_slice()), (Readiness::Partly, &["LTX".to_owned()][..]), "{hearth:?}");
    assert!(missing(&hearth, "image").contains("no image server address") && ready(&hearth, "video"), "{hearth:?}");
    assert!(missing(&hearth, "sound").contains("no sound model"), "{hearth:?}");

    let speakers = run(SuiteService::Openspeakers, Some(&url), Some("good")).await;
    assert_eq!((speakers.state, speakers.models.as_slice()), (Readiness::Ready, &["Ada".to_owned()][..]));
}

#[tokio::test]
async fn a_key_without_library_read_is_named_and_leaves_the_library_partly_ready() {
    let url = services().await;
    let library = run(SuiteService::Openprocessor, Some(&url), Some("narrow")).await;
    assert_eq!(library.state, Readiness::Partly, "{library:?}");
    assert!(missing(&library, "library").contains("library.read"), "{library:?}");
    assert!(library.message.contains("library.read") && ready(&library, "people"), "{library:?}");
    let service = run(SuiteService::Openprocessor, Some(&url), Some("service")).await;
    assert!(service.state == Readiness::Off && service.message.contains("no person"), "{service:?}");
}

#[tokio::test]
async fn the_write_key_is_checked_for_its_scopes_and_goes_only_to_the_saved_address() {
    let url = services().await;
    let http = Clients::build(|builder| builder).unwrap();
    let connection = || SuiteConnection { url: Some(url.clone()), key: Some(Secret::new("good")) };
    let with = |write: &str, address: &str| Settings {
        openprocessor_url: Some(address.to_owned()),
        openprocessor_write_key: Some(Secret::new(write)),
        ..Settings::default()
    };
    let check_with =
        async |settings: &Settings| check(&http, settings, SuiteService::Openprocessor, connection()).await;
    let written = check_with(&with("writer", &url)).await;
    assert!(written.state == Readiness::Ready && ready(&written, "write"), "{written:?}");
    let reader = check_with(&with("good", &url)).await;
    assert_eq!(reader.state, Readiness::Partly, "{reader:?}");
    assert!(missing(&reader, "write").contains("library.write"), "{reader:?}");
    let elsewhere = check_with(&with("writer", "http://elsewhere:1")).await;
    assert!(missing(&elsewhere, "write").contains("No write key"), "{elsewhere:?}");
}

const FEATURES: [&str; 6] =
    ["jobs.asr", "jobs.diarize", "media.denoise", "media.loudness", "jobs.analysis.noise", "jobs.analysis.events"];

async fn run_engine(engine: &FakeEngine, share: Option<&str>) -> ServiceStatus {
    let url = services().await;
    let http = Clients::build(|builder| builder).unwrap();
    let config = engine.config();
    let shared = config.share.unwrap();
    let settings = Settings {
        transcribe_url: Some(url.clone()),
        audio_grpc_url: config.grpc_url,
        audio_share_dir: Some(share.map_or_else(|| shared.local.display().to_string(), str::to_owned)),
        audio_engine_share_dir: Some(shared.engine),
        ..Settings::default()
    };
    let connection = SuiteConnection { url: Some(url), key: Some(Secret::new("good")) };
    check(&http, &settings, SuiteService::Transcribe, connection).await
}

#[tokio::test]
async fn one_missing_engine_feature_is_partly_ready_with_the_reason() {
    let engine = FakeEngine::start(&FEATURES).unwrap();
    engine.script().installed = vec!["diar".into()];
    let status = run_engine(&engine, None).await;
    assert_eq!(status.state, Readiness::Partly, "{status:?}");
    assert!(ready(&status, "words") && ready(&status, "clean"), "{status:?}");
    assert!(missing(&status, "separate").contains("sound separation"), "{status:?}");
    assert!(status.message.starts_with("Partly ready."), "{status:?}");
    assert_eq!(status.version.as_deref(), Some("0.8.0"));
    assert_eq!(status.models, ["diar"]);
    let folder = status.shared_folder.unwrap();
    assert!(folder.writable_here && folder.readable_there == Some(true), "{folder:?}");
    assert_eq!(engine.shared_files().unwrap(), 0, "the test sound is removed");
}

#[tokio::test]
async fn a_shared_folder_that_is_not_there_takes_what_needs_it() {
    let engine = FakeEngine::start(&FEATURES).unwrap();
    let status = run_engine(&engine, Some("/nowhere/audio-share")).await;
    assert_eq!(status.state, Readiness::Partly, "{status:?}");
    assert!(ready(&status, "words"), "words go over HTTP: {status:?}");
    assert!(missing(&status, "clean").contains("shared folder"), "{status:?}");
    assert!(!status.shared_folder.unwrap().writable_here);
}

#[tokio::test]
async fn a_client_whose_secret_is_refused_is_sent_to_the_operator_not_to_the_key_field() {
    let engine = FakeEngine::start(&FEATURES).unwrap();
    engine.script().secret = Some("another".repeat(5));
    let dir = tempfile::tempdir().unwrap();
    let secret = dir.path().join("engine_client");
    std::fs::write(&secret, "s".repeat(40)).unwrap();
    let url = services().await;
    let settings = Settings {
        transcribe_url: Some(url.clone()),
        audio_grpc_url: engine.config().grpc_url,
        transcribe_client: Some("opencutroom".into()),
        transcribe_client_secret_file: Some(secret.display().to_string()),
        ..Settings::default()
    };
    let http = Clients::build(|builder| builder).unwrap();
    let connection = SuiteConnection { url: Some(url), key: None };
    let status = check(&http, &settings, SuiteService::Transcribe, connection).await;
    assert_eq!((status.state, status.key_accepted), (Readiness::Off, Some(false)), "{status:?}");
    assert!(status.message.contains("client secret") && status.message.contains("operator"), "{status:?}");
    assert!(!status.message.contains("ssss"), "{status:?}");
}

#[tokio::test]
async fn an_answer_is_kept_for_a_minute_and_a_change_of_settings_asks_at_once() {
    let url = services().await;
    let http = Clients::build(|builder| builder).unwrap();
    let mut settings = Settings { hearth_url: Some(url), hearth_key: Some(Secret::new("good")), ..Settings::default() };
    let cache = Cache::default();
    let first = cache.status(&http, &settings, SuiteService::Hearth).await;
    assert_eq!(first.state, Readiness::Partly);
    tokio::time::pause();
    tokio::time::advance(Duration::from_secs(59)).await;
    settings.hearth_key = Some(Secret::new("bad"));
    tokio::time::resume();
    let changed = cache.status(&http, &settings, SuiteService::Hearth).await;
    assert_eq!(changed.state, Readiness::Off, "{changed:?}");
}

#[tokio::test]
async fn every_state_and_ability_comes_with_the_words_the_page_shows() {
    let url = services().await;
    let engine = FakeEngine::start(&FEATURES).unwrap();
    let mut seen = run_engine(&engine, None).await.abilities;
    for service in [SuiteService::Openprocessor, SuiteService::Hearth, SuiteService::Openspeakers] {
        seen.extend(run(service, Some(&url), Some("good")).await.abilities);
    }
    assert_eq!(seen.len(), 19);
    for ability in seen {
        assert!(!ability.label.is_empty() && ability.label != ability.name, "{ability:?}");
    }
    assert_eq!(run(SuiteService::Hearth, Some(&url), Some("good")).await.state_label, "Partly ready");
    assert_eq!(run(SuiteService::Hearth, Some(&url), Some("bad")).await.state_label, "Off");
    assert_eq!(run(SuiteService::Hearth, None, None).await.state_label, "Not set up");
}

#[test]
fn the_report_names_every_ability_and_its_reason() {
    let status = finish(
        "http://op".into(),
        Found {
            abilities: vec![AbilityState::ready("library"), AbilityState::missing("people", "No scope.")],
            ..Found::default()
        }
        .reached(Some(true)),
    );
    let text = report(SuiteService::Openprocessor, &status);
    assert_eq!(
        text,
        "OpenProcessor (photo and video library): Partly ready. No scope.\n  ready    Library\n  \
         missing  People and memories: No scope.\n"
    );
}
