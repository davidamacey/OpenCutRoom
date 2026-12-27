//! Helpers shared by the crate's tests: a throwaway HTTP server and folder.

use std::{
    future::{Future, ready},
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
};

use axum::{
    Router,
    body::Bytes,
    extract::Request,
    http::StatusCode,
    response::{IntoResponse as _, Response},
};
use serde_json::json;
use tokio_util::sync::CancellationToken;

use crate::{
    engine::{EngineConnection, HttpEngine},
    error::GenError,
    provider::{
        BoxFuture, Capability, Catalog, GenModel, GenerationProvider, ImageRequest, ModelKind, Picture, Shown,
        VideoRequest, VideoState,
    },
    takes::{NewTake, Take, TakePage, TakesStore},
};

/// A request a fake server received.
#[derive(Debug, Clone)]
pub(crate) struct Seen {
    pub method: String,
    pub path: String,
    pub authorization: Option<String>,
    pub body: String,
}

pub(crate) type Log = Arc<Mutex<Vec<Seen>>>;

/// Serve `answer` for every request on a loopback port, recording what arrives. Returns the base URL.
pub(crate) async fn serve<F>(answer: F) -> (String, Log)
where
    F: Fn(&Seen) -> Response + Clone + Send + Sync + 'static,
{
    let log = Log::default();
    let recorder = Arc::clone(&log);
    let app = Router::new().fallback(move |request: Request| {
        let recorder = Arc::clone(&recorder);
        let answer = answer.clone();
        async move {
            let (parts, body) = request.into_parts();
            let bytes: Bytes = axum::body::to_bytes(body, 8 * 1024 * 1024).await.unwrap_or_default();
            let seen = Seen {
                method: parts.method.to_string(),
                path: parts.uri.path_and_query().map(ToString::to_string).unwrap_or_default(),
                authorization: parts.headers.get("authorization").and_then(|v| v.to_str().ok()).map(str::to_string),
                body: String::from_utf8_lossy(&bytes).into_owned(),
            };
            let response = answer(&seen);
            recorder.lock().unwrap().push(seen);
            response
        }
    });
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    (format!("http://{address}"), log)
}

/// A new empty folder, removed when dropped.
pub(crate) struct Folder(PathBuf);

impl Folder {
    pub(crate) fn new() -> Self {
        let path = std::env::temp_dir().join(format!("cutroom-gen-{}", uuid::Uuid::new_v4().simple()));
        std::fs::create_dir_all(&path).unwrap();
        Self(path)
    }

    pub(crate) fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// A takes repository in memory, newest first.
#[derive(Clone, Default)]
pub(crate) struct MemoryTakes(Arc<Mutex<Vec<Take>>>);

impl MemoryTakes {
    fn find(&self, id: uuid::Uuid) -> Result<Take, GenError> {
        let found = self.0.lock().unwrap().iter().find(|t| t.id == id).cloned();
        found.ok_or_else(|| GenError::NotFound("That take does not exist.".into()))
    }

    pub(crate) fn of(&self, clip: &str) -> Vec<Take> {
        self.0.lock().unwrap().iter().rev().filter(|t| t.clip.as_deref() == Some(clip)).cloned().collect()
    }
}

impl TakesStore for MemoryTakes {
    fn insert(&self, new: NewTake) -> impl Future<Output = Result<Take, GenError>> + Send {
        let mut rows = self.0.lock().unwrap();
        let take = Take {
            id: uuid::Uuid::new_v4(),
            project: new.project,
            clip: new.clip,
            media_id: new.media_id,
            job: new.job,
            provider: new.provider,
            model: new.model,
            prompt: new.prompt,
            used_at: None,
            created_at: i64::try_from(rows.len()).unwrap_or_default(),
        };
        rows.push(take.clone());
        ready(Ok(take))
    }

    fn take(&self, id: uuid::Uuid) -> impl Future<Output = Result<Take, GenError>> + Send {
        ready(self.find(id))
    }

    fn mark_used(&self, id: uuid::Uuid) -> impl Future<Output = Result<Take, GenError>> + Send {
        for take in self.0.lock().unwrap().iter_mut().filter(|t| t.id == id) {
            take.used_at = Some(1);
        }
        ready(self.find(id))
    }

    fn list(
        &self,
        project: String,
        clip: String,
        cursor: Option<String>,
        limit: u32,
    ) -> impl Future<Output = Result<TakePage, GenError>> + Send {
        let mut items: Vec<Take> = self.of(&clip).into_iter().filter(|t| t.project == project).collect();
        if let Some(cursor) = cursor {
            let at = items.iter().position(|t| t.id.to_string() == cursor).unwrap();
            items.drain(..=at);
        }
        let more = items.len() > limit as usize;
        items.truncate(limit as usize);
        let next_cursor = more.then(|| items.last().map(|t| t.id.to_string())).flatten();
        ready(Ok(TakePage { items, next_cursor }))
    }

    fn in_use(
        &self,
        project: String,
        clip: String,
        shown: Option<String>,
    ) -> impl Future<Output = Result<Option<uuid::Uuid>, GenError>> + Send {
        let takes: Vec<Take> = self.of(&clip).into_iter().filter(|t| t.project == project).collect();
        let on_timeline = takes.iter().find(|t| Some(&t.media_id) == shown.as_ref());
        let used = || takes.iter().filter(|t| t.used_at.is_some()).max_by_key(|t| t.used_at);
        ready(Ok(on_timeline.or_else(used).map(|t| t.id)))
    }
}

pub(crate) const PNG: &[u8] = b"\x89PNG\r\n\x1a\nrest";

/// A generation server that answers at once and remembers what it was asked.
#[derive(Default)]
pub(crate) struct FakeProvider {
    pub videos: Mutex<Vec<VideoRequest>>,
    pub rewrites: Mutex<Vec<String>>,
    /// The labels of the pictures each rewrite was shown.
    pub shown: Mutex<Vec<Vec<&'static str>>>,
    /// Fired once a video has been saved, to cancel a job between the download and the import.
    pub cancel_on_save: Option<CancellationToken>,
}

fn model(id: &str, kind: ModelKind, capabilities: &[Capability]) -> GenModel {
    GenModel {
        id: id.into(),
        name: id.into(),
        kind,
        capabilities: capabilities.to_vec(),
        available: true,
        state: "stopped".into(),
        reason: None,
        summary: None,
        best_for: None,
        sizes: vec!["960x544".into()],
        default_size: "960x544".into(),
        default_seconds: Some(5.0),
        max_seconds: Some(10.0),
    }
}

impl GenerationProvider for FakeProvider {
    fn capabilities(&self) -> &'static [Capability] {
        &[Capability::T2v, Capability::I2v, Capability::LastFrame, Capability::Image]
    }

    fn catalog(&self) -> BoxFuture<'_, Result<Catalog, GenError>> {
        Box::pin(async {
            Ok(Catalog {
                models: vec![
                    model("pic", ModelKind::Image, &[Capability::Image]),
                    model("vid", ModelKind::Video, &[Capability::T2v, Capability::I2v]),
                    model("words-only", ModelKind::Video, &[Capability::T2v]),
                    model("bridge", ModelKind::Video, &[Capability::T2v, Capability::I2v, Capability::LastFrame]),
                ],
                chat_model: Some("chat".into()),
            })
        })
    }

    fn image<'a>(&'a self, _: &'a ImageRequest) -> BoxFuture<'a, Result<Picture, GenError>> {
        Box::pin(async { Ok(Picture { bytes: PNG.to_vec(), content_type: "image/png".into() }) })
    }

    fn start_video<'a>(&'a self, request: &'a VideoRequest) -> BoxFuture<'a, Result<String, GenError>> {
        self.videos.lock().unwrap().push(request.clone());
        Box::pin(async { Ok("video-1".into()) })
    }

    fn video_state<'a>(&'a self, _: &'a str) -> BoxFuture<'a, Result<VideoState, GenError>> {
        Box::pin(async { Ok(VideoState::Completed) })
    }

    fn save_video<'a>(&'a self, _: &'a str, target: &'a Path) -> BoxFuture<'a, Result<(), GenError>> {
        Box::pin(async move {
            std::fs::write(target, b"MP4")?;
            if let Some(cancel) = &self.cancel_on_save {
                cancel.cancel();
            }
            Ok(())
        })
    }

    fn rewrite<'a>(
        &'a self,
        _: &'a str,
        _: &'a str,
        user: &'a str,
        pictures: &'a [Shown],
    ) -> BoxFuture<'a, Result<String, GenError>> {
        self.shown.lock().unwrap().push(pictures.iter().map(|p| p.label).collect());
        self.rewrites.lock().unwrap().push(user.to_string());
        Box::pin(async { Ok("rewritten".into()) })
    }
}

/// An engine with one video track: clip `a` (media `m1`) from 0 to 4 s, a gap to 7 s, clip `b` from 7 to 10 s.
pub(crate) async fn engine() -> (HttpEngine, Log) {
    let (url, log) = serve(|seen| {
        let path = seen.path.as_str();
        if path.ends_with("?view=header") {
            r#"{"project":{"id":"p1","head":"v7","settings":{"fps":25}}}"#.into_response()
        } else if path.ends_with("/branches") {
            r#"{"branches":[{"name":"main","head":"v7","settings":{"fps":25}},
                {"name":"9:16","head":"v9","settings":{"fps":50}}]}"#
                .into_response()
        } else if path.contains("/timeline?") {
            json!({ "timeline": { "tracks": [{ "id": "V1", "kind": "video", "clips": [
                { "id": "a", "kind": "media", "timelineIn": 0, "sourceIn": 0, "sourceOut": 4, "mediaId": "m1" },
                { "id": "b", "kind": "media", "timelineIn": 7, "sourceIn": 0, "sourceOut": 3, "mediaId": "m2" }] }] } })
            .to_string()
            .into_response()
        } else if path.contains("/frame?") {
            ([("content-type", "image/jpeg")], vec![0xFF_u8, 0xD8, 0xFF]).into_response()
        } else if path.ends_with("/media/import") {
            (StatusCode::CREATED, r#"{"media":{"id":"new-media","status":"ingesting"}}"#).into_response()
        } else if path.contains("/media?mediaId=") {
            r#"{"media":[{"id":"new-media","status":"ready","duration":2.5}]}"#.into_response()
        } else if path.ends_with("/changes?summary=true") {
            (StatusCode::CREATED, r#"{"change":{"id":"change-1"}}"#).into_response()
        } else {
            (StatusCode::NOT_FOUND, r#"{"error":{"code":"not_found","message":"no route"}}"#).into_response()
        }
    })
    .await;
    let connection = EngineConnection { base_url: url, token: "editor".into() };
    (HttpEngine::new(Arc::new(move || Some(connection.clone()))).unwrap(), log)
}

/// The recorded request whose path contains `part`.
pub(crate) fn sent(log: &Log, part: &str) -> Option<Seen> {
    log.lock().unwrap().iter().find(|s| s.path.contains(part)).cloned()
}
