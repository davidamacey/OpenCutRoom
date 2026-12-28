//! A fake engine on a loopback port and a fake server, for the route tests. The engine's answers carry paths, a place,
//! operations and a token on purpose: none of them may come out of a tool.

use std::sync::{Arc, Mutex};

use axum::body::Body;
use axum::extract::{Path, State};
use axum::http::{HeaderMap, Request, StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::{Json, Router};
use serde_json::{Value, json};
use tower::ServiceExt;

use crate::host::{EngineEndpoint, FILM_JOB_KIND, FilmQuality, HostError, HostJob, JobState, ModelChoice};
use crate::host::{HostError as Failure, LibraryFound, LibraryItem, LibrarySearch, Tools, ToolsHost};
use crate::keys::Scope;

pub(crate) const ENGINE_TOKEN: &str = "sct_engine0123456789engine0123456789";

/// What the fake engine holds; tests change it before calling.
#[derive(Default)]
pub(crate) struct World {
    pub tasks: Vec<Value>,
    pub created: Vec<Value>,
    pub chat_model: Option<Value>,
    pub head: Option<String>,
    pub projects_made: Vec<Value>,
}

type Shared = Arc<Mutex<World>>;

fn summaries(world: &World) -> Value {
    let one = |id: &str, name: &str, updated: &str, archived: bool| {
        json!({
            "id": id, "name": name, "updatedAt": updated, "archived": archived, "head": world.head,
            "mediaCount": 3, "duration": 61.4, "pendingChanges": 2,
            "activity": [{"kind": "importing", "fraction": 0.4}],
            "settings": {"fps": 30}, "sizeBytes": 12
        })
    };
    json!({"projects": [
        one("p1", "Summer at the lake", "2026-08-02T10:00:00Z", false),
        one("p2", "Birthday", "2026-09-01T10:00:00Z", false),
        one("p3", "Old one", "2026-10-01T10:00:00Z", true),
    ]})
}

fn view(world: &World, id: &str) -> Value {
    let media = |kind: &str, name: &str, missing: bool| {
        json!({
            "id": name, "kind": kind, "name": name, "missing": missing, "path": "/srv/footage/private/clip.mp4",
            "gps": {"lat": 48.858_370, "lon": 2.294_481}
        })
    };
    let mut project = json!({
        "id": id, "name": "Summer at the lake", "head": world.head,
        "media": [media("video", "a.mp4", false), media("video", "b.mp4", true), media("audio", "song.wav", false)]
    });
    if let Some(model) = &world.chat_model {
        project["chatModel"] = model.clone();
    }
    json!({ "project": project })
}

async fn engine_get(State(world): State<Shared>, headers: HeaderMap, Path(path): Path<String>) -> Response {
    if headers.get(header::AUTHORIZATION).and_then(|v| v.to_str().ok()) != Some(&format!("Bearer {ENGINE_TOKEN}")) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    let world = world.lock().unwrap();
    let parts: Vec<&str> = path.split('/').collect();
    let answer = match parts.as_slice() {
        ["projects"] => summaries(&world),
        ["projects", id] if *id == "p1" || *id == "p2" => view(&world, id),
        ["projects", _, "changes"] => json!({"changes": [
            {"id": "c1", "description": "Trimmed the silences", "createdAt": "2026-08-01T00:00:00Z",
             "ops": [{"op": "removeClip"}]},
            {"id": "c2", "description": "Added music from /srv/footage/private/song.wav filmed at 48.858370,2.294481",
             "createdAt": "2026-08-02T00:00:00Z"}
        ]}),
        ["projects", _, "tasks"] => json!({ "tasks": world.tasks }),
        ["skills"] => json!({"skills": [
            {"id": "s1", "name": "vertical-short", "content": "secret recipe", "enabled": true},
            {"id": "s2", "name": "off", "content": "", "enabled": false},
            {"id": "s3", "name": "prompt-reel", "content": "secret recipe", "enabled": true}
        ]}),
        _ => {
            return (StatusCode::NOT_FOUND, Json(json!({"error": {"code": "not_found", "message": "no"}})))
                .into_response();
        }
    };
    Json(answer).into_response()
}

async fn engine_create(State(world): State<Shared>, Path(id): Path<String>, Json(body): Json<Value>) -> Response {
    let mut world = world.lock().unwrap();
    world.created.push(body.clone());
    // The engine always saves a context object, at least with the branch it filled in.
    let context = if body["context"].is_null() { json!({"branch": "main"}) } else { body["context"].clone() };
    let task = json!({
        "id": format!("t{}", world.created.len()), "projectId": id, "kind": body["kind"], "state": "queued",
        "agent": body["agent"], "instruction": body["instruction"], "context": context
    });
    world.tasks.push(task.clone());
    (StatusCode::CREATED, Json(json!({ "task": task }))).into_response()
}

async fn engine_new_project(State(world): State<Shared>, Json(body): Json<Value>) -> Response {
    let mut world = world.lock().unwrap();
    world.projects_made.push(body.clone());
    let project = json!({"id": format!("new{}", world.projects_made.len()), "name": body["name"], "path": "/srv/x"});
    (StatusCode::CREATED, Json(json!({ "project": project }))).into_response()
}

/// What a pull was asked: project, library, ids.
pub(crate) type Pull = (String, Option<String>, Vec<String>);

#[derive(Clone)]
pub(crate) struct FakeHost {
    tools: Tools,
    pub endpoint: Option<EngineEndpoint>,
    pub default_model: Option<ModelChoice>,
    pub jobs: Arc<Mutex<Vec<HostJob>>>,
    pub films: Arc<Mutex<Vec<(String, String, FilmQuality)>>>,
    pub searches: Arc<Mutex<Vec<LibrarySearch>>>,
    pub pulls: Arc<Mutex<Vec<Pull>>>,
    /// Held for writing, a start that was asked for does not answer yet.
    pub starts: Arc<tokio::sync::RwLock<()>>,
}

impl ToolsHost for FakeHost {
    fn tools(&self) -> &Tools {
        &self.tools
    }

    fn engine(&self) -> Option<EngineEndpoint> {
        self.endpoint.clone()
    }

    fn default_model(&self) -> impl Future<Output = Option<ModelChoice>> + Send {
        std::future::ready(self.default_model.clone())
    }

    fn active_jobs(&self, project: &str, limit: u32) -> impl Future<Output = Result<Vec<HostJob>, HostError>> + Send {
        let jobs = self.jobs.lock().unwrap();
        let mine = jobs.iter().filter(|j| j.project.as_deref() == Some(project) && j.state.is_active());
        std::future::ready(Ok(mine.take(limit as usize).cloned().collect()))
    }

    fn export_jobs(
        &self,
        project: Option<&str>,
        limit: u32,
    ) -> impl Future<Output = Result<Vec<HostJob>, HostError>> + Send {
        let jobs = self.jobs.lock().unwrap();
        let mine = jobs.iter().filter(|j| project.is_none_or(|p| j.project.as_deref() == Some(p)));
        std::future::ready(Ok(mine.take(limit as usize).cloned().collect()))
    }

    fn start_film_export(
        &self,
        project: &str,
        version: &str,
        quality: FilmQuality,
    ) -> impl Future<Output = Result<HostJob, HostError>> + Send {
        self.films.lock().unwrap().push((project.to_owned(), version.to_owned(), quality));
        let job = job("j-new", project, JobState::Queued);
        let (starts, jobs) = (Arc::clone(&self.starts), Arc::clone(&self.jobs));
        async move {
            let _started = starts.read().await;
            jobs.lock().unwrap().push(job.clone());
            Ok(job)
        }
    }

    fn find_library(&self, search: LibrarySearch) -> impl Future<Output = Result<LibraryFound, Failure>> + Send {
        self.searches.lock().unwrap().push(search);
        let item = |id: &str, name: &str| LibraryItem {
            id: id.to_owned(),
            name: name.to_owned(),
            date: Some("2026-07-01T10:00:00".into()),
        };
        let items = vec![item("a1", "lake.mp4"), item("a2", "/srv/family/48.858370,2.294481.jpg")];
        std::future::ready(Ok(LibraryFound { library: "family".into(), items }))
    }

    fn pull_items(
        &self,
        project: &str,
        library: Option<String>,
        ids: Vec<String>,
    ) -> impl Future<Output = Result<String, Failure>> + Send {
        let mut pulls = self.pulls.lock().unwrap();
        pulls.push((project.to_owned(), library, ids));
        let (starts, id) = (Arc::clone(&self.starts), format!("pull-{}", pulls.len()));
        async move {
            let _started = starts.read().await;
            Ok(id)
        }
    }
}

pub(crate) fn job(id: &str, project: &str, state: JobState) -> HostJob {
    HostJob {
        id: id.to_owned(),
        kind: FILM_JOB_KIND.to_owned(),
        project: Some(project.to_owned()),
        state,
        progress: if state == JobState::Succeeded { 1.0 } else { 0.25 },
        result: (state == JobState::Succeeded)
            .then(|| json!({"film": "/data/films/Lake 2026-08-02.mp4", "bytes": 5, "ingest": {"state": "left"}})),
        error: None,
        updated_at: 1,
    }
}

/// A running fake engine, a fake server and one key of each scope.
pub(crate) struct Setup {
    pub host: FakeHost,
    pub world: Shared,
    pub read: String,
    pub run: String,
    app: Router,
    _dir: tempfile::TempDir,
}

pub(crate) async fn setup() -> Setup {
    setup_with(Some("https://cut.example"), |_| {}).await
}

pub(crate) async fn setup_with(public_url: Option<&str>, change: impl FnOnce(&mut FakeHost)) -> Setup {
    let world: Shared = Arc::default();
    {
        let mut world = world.lock().unwrap();
        world.head = Some("v7".into());
        world.chat_model = Some(json!({"agent": "lmstudio", "model": "glimmer"}));
    }
    let engine = Router::new()
        .route("/api/{*path}", get(engine_get))
        .route("/api/projects/{id}/tasks", get(tasks_of).post(engine_create))
        .route("/api/projects", get(list_of).post(engine_new_project))
        .with_state(Arc::clone(&world));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base_url = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(listener, engine).await.unwrap() });

    let dir = tempfile::tempdir().unwrap();
    let data = dir.path().display().to_string();
    let config = cutroom_core::Config::from_lookup(|key| match key {
        "CUTROOM_ACCESS_TOKEN" => Some("t".into()),
        "CUTROOM_DATA" => Some(data.clone()),
        _ => None,
    })
    .unwrap();
    let tools = Tools::open(&config, public_url.map(str::to_owned)).await.unwrap();
    let read = tools.keys().create("look", Scope::Read).await.unwrap().key;
    let run = tools.keys().create("work", Scope::ReadRun).await.unwrap().key;
    let mut host = FakeHost {
        tools,
        endpoint: Some(EngineEndpoint { base_url, token: ENGINE_TOKEN.into() }),
        default_model: None,
        jobs: Arc::default(),
        films: Arc::default(),
        searches: Arc::default(),
        pulls: Arc::default(),
        starts: Arc::default(),
    };
    change(&mut host);
    let app = crate::router::<FakeHost>().merge(crate::key_router::<FakeHost>()).with_state(host.clone());
    Setup { host, world, read, run, app, _dir: dir }
}

async fn list_of(State(world): State<Shared>, headers: HeaderMap) -> Response {
    engine_get(State(world), headers, Path("projects".into())).await
}

async fn tasks_of(State(world): State<Shared>, headers: HeaderMap) -> Response {
    engine_get(State(world), headers, Path("projects/p1/tasks".into())).await
}

impl Setup {
    pub(crate) async fn call(&self, method: &str, uri: &str, key: Option<&str>, body: Option<Value>) -> (u16, Value) {
        let mut request = Request::builder().method(method).uri(uri);
        if let Some(key) = key {
            request = request.header(header::AUTHORIZATION, format!("Bearer {key}"));
        }
        let body = match body {
            Some(body) => {
                request = request.header(header::CONTENT_TYPE, "application/json");
                Body::from(body.to_string())
            }
            None => Body::empty(),
        };
        let response = self.app.clone().oneshot(request.body(body).unwrap()).await.unwrap();
        let status = response.status().as_u16();
        let bytes = axum::body::to_bytes(response.into_body(), 1 << 20).await.unwrap();
        let json = if bytes.is_empty() { Value::Null } else { serde_json::from_slice(&bytes).unwrap() };
        (status, json)
    }
}
