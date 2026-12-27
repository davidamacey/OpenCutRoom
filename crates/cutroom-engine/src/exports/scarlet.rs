//! [`ExportEngine`] over the server's [`EngineClient`]: the Scarlet v0.1.1666 routes the export jobs call
//! (`packages/shared/src/client.ts`: `project`, `requestRender`, `waitForRender`, `releaseRender`, `renderFileUrl`,
//! `handoff`, `branches`, `exportReports`, and `DELETE /devices/handoffs/:id`).

use std::path::Path;
use std::time::Duration;

use futures_util::StreamExt;
use reqwest::Method;
use serde::Deserialize;
use serde_json::{Value, json};
use tokio::io::AsyncWriteExt;

use super::ExportError;
use super::engine::{CutInfo, ExportEngine, HandoffBundle, Render, RenderSpec, Shape};
use crate::client::{ClientError, EngineClient};

/// Timeout of a short call.
const CALL: Duration = Duration::from_secs(60);
/// The engine may hold a render wait this long past the asked seconds before the call gives up.
const WAIT_MARGIN: Duration = Duration::from_secs(30);
/// Longest a render download may take.
const DOWNLOAD: Duration = Duration::from_secs(2 * 60 * 60);
/// Longest the engine may take to plan a handoff folder.
const HANDOFF: Duration = Duration::from_secs(600);

#[expect(clippy::needless_pass_by_value, reason = "the shape `map_err` takes")]
fn engine(error: ClientError) -> ExportError {
    ExportError::Engine(error.to_string())
}

fn segment(id: &str) -> String {
    percent_encoding::utf8_percent_encode(id, percent_encoding::NON_ALPHANUMERIC).to_string()
}

#[derive(Deserialize)]
struct RenderAnswer {
    render: Render,
}

impl ExportEngine for EngineClient {
    async fn cut(&self, project_id: &str, version: &str) -> Result<CutInfo, ExportError> {
        let path = format!("/projects/{}", segment(project_id));
        let project: Value = self.call(Method::GET, &path, None, CALL).await.map_err(engine)?;
        let path = format!("/projects/{}/timeline?version={}", segment(project_id), segment(version));
        let timeline: Value = self.call(Method::GET, &path, None, CALL).await.map_err(engine)?;
        CutInfo::from_engine(&project, &timeline)
    }

    async fn mix_shape(&self, project_id: &str, mix: &str) -> Result<Shape, ExportError> {
        let path = format!("/projects/{}", segment(project_id));
        let project: Value = self.call(Method::GET, &path, None, CALL).await.map_err(engine)?;
        let path = format!("/projects/{}/branches", segment(project_id));
        let branches: Value = self.call(Method::GET, &path, None, CALL).await.map_err(engine)?;
        Shape::of_mix(&project, &branches, mix)
    }

    async fn export_report(&self, project_id: &str, render_id: &str, wait: Duration) -> Result<Value, ExportError> {
        let path = format!(
            "/projects/{}/export-reports?renderId={}&wait={}",
            segment(project_id),
            segment(render_id),
            wait.as_secs()
        );
        let mut answer: Value =
            self.call(Method::GET, &path, None, wait.saturating_add(WAIT_MARGIN)).await.map_err(engine)?;
        match answer["exports"].get_mut(0) {
            Some(report) => Ok(report.take()),
            None => Err(ExportError::Engine("it sent no report".into())),
        }
    }

    async fn request_render(&self, project_id: &str, spec: &RenderSpec) -> Result<Render, ExportError> {
        let body = serde_json::to_value(spec).map_err(|e| ExportError::Invalid(e.to_string()))?;
        // The engine draws a mix with its own settings only when asked for it by name; [`run_film`](super::run_film)
        // checks what it was drawn with.
        let mut path = format!("/projects/{}/renders", segment(project_id));
        if let Some(mix) = &spec.mix {
            path = format!("{path}?branch={}", segment(mix));
        }
        let answer: RenderAnswer = self.call(Method::POST, &path, Some(&body), CALL).await.map_err(engine)?;
        Ok(answer.render)
    }

    async fn wait_render(&self, render_id: &str, wait: Duration) -> Result<Render, ExportError> {
        let path = format!("/renders/{}?wait={}", segment(render_id), wait.as_secs().max(1));
        let answer: RenderAnswer =
            self.call(Method::GET, &path, None, wait.saturating_add(WAIT_MARGIN)).await.map_err(engine)?;
        Ok(answer.render)
    }

    async fn release_render(&self, render_id: &str, owner: &str) -> Result<(), ExportError> {
        let path = format!("/renders/{}/owners/{}", segment(render_id), segment(owner));
        self.call_empty(Method::DELETE, &path, CALL).await.map_err(engine)
    }

    async fn download_render(&self, render_id: &str, dest: &Path) -> Result<(), ExportError> {
        let reply = self.stream(&format!("/renders/{}/file", segment(render_id)), DOWNLOAD).await.map_err(engine)?;
        let mut file = tokio::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(dest)
            .await
            .map_err(ExportError::io("create the film file"))?;
        let mut body = reply.bytes_stream();
        while let Some(chunk) = body.next().await {
            let chunk = chunk.map_err(|e| ExportError::Engine(format!("the film download broke off: {e}")))?;
            file.write_all(&chunk).await.map_err(ExportError::io("write the film"))?;
        }
        file.flush().await.map_err(ExportError::io("write the film"))?;
        file.sync_all().await.map_err(ExportError::io("write the film"))
    }

    async fn handoff(
        &self,
        project_id: &str,
        version: &str,
        branch: Option<&str>,
        folder: &str,
        processed_audio: bool,
    ) -> Result<HandoffBundle, ExportError> {
        let mut body = json!({ "folder": folder });
        if processed_audio {
            body["includeProcessedAudio"] = json!(true);
        }
        let mut path = format!("/projects/{}/versions/{}/handoff", segment(project_id), segment(version));
        if let Some(branch) = branch {
            path = format!("{path}?branch={}", segment(branch));
        }
        self.call(Method::POST, &path, Some(&body), HANDOFF).await.map_err(engine)
    }

    async fn release_handoff(&self, staging: &str) -> Result<(), ExportError> {
        self.call_empty(Method::DELETE, &format!("/devices/handoffs/{}", segment(staging)), CALL).await.map_err(engine)
    }
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};

    use axum::Json;
    use axum::extract::{Path as UrlPath, Query};
    use axum::http::StatusCode;
    use axum::routing::{delete, get, post};
    use cutroom_core::Secret;
    use tokio::sync::watch;
    use wiremock::matchers::{method, path, query_param};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    use super::*;
    use crate::exports::Quality;
    use crate::supervisor::{EngineHandle, EngineReady, EngineStatus};

    type Seen = Arc<Mutex<Vec<Value>>>;

    async fn fake_engine(seen: Seen) -> EngineClient {
        let posted = Arc::clone(&seen);
        let app = axum::Router::new()
            .route(
                "/api/projects/{id}/renders",
                post(move |Json(body): Json<Value>| {
                    let posted = Arc::clone(&posted);
                    async move {
                        posted.lock().expect("lock").push(body.clone());
                        Json(json!({"render": {"id": "r1", "version": body["version"], "state": "queued"}}))
                    }
                }),
            )
            .route(
                "/api/renders/{id}",
                get(|UrlPath(id): UrlPath<String>, Query(q): Query<std::collections::HashMap<String, String>>| async move {
                    Json(json!({"render": {"id": id, "version": "00ff00ff00ff00ff", "state": "done",
                        "progress": 1.0, "waited": q.get("wait")}}))
                }),
            )
            .route("/api/renders/{id}/owners/{owner}", delete(|| async { StatusCode::NO_CONTENT }))
            .route("/api/devices/handoffs/{id}", delete(|| async { StatusCode::NO_CONTENT }))
            .route("/api/renders/{id}/file", get(|| async { "frames" }));
        let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0)).await.expect("bind");
        let port = listener.local_addr().expect("addr").port();
        tokio::spawn(async move { axum::serve(listener, app).await });
        client_on(port)
    }

    fn client_on(port: u16) -> EngineClient {
        let ready = EngineReady { port, editor_token: Secret::new("ed"), version: None };
        let (_, rx) = watch::channel(EngineStatus::Ready(ready));
        EngineClient::new(EngineHandle::from_receiver(rx), reqwest::Client::new())
    }

    #[tokio::test]
    async fn a_handoff_names_its_mix_in_the_query_and_sends_none_without_one() {
        let engine = MockServer::start().await;
        Mock::given(method("POST"))
            .and(path("/api/projects/p1/versions/v7/handoff"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({"files": []})))
            .mount(&engine)
            .await;
        let client = client_on(engine.address().port());

        client.handoff("p1", "v7", Some("Teaser & 9:16"), "/out", false).await.expect("with a mix");
        client.handoff("p1", "v7", None, "/out", false).await.expect("without");

        let sent = engine.received_requests().await.expect("recorded");
        let queries: Vec<_> = sent.iter().map(|request| request.url.query()).collect();
        assert_eq!(queries, [Some("branch=Teaser%20%26%209%3A16"), None]);
    }

    #[tokio::test]
    async fn a_render_of_a_mix_names_it_in_the_query() {
        let engine = MockServer::start().await;
        Mock::given(method("POST"))
            .and(path("/api/projects/p1/renders"))
            .respond_with(ResponseTemplate::new(201).set_body_json(json!({"render": {"id": "r1", "version": "v7",
                "state": "queued", "projectSettings": {"width": 1080, "height": 1920, "fps": 30, "aspect": "9:16"}}})))
            .mount(&engine)
            .await;
        let client = client_on(engine.address().port());
        let mut spec = RenderSpec {
            version: "v7".into(),
            kind: "full",
            quality: "delivery",
            export_options: None,
            owner: "o".into(),
            mix: Some("9:16".into()),
        };
        let render = client.request_render("p1", &spec).await.expect("render");
        assert_eq!(render.settings, Some(Shape { width: 1080, height: 1920, fps: 30.0 }));
        spec.mix = None;
        client.request_render("p1", &spec).await.expect("render");

        let sent = engine.received_requests().await.expect("recorded");
        let queries: Vec<_> = sent.iter().map(|request| request.url.query()).collect();
        assert_eq!(queries, [Some("branch=9%3A16"), None]);
        assert!(!String::from_utf8_lossy(&sent[0].body).contains("mix"));
    }

    #[tokio::test]
    async fn a_mixs_shape_is_the_open_projects_or_the_listed_mixs() {
        let engine = MockServer::start().await;
        let settings = |w, h| json!({"width": w, "height": h, "fps": 30, "aspect": "x"});
        Mock::given(method("GET"))
            .and(path("/api/projects/p1"))
            .respond_with(ResponseTemplate::new(200).set_body_json(
                json!({"project": {"name": "Lake", "branch": "Teaser", "settings": settings(640, 360), "media": []}}),
            ))
            .mount(&engine)
            .await;
        Mock::given(method("GET"))
            .and(path("/api/projects/p1/branches"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({"branches": [
                {"name": "main", "head": "a", "settings": settings(1920, 1080)},
                {"name": "Teaser", "head": "b", "settings": settings(1, 2)},
            ]})))
            .mount(&engine)
            .await;
        let client = client_on(engine.address().port());

        let open = client.mix_shape("p1", "Teaser").await.expect("open");
        assert_eq!((open.width, open.height), (640, 360), "the open mix is drawn with the project's settings");
        let main = client.mix_shape("p1", "main").await.expect("main");
        assert_eq!((main.width, main.height), (1920, 1080));
        let gone = client.mix_shape("p1", "gone").await.expect_err("no such mix");
        assert_eq!(gone.to_string(), "there is no mix named gone");
    }

    #[tokio::test]
    async fn the_report_of_one_render_is_read() {
        let engine = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/api/projects/p1/export-reports"))
            .and(query_param("renderId", "r 1"))
            .and(query_param("wait", "30"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({"exports": [{"state": "ready"}]})))
            .mount(&engine)
            .await;
        let client = client_on(engine.address().port());

        let report = client.export_report("p1", "r 1", Duration::from_secs(30)).await.expect("report");

        assert_eq!(report, json!({"state": "ready"}));
    }

    #[tokio::test]
    async fn a_render_is_asked_for_by_its_hex_version_with_an_owner() {
        let seen = Seen::default();
        let client = fake_engine(Arc::clone(&seen)).await;
        let version = "00ff00ff00ff00ff";
        let owner = "0f6c9a52-7d0e-4f0a-9a57-1f2f6e4b8c11";
        let spec = RenderSpec {
            version: version.into(),
            kind: "full",
            quality: "delivery",
            export_options: None,
            owner: owner.into(),
            mix: None,
        };
        let render = client.request_render("p1", &spec).await.expect("render");
        assert_eq!(render.version, version);
        let body = seen.lock().expect("lock")[0].clone();
        assert_eq!(body["version"], version, "{body}");
        assert_eq!(body["owner"], owner, "{body}");
        assert_eq!(serde_json::to_value(Quality::High).expect("json"), "high");
    }

    #[tokio::test]
    async fn releases_accept_an_empty_answer_and_a_download_is_written() {
        let client = fake_engine(Seen::default()).await;
        client.release_render("r1", "owner").await.expect("release");
        client.release_handoff("stage-1").await.expect("release handoff");
        let done = client.wait_render("r1", Duration::from_secs(1)).await.expect("wait");
        assert_eq!(done.state, crate::exports::RenderState::Done);
        let dir = tempfile::tempdir().expect("dir");
        let dest = dir.path().join("film.part");
        client.download_render("r1", &dest).await.expect("download");
        assert_eq!(std::fs::read(&dest).expect("read"), b"frames");
        assert!(client.download_render("r1", &dest).await.is_err(), "an existing file is never overwritten");
    }
}
