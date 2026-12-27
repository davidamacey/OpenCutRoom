//! Router tests against a fake engine on loopback: admission, login, the proxy's token injection (HTTP and
//! WebSocket), the desktop access token, and the committed `openapi.json`.

use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

use axum::Json;
use axum::body::Body;
use axum::extract::ws::{Message, WebSocketUpgrade};
use axum::extract::{ConnectInfo, Query, RawQuery};
use axum::http::{HeaderMap, Request, StatusCode, header};
use axum::response::IntoResponse;
use axum::routing::{any, get};
use cutroom_core::{Config, Jobs, Secret, Store};
use cutroom_engine::{AgentHandle, EngineClient, EngineHandle, EngineReady, EngineStatus};
use futures_util::{SinkExt, StreamExt};
use tokio::sync::watch;
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use tower::ServiceExt;

use crate::auth::Gate;
use crate::state::AppState;
use crate::trace::tests::capture;

const PASSWORD: &str = "correct horse battery";
const EDITOR: &str = "editor-token-xyz";
pub(crate) const API_TOKEN: &str = "api-token-abc";
const GATE_SECRET: &str = "gate-secret-0123456789-0123456789";
/// Long enough, and not the gate's.
const WRONG: &str = "wrong-wrong-wrong-wrong-wrong-wrong";

/// A fake engine: `/api/echo` answers the headers and query it got; `/ws` echoes text after checking `?token=`.
async fn fake_engine() -> u16 {
    let app = axum::Router::new()
        .route(
            "/api/echo",
            any(|headers: HeaderMap, RawQuery(query): RawQuery| async move {
                let get = |name: header::HeaderName| headers.get(name).and_then(|v| v.to_str().ok()).map(str::to_owned);
                Json(serde_json::json!({
                    "authorization": get(header::AUTHORIZATION),
                    "cookie": get(header::COOKIE),
                    "origin": get(header::ORIGIN),
                    "gate_secret": get(header::HeaderName::from_static("x-gate-secret")),
                    "remote": headers.keys().filter(|k| k.as_str().starts_with("remote-")).count(),
                    "query": query,
                }))
            }),
        )
        .route("/api/clip.mp4", get(|| async { ([(header::CONTENT_TYPE, "video/mp4")], vec![7_u8; 4096]) }))
        .route("/api/big.json", get(|| async { Json(serde_json::json!({ "items": vec!["a timeline clip"; 400] })) }))
        .route(
            "/ws",
            get(|Query(q): Query<std::collections::HashMap<String, String>>, ws: WebSocketUpgrade| async move {
                if q.get("token").map(String::as_str) != Some(EDITOR) {
                    return StatusCode::UNAUTHORIZED.into_response();
                }
                ws.on_upgrade(|mut socket| async move {
                    while let Some(Ok(Message::Text(text))) = socket.recv().await {
                        if socket.send(Message::Text(format!("echo {}", text.as_str()).into())).await.is_err() {
                            break;
                        }
                    }
                })
            }),
        );
    let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
    let port = listener.local_addr().unwrap().port();
    tokio::spawn(async move { axum::serve(listener, app).await });
    port
}

pub(crate) struct Harness {
    pub(crate) state: AppState,
    engine: watch::Sender<EngineStatus>,
    dir: tempfile::TempDir,
}

pub(crate) async fn harness(desktop: bool) -> Harness {
    let dir = tempfile::tempdir().unwrap();
    let static_dir = dir.path().join("static");
    std::fs::create_dir_all(&static_dir).unwrap();
    std::fs::write(static_dir.join("index.html"), "<!doctype html><title>cutroom</title>").unwrap();
    std::fs::create_dir_all(static_dir.join("_app/immutable/chunks")).unwrap();
    std::fs::write(static_dir.join("_app/immutable/chunks/app.js"), "export const x = 1;\n".repeat(200)).unwrap();
    let data = dir.path().join("data").display().to_string();
    let media = dir.path().join("media");
    std::fs::create_dir_all(&media).unwrap();
    std::fs::write(media.join("clip.mov"), b"footage").unwrap();
    let media = media.display().to_string();
    let static_path = static_dir.display().to_string();
    let config = Config::from_lookup(|k| match k {
        "CUTROOM_PASSWORD" if !desktop => Some(PASSWORD.into()),
        "CUTROOM_ACCESS_TOKEN" if desktop => Some("desk-token".into()),
        "CUTROOM_DATA" => Some(data.clone()),
        "CUTROOM_MEDIA_ROOTS" => Some(media.clone()),
        "CUTROOM_STATIC" => Some(static_path.clone()),
        _ => None,
    })
    .unwrap();
    let store = Store::open(&config.database_path()).await.unwrap();
    let jobs = Jobs::start(store.clone(), 8).await.unwrap();
    crate::wire::register_jobs(&jobs);
    let (engine_tx, engine_rx) = watch::channel(EngineStatus::Starting);
    let engine = EngineHandle::from_receiver(engine_rx);
    let http = cutroom_core::net::Clients::build(|builder| builder).unwrap();
    let providers = cutroom_engine::providers::Providers::open(cutroom_engine::providers::ProvidersOptions {
        dir: config.data_dir.join("ai"),
        agent_json: config.agent_home.join("agent.json"),
        claude_program: dir.path().join("no-claude"),
        mode: cutroom_engine::providers::Mode::Web,
        seed: cutroom_engine::providers::Seed::default(),
        local_proxy: None,
        search_path: Some(dir.path().join("no-bin").into_os_string()),
        home: None,
    })
    .await
    .unwrap();
    let tools = cutroom_tools::Tools::open(&config.data_dir, None).await.unwrap();
    let settings = cutroom_core::Settings::load(&store, &config).await.unwrap();
    let state = AppState {
        settings: crate::state::SettingsCache::new(settings),
        providers,
        tools,
        suite_checks: Arc::default(),
        gen_engine: crate::wire::generation::engine(engine.clone()).unwrap(),
        sound_previews: cutroom_gen::library::preview::Previews::new().unwrap(),
        config: Arc::new(config),
        store,
        jobs,
        engine: engine.clone(),
        agent: AgentHandle::off(),
        engine_client: EngineClient::new(engine, http.direct().clone()),
        engine_http: http.direct().clone(),
        http,
        api_token: Secret::new(API_TOKEN),
        api_url: "http://127.0.0.1:5673".into(),
        gate: None,
        login_slots: crate::login_slots::LoginSlots::default(),
        ws_slots: Arc::new(tokio::sync::Semaphore::new(crate::proxy::WS_MAX)),
        settings_changed: Arc::new(tokio::sync::Notify::new()),
    };
    Harness { state, engine: engine_tx, dir }
}

impl Harness {
    pub(crate) async fn call(&self, request: Request<Body>) -> axum::response::Response {
        crate::app::build(self.state.clone()).oneshot(request).await.unwrap()
    }

    async fn ready(&self) {
        self.engine_on(fake_engine().await);
    }

    /// The engine is ready on `port`.
    pub(crate) fn engine_on(&self, port: u16) {
        self.engine.send_replace(EngineStatus::Ready(EngineReady {
            port,
            editor_token: Secret::new(EDITOR),
            version: Some("0.1.1538".into()),
        }));
    }

    pub(crate) async fn login(&self) -> String {
        let response = self
            .call(
                Request::post("/auth/login")
                    .header(header::CONTENT_TYPE, "application/json")
                    .body(Body::from(serde_json::json!({ "password": PASSWORD }).to_string()))
                    .unwrap(),
            )
            .await;
        assert_eq!(response.status(), StatusCode::NO_CONTENT);
        let cookie = response.headers().get(header::SET_COOKIE).unwrap().to_str().unwrap();
        assert!(cookie.contains("HttpOnly") && cookie.contains("SameSite=Strict"), "{cookie}");
        cookie.split(';').next().unwrap().to_owned()
    }
}

async fn json(response: axum::response::Response) -> serde_json::Value {
    let bytes = axum::body::to_bytes(response.into_body(), 1 << 20).await.unwrap();
    serde_json::from_slice(&bytes).unwrap()
}

#[tokio::test]
async fn health_follows_the_engine() {
    let h = harness(false).await;
    assert_eq!(
        h.call(Request::get("/healthz").body(Body::empty()).unwrap()).await.status(),
        StatusCode::SERVICE_UNAVAILABLE
    );
    h.ready().await;
    let ok = h.call(Request::get("/healthz").body(Body::empty()).unwrap()).await;
    assert_eq!(ok.status(), StatusCode::OK);
    assert_eq!(json(ok).await["engine_version"], "0.1.1538");
}

#[tokio::test]
async fn api_and_engine_need_a_session_or_the_api_token() {
    let h = harness(false).await;
    for path in ["/api/settings", "/engine/api/echo", "/api/jobs"] {
        let response = h.call(Request::get(path).body(Body::empty()).unwrap()).await;
        assert_eq!(response.status(), StatusCode::UNAUTHORIZED, "{path}");
    }
    let with_token = Request::get("/api/settings").header(header::AUTHORIZATION, format!("Bearer {API_TOKEN}"));
    assert_eq!(h.call(with_token.body(Body::empty()).unwrap()).await.status(), StatusCode::OK);
    // The API token is for /api only, never the engine.
    let engine = Request::get("/engine/api/echo").header(header::AUTHORIZATION, format!("Bearer {API_TOKEN}"));
    assert_eq!(h.call(engine.body(Body::empty()).unwrap()).await.status(), StatusCode::UNAUTHORIZED);
    // The page itself and the contract are public.
    assert_eq!(h.call(Request::get("/p/123").body(Body::empty()).unwrap()).await.status(), StatusCode::OK);
    assert_eq!(h.call(Request::get("/openapi.json").body(Body::empty()).unwrap()).await.status(), StatusCode::OK);
}

#[tokio::test]
async fn login_logout_and_a_wrong_password() {
    let h = harness(false).await;
    let started = std::time::Instant::now();
    let wrong = h
        .call(
            Request::post("/auth/login")
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(r#"{"password":"nope nope nope"}"#))
                .unwrap(),
        )
        .await;
    assert_eq!(wrong.status(), StatusCode::UNAUTHORIZED);
    assert!(started.elapsed() >= Duration::from_millis(900));
    let cookie = h.login().await;
    let session =
        h.call(Request::get("/auth/session").header(header::COOKIE, &cookie).body(Body::empty()).unwrap()).await;
    assert_eq!(json(session).await["signed_in"], true);
    let settings =
        h.call(Request::get("/api/settings").header(header::COOKIE, &cookie).body(Body::empty()).unwrap()).await;
    assert_eq!(settings.status(), StatusCode::OK);
    let out = h.call(Request::post("/auth/logout").header(header::COOKIE, &cookie).body(Body::empty()).unwrap()).await;
    assert_eq!(out.status(), StatusCode::NO_CONTENT);
    let after =
        h.call(Request::get("/api/settings").header(header::COOKIE, &cookie).body(Body::empty()).unwrap()).await;
    assert_eq!(after.status(), StatusCode::UNAUTHORIZED);
}

/// A sign-in attempt from `192.0.2.<last>`.
fn attempt(last: u8, password: &str) -> Request<Body> {
    let mut request = Request::post("/auth/login")
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(serde_json::json!({ "password": password }).to_string()))
        .unwrap();
    request.extensions_mut().insert(ConnectInfo(SocketAddr::from(([192, 0, 2, last], 40_000))));
    request
}

#[tokio::test]
async fn a_flood_of_sign_ins_is_turned_away_and_another_computer_still_gets_in() {
    let h = harness(false).await;
    let app = crate::app::build(h.state.clone());
    let flood: Vec<_> = (0..4).map(|_| tokio::spawn(app.clone().oneshot(attempt(1, "nope nope nope")))).collect();
    tokio::task::yield_now().await;
    assert_eq!(h.call(attempt(2, PASSWORD)).await.status(), StatusCode::NO_CONTENT);
    let mut statuses = Vec::new();
    for one in flood {
        statuses.push(one.await.unwrap().unwrap().status().as_u16());
    }
    statuses.sort_unstable();
    assert_eq!(statuses, [401, 429, 429, 429], "one attempt at a time from one address, and no queue");
    assert_eq!(h.call(attempt(1, PASSWORD)).await.status(), StatusCode::NO_CONTENT, "the turn is given back");
}

#[tokio::test]
async fn a_changed_password_ends_the_sessions_made_with_the_old_one() {
    let mut h = harness(false).await;
    let cookie = h.login().await;
    let settings = || Request::get("/api/settings").header(header::COOKIE, &cookie).body(Body::empty()).unwrap();
    assert_eq!(h.call(settings()).await.status(), StatusCode::OK);
    // The server starts again on the same database, with another password.
    let mut config = (*h.state.config).clone();
    config.password = Some(Secret::new("another password entirely"));
    h.state.config = Arc::new(config);
    assert_eq!(h.call(settings()).await.status(), StatusCode::UNAUTHORIZED);
    let session = Request::get("/auth/session").header(header::COOKIE, &cookie).body(Body::empty()).unwrap();
    assert_eq!(json(h.call(session).await).await["signed_in"], false);
}

#[tokio::test]
async fn a_foreign_origin_is_refused() {
    let h = harness(false).await;
    let request = Request::post("/auth/login")
        .header(header::HOST, "box:5673")
        .header(header::ORIGIN, "http://evil.example")
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(serde_json::json!({ "password": PASSWORD }).to_string()))
        .unwrap();
    assert_eq!(h.call(request).await.status(), StatusCode::FORBIDDEN);
}

#[tokio::test]
async fn the_proxy_adds_the_token_and_strips_cookie_and_origin() {
    let h = harness(false).await;
    h.ready().await;
    let cookie = h.login().await;
    let response = h
        .call(
            Request::get("/engine/api/echo?a=1")
                .header(header::HOST, "box:5673")
                .header(header::ORIGIN, "http://box:5673")
                .header(header::COOKIE, &cookie)
                .header(header::AUTHORIZATION, "Bearer forged")
                .body(Body::empty())
                .unwrap(),
        )
        .await;
    assert_eq!(response.status(), StatusCode::OK);
    let seen = json(response).await;
    assert_eq!(seen["authorization"], format!("Bearer {EDITOR}"));
    assert_eq!(seen["cookie"], serde_json::Value::Null);
    assert_eq!(seen["origin"], serde_json::Value::Null);
    assert_eq!(seen["query"], "a=1");
}

#[tokio::test]
async fn the_proxy_lets_imports_name_only_files_in_the_media_folders() {
    let h = harness(false).await;
    h.ready().await;
    let cookie = h.login().await;
    let media = h.state.config.media_roots[0].join("clip.mov").display().to_string();
    let secret = h.state.config.database_path().display().to_string();
    let post = |body: String, kind: &str| {
        Request::post("/engine/api/echo")
            .header(header::COOKIE, &cookie)
            .header(header::CONTENT_TYPE, kind)
            .body(Body::from(body))
            .unwrap()
    };
    let ok = h.call(post(serde_json::json!({ "path": media }).to_string(), "application/json")).await;
    assert_eq!(ok.status(), StatusCode::OK);
    for kind in ["application/json", "text/plain", "multipart/form-data; boundary=x"] {
        let refused = h.call(post(serde_json::json!({ "path": secret }).to_string(), kind)).await;
        assert_eq!(refused.status(), StatusCode::FORBIDDEN, "{kind}");
    }
    let upload = h.call(post("--x\r\ncontent\r\n--x--".into(), "multipart/form-data; boundary=x")).await;
    assert_eq!(upload.status(), StatusCode::OK);
}

#[tokio::test]
async fn the_websocket_proxy_reaches_the_engine_with_its_token() {
    let h = harness(false).await;
    h.ready().await;
    let cookie = h.login().await;
    let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
    let addr = listener.local_addr().unwrap();
    let app = crate::app::build(h.state.clone());
    tokio::spawn(async move { axum::serve(listener, app).await });

    let mut request = format!("ws://{addr}/engine/ws?token=forged").into_client_request().unwrap();
    request.headers_mut().insert(header::COOKIE, cookie.parse().unwrap());
    let (mut socket, _) = tokio_tungstenite::connect_async(request).await.unwrap();
    socket.send(tokio_tungstenite::tungstenite::Message::text("hi")).await.unwrap();
    let reply = tokio::time::timeout(Duration::from_secs(5), socket.next()).await.unwrap().unwrap().unwrap();
    assert_eq!(reply.into_text().unwrap().as_str(), "echo hi");

    let unsigned = format!("ws://{addr}/engine/ws").into_client_request().unwrap();
    assert!(tokio_tungstenite::connect_async(unsigned).await.is_err());
}

#[tokio::test]
async fn a_websocket_over_the_limit_is_refused_until_one_closes() {
    let h = harness(false).await;
    h.ready().await;
    let cookie = h.login().await;
    let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
    let addr = listener.local_addr().unwrap();
    let app = crate::app::build(h.state.clone());
    tokio::spawn(async move { axum::serve(listener, app).await });
    let open = || {
        let mut request = format!("ws://{addr}/engine/ws").into_client_request().unwrap();
        request.headers_mut().insert(header::COOKIE, cookie.parse().unwrap());
        tokio_tungstenite::connect_async(request)
    };

    let mut sockets = Vec::new();
    for _ in 0..crate::proxy::WS_MAX {
        sockets.push(open().await.unwrap().0);
    }
    let one_more = open().await.map(|_| ());
    let refused = |e: &_| matches!(e, tokio_tungstenite::tungstenite::Error::Http(r) if r.status() == 503);
    assert!(one_more.as_ref().is_err_and(refused), "{one_more:?}");
    sockets.pop().unwrap().close(None).await.unwrap();
    let place = async {
        while open().await.is_err() {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    };
    tokio::time::timeout(Duration::from_secs(5), place).await.expect("the place of a closed connection is free again");
}

#[tokio::test]
async fn the_desktop_access_token_becomes_a_session() {
    let h = harness(true).await;
    let response = h.call(Request::get("/p/1?access=desk-token&x=2").body(Body::empty()).unwrap()).await;
    assert_eq!(response.status(), StatusCode::SEE_OTHER);
    assert_eq!(response.headers().get(header::LOCATION).unwrap(), "/p/1?x=2");
    let cookie =
        response.headers().get(header::SET_COOKIE).unwrap().to_str().unwrap().split(';').next().unwrap().to_owned();
    let api = h.call(Request::get("/api/settings").header(header::COOKIE, &cookie).body(Body::empty()).unwrap()).await;
    assert_eq!(api.status(), StatusCode::OK);
    let wrong = h.call(Request::get("/?access=nope").body(Body::empty()).unwrap()).await;
    assert_eq!(wrong.status(), StatusCode::UNAUTHORIZED);
    let no_password = h
        .call(
            Request::post("/auth/login")
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(r#"{"password":"anything"}"#))
                .unwrap(),
        )
        .await;
    assert_eq!(no_password.status(), StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn jobs_routes_list_and_cancel() {
    let h = harness(false).await;
    h.state.jobs.register(cutroom_core::JobKind { name: "t", concurrency: 1, timeout: Duration::from_secs(30) });
    let job = h
        .state
        .jobs
        .submit("t", Some("p1".into()), serde_json::Value::Null, |ctx| async move {
            ctx.cancel.cancelled().await;
            Ok(serde_json::Value::Null)
        })
        .await
        .unwrap();
    let auth = format!("Bearer {API_TOKEN}");
    let list = h
        .call(
            Request::get("/api/jobs?project=p1&limit=10")
                .header(header::AUTHORIZATION, &auth)
                .body(Body::empty())
                .unwrap(),
        )
        .await;
    let list = json(list).await;
    assert_eq!(list["items"][0]["id"], job.id.to_string());
    assert_eq!(list["next_cursor"], serde_json::Value::Null);
    let bad = h
        .call(Request::get("/api/jobs?limit=0").header(header::AUTHORIZATION, &auth).body(Body::empty()).unwrap())
        .await;
    assert_eq!(bad.status(), StatusCode::BAD_REQUEST);
    assert_eq!(json(bad).await["error"]["code"], "invalid");
    let cancel = h
        .call(
            Request::post(format!("/api/jobs/{}/cancel", job.id))
                .header(header::AUTHORIZATION, &auth)
                .body(Body::empty())
                .unwrap(),
        )
        .await;
    assert_eq!(cancel.status(), StatusCode::OK);
    let missing = h
        .call(
            Request::get(format!("/api/jobs/{}", uuid::Uuid::new_v4()))
                .header(header::AUTHORIZATION, &auth)
                .body(Body::empty())
                .unwrap(),
        )
        .await;
    assert_eq!(missing.status(), StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn a_full_queue_is_429_and_says_when_to_come_back() {
    let h = harness(false).await;
    let patch = serde_json::json!({ "openprocessor_url": "http://127.0.0.1:9", "hearth_url": "http://127.0.0.1:9" });
    let auth = format!("Bearer {API_TOKEN}");
    let send = |method: &str, path: &str, body: &serde_json::Value| {
        let request = Request::builder().method(method).uri(path).header(header::AUTHORIZATION, &auth);
        h.call(request.header(header::CONTENT_TYPE, "application/json").body(Body::from(body.to_string())).unwrap())
    };
    assert_eq!(send("PATCH", "/api/settings", &patch).await.status(), StatusCode::OK);
    h.state.jobs.register(cutroom_core::JobKind { name: "t", concurrency: 1, timeout: Duration::from_secs(30) });
    // The harness has room for eight.
    for _ in 0..8 {
        let held = |ctx: cutroom_core::JobContext| async move {
            ctx.cancel.cancelled().await;
            Ok(serde_json::Value::Null)
        };
        h.state.jobs.submit("t", None, serde_json::Value::Null, held).await.unwrap();
    }
    for (path, body) in [
        ("/api/projects/p1/pull", serde_json::json!({ "item_ids": ["a"] })),
        ("/api/projects/p1/audio/clean", serde_json::json!({ "clip_id": "a" })),
        ("/api/projects/p1/gen/image", serde_json::json!({ "prompt": "a red barn" })),
    ] {
        let full = send("POST", path, &body).await;
        assert_eq!(full.status(), StatusCode::TOO_MANY_REQUESTS, "{path}");
        assert_eq!(full.headers().get(header::RETRY_AFTER).unwrap(), "30", "{path}");
        assert!(json(full).await["error"]["code"].as_str().unwrap().ends_with("busy"), "{path}");
    }
}

#[tokio::test]
async fn settings_never_return_keys() {
    let h = harness(false).await;
    let auth = format!("Bearer {API_TOKEN}");
    let patch = h
        .call(
            Request::patch("/api/settings")
                .header(header::AUTHORIZATION, &auth)
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(r#"{"hearth_url":"http://hearth:8080","hearth_key":"hk-secret"}"#))
                .unwrap(),
        )
        .await;
    assert_eq!(patch.status(), StatusCode::OK);
    let text = json(patch).await;
    assert_eq!(text["hearth_key_set"], true);
    assert!(!text.to_string().contains("hk-secret"));
}

#[tokio::test]
async fn the_domain_routes_are_mounted_behind_the_right_door() {
    let h = harness(false).await;
    let auth = format!("Bearer {API_TOKEN}");
    let get = |path: &str| Request::get(path).header(header::AUTHORIZATION, &auth).body(Body::empty()).unwrap();
    // Behind the session: every domain crate.
    for path in ["/api/gen/models", "/api/op/projects", "/api/voice/capabilities", "/api/tools/keys", "/api/assistant"]
    {
        let anonymous = h.call(Request::get(path).body(Body::empty()).unwrap()).await;
        assert_eq!(anonymous.status(), StatusCode::UNAUTHORIZED, "{path}");
    }
    let models = h.call(get("/api/gen/models")).await;
    assert_eq!(models.status(), StatusCode::OK);
    assert_eq!(json(models).await["available"], false);
    assert_eq!(h.call(get("/api/tools/keys")).await.status(), StatusCode::OK);
    let assistant = h.call(get("/api/assistant")).await;
    assert_eq!(assistant.status(), StatusCode::OK);
    assert!(json(assistant).await["default_model"].is_object());
    let export = h
        .call(
            Request::post("/api/projects/p1/exports/film")
                .header(header::AUTHORIZATION, &auth)
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(r#"{"quality":"high","mixes":[{"mix":"main","version":"00ff00ff00ff00ff"}]}"#))
                .unwrap(),
        )
        .await;
    let status = export.status();
    let started = json(export).await;
    assert_eq!(status, StatusCode::ACCEPTED, "{started}");
    assert_eq!(started["jobs"][0]["kind"], "film_export");
    // The tool server answers without a session and checks its own keys.
    let tools = h.call(Request::get("/tools/projects").body(Body::empty()).unwrap()).await;
    assert_eq!(tools.status(), StatusCode::UNAUTHORIZED);
    let contract = h.call(Request::get("/tools/openapi.json").body(Body::empty()).unwrap()).await;
    assert_eq!(contract.status(), StatusCode::OK);
}

#[tokio::test]
async fn the_page_carries_a_content_security_policy() {
    let h = harness(false).await;
    let page = h.call(Request::get("/p/123").body(Body::empty()).unwrap()).await;
    let policy = page.headers().get(header::CONTENT_SECURITY_POLICY).expect("a policy").to_str().unwrap().to_owned();
    assert!(policy.contains("script-src 'self'"), "{policy}");
    let api = h.call(Request::get("/healthz").body(Body::empty()).unwrap()).await;
    assert_eq!(api.headers()[header::CONTENT_SECURITY_POLICY], "default-src 'none'; sandbox");
}

#[tokio::test]
async fn json_is_compressed_and_video_is_not() {
    let h = harness(false).await;
    h.ready().await;
    let cookie = h.login().await;
    let get = |path: &str| {
        Request::get(path)
            .header(header::COOKIE, &cookie)
            .header(header::ACCEPT_ENCODING, "gzip, br")
            .body(Body::empty())
            .unwrap()
    };
    let json = h.call(get("/engine/api/big.json")).await;
    assert_eq!(json.status(), StatusCode::OK);
    assert_eq!(json.headers().get(header::CONTENT_ENCODING).map(|v| v.to_str().unwrap()), Some("br"));
    let video = h.call(get("/engine/api/clip.mp4")).await;
    assert_eq!(video.status(), StatusCode::OK);
    assert!(video.headers().get(header::CONTENT_ENCODING).is_none());
    let page = h.call(get("/_app/immutable/chunks/app.js")).await;
    assert_eq!(page.headers().get(header::CONTENT_ENCODING).map(|v| v.to_str().unwrap()), Some("br"));
}

#[tokio::test]
async fn hashed_assets_are_cached_for_good_and_the_page_is_revalidated() {
    let h = harness(false).await;
    let asset = h.call(Request::get("/_app/immutable/chunks/app.js").body(Body::empty()).unwrap()).await;
    assert_eq!(asset.status(), StatusCode::OK);
    assert_eq!(asset.headers().get(header::CACHE_CONTROL).unwrap(), "public, max-age=31536000, immutable");
    let missing = h.call(Request::get("/_app/immutable/chunks/gone.js").body(Body::empty()).unwrap()).await;
    assert_eq!(missing.status(), StatusCode::NOT_FOUND);
    assert!(missing.headers().get(header::CACHE_CONTROL).is_none());
    let page = h.call(Request::get("/p/123").body(Body::empty()).unwrap()).await;
    assert_eq!(page.headers().get(header::CACHE_CONTROL).unwrap(), "no-cache");
}

#[test]
fn the_committed_openapi_contract_is_current() {
    let generated = crate::app::openapi().to_pretty_json().unwrap() + "\n";
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    // The server's copy, and the frontend's, which `npm run gen:api` turns into TypeScript types.
    let mut stale = Vec::new();
    for path in [root.join("openapi.json"), root.join("../../frontend/openapi.json")] {
        let committed = std::fs::read_to_string(&path).unwrap_or_default();
        if committed != generated {
            std::fs::write(&path, &generated).unwrap();
            stale.push(path.display().to_string());
        }
    }
    assert!(stale.is_empty(), "{stale:?} were stale and have been rewritten; commit them");
}

#[test]
fn a_parameter_declared_in_the_path_is_in_the_path() {
    let doc = serde_json::to_value(crate::app::openapi()).unwrap();
    let mut misplaced = Vec::new();
    for (path, operations) in doc["paths"].as_object().unwrap() {
        for (method, operation) in operations.as_object().unwrap() {
            for parameter in operation["parameters"].as_array().into_iter().flatten() {
                let name = parameter["name"].as_str().unwrap();
                if parameter["in"] == "path" && !path.contains(&format!("{{{name}}}")) {
                    misplaced.push(format!("{method} {path} {name}"));
                }
            }
        }
    }
    assert!(misplaced.is_empty(), "declared `in: path` but not part of the path: {misplaced:?}");
}

#[test]
fn the_voice_routes_are_in_the_contract() {
    let doc = serde_json::to_value(crate::app::openapi()).unwrap();
    for (method, path) in [
        ("get", "/api/voice/capabilities"),
        ("get", "/api/voice/voices"),
        ("post", "/api/voice/previews"),
        ("get", "/api/voice/previews/{id}"),
        ("post", "/api/projects/{pid}/audio/clean"),
        ("post", "/api/projects/{pid}/audio/separate"),
        ("post", "/api/projects/{pid}/audio/narrate"),
    ] {
        assert!(doc["paths"][path][method].is_object(), "{method} {path} is not in the contract");
    }
    let schemas = &doc["components"]["schemas"];
    assert_eq!(schemas["Capability"]["type"], "string", "generation's schema was replaced");
    assert_eq!(schemas["VoiceCapability"]["type"], "object");
}

#[tokio::test]
async fn a_connection_test_needs_a_session_and_saves_nothing() {
    let h = harness(false).await;
    let send = |cookie: Option<String>, body: serde_json::Value| {
        let mut request = Request::post("/api/settings/check").header(header::CONTENT_TYPE, "application/json");
        if let Some(cookie) = cookie {
            request = request.header(header::COOKIE, cookie);
        }
        request.body(Body::from(body.to_string())).unwrap()
    };
    let typed = serde_json::json!({ "service": "hearth", "url": "http://127.0.0.1:9", "key": "typed-key" });
    assert_eq!(h.call(send(None, typed.clone())).await.status(), StatusCode::UNAUTHORIZED);

    let cookie = h.login().await;
    let found = h.call(send(Some(cookie.clone()), typed)).await;
    assert_eq!(found.status(), StatusCode::OK);
    let found = json(found).await;
    assert_eq!(found["state"], "off");
    assert!(!found.to_string().contains("typed-key"), "{found}");
    let bad = serde_json::json!({ "service": "hearth", "url": "ftp://x" });
    assert_eq!(h.call(send(Some(cookie.clone()), bad)).await.status(), StatusCode::BAD_REQUEST);
    let saved = Request::get("/api/settings").header(header::COOKIE, cookie).body(Body::empty()).unwrap();
    let saved = json(h.call(saved).await).await;
    assert_eq!(saved["hearth_url"], serde_json::Value::Null);
    assert_eq!(saved["hearth_key_set"], false);
}

#[tokio::test]
async fn status_covers_every_suite_service() {
    let h = harness(false).await;
    let cookie = h.login().await;
    let request = Request::get("/api/status").header(header::COOKIE, cookie).body(Body::empty()).unwrap();
    let status = json(h.call(request).await).await;
    for service in ["openprocessor", "hearth", "transcribe", "openspeakers"] {
        assert_eq!(status["suite"][service]["configured"], false, "{service}: {status}");
    }
}

#[tokio::test]
async fn licences_are_served_read_only_as_text_without_a_session() {
    let h = harness(false).await;
    let dir = h.state.config.licenses_dir();
    assert_eq!(Some(dir.as_path()), h.state.config.static_dir.parent().map(|p| p.join("licenses")).as_deref());
    std::fs::create_dir_all(dir.join("scarlet-runtime")).unwrap();
    std::fs::write(dir.join("NOTICE"), "Scarlet — MIT").unwrap();
    std::fs::write(dir.join("scarlet-runtime/whisper.txt"), "whisper.cpp").unwrap();
    std::fs::write(dir.join("index.json"), r#"{"files":["NOTICE"]}"#).unwrap();
    let get = |path: &str| Request::get(path).body(Body::empty()).unwrap();

    let notice = h.call(get("/licenses/NOTICE")).await;
    assert_eq!(notice.status(), StatusCode::OK);
    assert_eq!(notice.headers()[header::CONTENT_TYPE], "text/plain; charset=utf-8");
    let bytes = axum::body::to_bytes(notice.into_body(), 1 << 20).await.unwrap();
    assert_eq!(std::str::from_utf8(&bytes).unwrap(), "Scarlet — MIT");

    let nested = h.call(get("/licenses/scarlet-runtime/whisper.txt")).await;
    assert_eq!(nested.status(), StatusCode::OK);
    let index = h.call(get("/licenses/index.json")).await;
    assert_eq!(index.headers()[header::CONTENT_TYPE], "application/json");
    assert_eq!(json(index).await["files"][0], "NOTICE");

    // No listing, no page fallback, no way out of the folder, no writes.
    for path in
        ["/licenses/", "/licenses/missing.txt", "/licenses/../static/index.html", "/licenses/%2e%2e/static/index.html"]
    {
        assert_eq!(h.call(get(path)).await.status(), StatusCode::NOT_FOUND, "{path}");
    }
    let put = h.call(Request::put("/licenses/NOTICE").body(Body::from("x")).unwrap()).await;
    assert!(put.status().is_client_error(), "{}", put.status());
}

/// A web build behind the home gate, its secret read from a file as `cutroom serve` reads it.
async fn gated() -> Harness {
    let mut h = harness(false).await;
    let file = h.dir.path().join("gate_secret");
    std::fs::write(&file, format!("{GATE_SECRET}\n")).unwrap();
    h.state.gate = Some(Arc::new(Gate::from_file(&file).unwrap()));
    h
}

/// A GET as the gate sends it on: `Remote-User` and, when given, `X-Gate-Secret`.
fn from_gate(path: &str, secret: Option<&str>) -> Request<Body> {
    let mut request = Request::get(path).header("Remote-User", "person");
    if let Some(secret) = secret {
        request = request.header("X-Gate-Secret", secret);
    }
    request.body(Body::empty()).unwrap()
}

#[tokio::test]
async fn the_gate_secret_and_a_remote_user_are_signed_in() {
    let h = gated().await;
    h.ready().await;
    let session = h.call(from_gate("/auth/session", Some(GATE_SECRET))).await;
    assert!(session.headers().get(header::SET_COOKIE).is_none(), "the gate vouches for every request");
    assert_eq!(json(session).await["signed_in"], true);
    let settings = h.call(from_gate("/api/settings", Some(GATE_SECRET))).await;
    assert_eq!(settings.status(), StatusCode::OK);
    assert!(settings.headers().get(header::SET_COOKIE).is_none());
    let mut request = from_gate("/engine/api/echo", Some(GATE_SECRET));
    for name in ["Remote-Email", "Remote-Name", "Remote-Groups"] {
        request.headers_mut().insert(name, "x".parse().unwrap());
    }
    let engine = h.call(request).await;
    assert_eq!(engine.status(), StatusCode::OK);
    let seen = json(engine).await;
    assert_eq!(seen["authorization"], format!("Bearer {EDITOR}"));
    assert_eq!(seen["gate_secret"], serde_json::Value::Null, "the secret stops here");
    assert_eq!(seen["remote"], 0, "who signed in stays here too");

    let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
    let addr = listener.local_addr().unwrap();
    let app = crate::app::build(h.state.clone());
    tokio::spawn(async move { axum::serve(listener, app).await });
    let mut upgrade = format!("ws://{addr}/engine/ws").into_client_request().unwrap();
    upgrade.headers_mut().insert("Remote-User", "person".parse().unwrap());
    upgrade.headers_mut().insert("X-Gate-Secret", GATE_SECRET.parse().unwrap());
    assert!(tokio_tungstenite::connect_async(upgrade).await.is_ok());
}

#[tokio::test]
async fn a_wrong_gate_secret_is_refused_and_the_password_still_works() {
    let h = gated().await;
    h.ready().await;
    for path in ["/api/settings", "/engine/api/echo"] {
        let response = h.call(from_gate(path, Some(WRONG))).await;
        assert_eq!(response.status(), StatusCode::UNAUTHORIZED, "{path}");
    }
    assert_eq!(json(h.call(from_gate("/auth/session", Some(WRONG))).await).await["signed_in"], false);
    let nobody = Request::get("/api/settings").header("X-Gate-Secret", GATE_SECRET).body(Body::empty()).unwrap();
    assert_eq!(h.call(nobody).await.status(), StatusCode::UNAUTHORIZED, "the secret alone names nobody");
    let cookie = h.login().await;
    let mut request = from_gate("/api/settings", Some(WRONG));
    request.headers_mut().insert(header::COOKIE, cookie.parse().unwrap());
    assert_eq!(h.call(request).await.status(), StatusCode::OK);

    let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
    let addr = listener.local_addr().unwrap();
    let app = crate::app::build(h.state.clone());
    tokio::spawn(async move { axum::serve(listener, app).await });
    let mut upgrade = format!("ws://{addr}/engine/ws").into_client_request().unwrap();
    upgrade.headers_mut().insert("Remote-User", "person".parse().unwrap());
    upgrade.headers_mut().insert("X-Gate-Secret", WRONG.parse().unwrap());
    let refused = tokio_tungstenite::connect_async(upgrade).await.err().unwrap();
    let tokio_tungstenite::tungstenite::Error::Http(answer) = refused else { unreachable!("{refused}") };
    assert_eq!(answer.status().as_u16(), 401);
}

#[tokio::test]
async fn without_a_gate_the_headers_are_ignored() {
    let h = harness(false).await;
    h.ready().await;
    for path in ["/api/settings", "/engine/api/echo"] {
        let response = h.call(from_gate(path, Some(GATE_SECRET))).await;
        assert_eq!(response.status(), StatusCode::UNAUTHORIZED, "{path}");
    }
    assert_eq!(json(h.call(from_gate("/auth/session", Some(GATE_SECRET))).await).await["signed_in"], false);
}

const GATE_SIGN_OUT: &str = "https://auth.example.org/logout";

/// [`gated`], with the gate's own sign-out page named.
async fn gated_with_sign_out() -> Harness {
    let mut h = gated().await;
    let gate = Gate::from_file(&h.dir.path().join("gate_secret")).unwrap();
    h.state.gate = Some(Arc::new(gate.with_logout_url(Some(GATE_SIGN_OUT)).unwrap()));
    h
}

/// A sign-out sent on by the gate.
fn gate_sign_out() -> Request<Body> {
    let mut request = from_gate("/auth/logout", Some(GATE_SECRET));
    *request.method_mut() = axum::http::Method::POST;
    request
}

#[tokio::test]
async fn signing_out_behind_the_gate_ends_the_session_and_names_the_gates_sign_out() {
    let h = gated_with_sign_out().await;
    let cookie = h.login().await;
    let mut request = gate_sign_out();
    request.headers_mut().insert(header::COOKIE, cookie.parse().unwrap());
    let out = h.call(request).await;
    assert_eq!(out.status(), StatusCode::OK);
    assert!(out.headers()[header::SET_COOKIE].to_str().unwrap().contains("Max-Age=0"));
    assert_eq!(json(out).await, serde_json::json!({ "redirect": GATE_SIGN_OUT }));
    let after = Request::get("/api/settings").header(header::COOKIE, &cookie).body(Body::empty()).unwrap();
    assert_eq!(h.call(after).await.status(), StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn a_sign_out_names_no_other_page_without_the_gate_or_the_setting() {
    // With the password on this computer: the way back in when the gate is down.
    let h = gated_with_sign_out().await;
    let own = Request::post("/auth/logout").body(Body::empty()).unwrap();
    assert_eq!(h.call(own).await.status(), StatusCode::NO_CONTENT);
    let h = gated().await;
    assert_eq!(h.call(gate_sign_out()).await.status(), StatusCode::NO_CONTENT);
}

#[tokio::test]
async fn a_remote_user_without_the_secret_is_logged_once_per_peer() {
    let h = gated().await;
    let (captured, _log) = capture(tracing::Level::WARN);
    for last in [1, 1, 2, 1, 2] {
        let mut request = from_gate("/api/settings", None);
        request.extensions_mut().insert(ConnectInfo(SocketAddr::from(([192, 0, 2, last], 40_000))));
        assert_eq!(h.call(request).await.status(), StatusCode::UNAUTHORIZED);
    }
    let log = captured.text();
    assert_eq!(log.matches("without the gate's secret").count(), 2, "{log}");
    assert!(log.contains("192.0.2.1") && log.contains("192.0.2.2"), "{log}");
    assert!(!log.contains("person"), "{log}");
}

#[tokio::test]
async fn a_request_another_page_made_is_refused() {
    let h = gated().await;
    h.ready().await;
    let cookie = h.login().await;
    let paths = ["/api/settings", "/engine/api/echo"];
    for (site, expected) in [
        ("cross-site", StatusCode::FORBIDDEN),
        ("same-site", StatusCode::FORBIDDEN),
        ("another word", StatusCode::FORBIDDEN),
        ("same-origin", StatusCode::OK),
        ("none", StatusCode::OK),
    ] {
        for path in paths {
            let mut by_gate = from_gate(path, Some(GATE_SECRET));
            by_gate.headers_mut().insert("Sec-Fetch-Site", site.parse().unwrap());
            assert_eq!(h.call(by_gate).await.status(), expected, "gate {site} {path}");
            let by_cookie = Request::get(path).header(header::COOKIE, &cookie).header("Sec-Fetch-Site", site);
            let answer = h.call(by_cookie.body(Body::empty()).unwrap()).await;
            assert_eq!(answer.status(), expected, "cookie {site} {path}");
        }
    }
    // The assistant's tools send their own token, which no page can make a browser send.
    let by_token = Request::get("/api/settings")
        .header(header::AUTHORIZATION, format!("Bearer {API_TOKEN}"))
        .header("Sec-Fetch-Site", "cross-site");
    assert_eq!(h.call(by_token.body(Body::empty()).unwrap()).await.status(), StatusCode::OK);
}

#[tokio::test]
async fn the_gate_does_not_lift_the_origin_check() {
    let h = gated().await;
    let mut request = from_gate("/api/tools/keys", Some(GATE_SECRET));
    *request.method_mut() = axum::http::Method::POST;
    request.headers_mut().insert(header::HOST, "cutroom.example".parse().unwrap());
    request.headers_mut().insert(header::ORIGIN, "https://evil.example".parse().unwrap());
    assert_eq!(h.call(request).await.status(), StatusCode::FORBIDDEN);
}

#[tokio::test]
async fn the_gate_secret_is_removed_on_every_route() {
    let h = gated().await;
    let probe = axum::Router::new()
        .route("/probe", get(|headers: HeaderMap| async move { headers.contains_key("x-gate-secret").to_string() }))
        .layer(axum::middleware::from_fn_with_state(h.state.clone(), crate::auth::admit_gate));
    for secret in [GATE_SECRET, WRONG] {
        let response = probe.clone().oneshot(from_gate("/probe", Some(secret))).await.unwrap();
        let body = axum::body::to_bytes(response.into_body(), 16).await.unwrap();
        assert_eq!(&body[..], b"false", "{secret}");
    }
}
