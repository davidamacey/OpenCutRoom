//! The routes, served on loopback with a fake server state.

#[cfg(test)]
mod common;

use std::future::{Future, ready};
use std::sync::{Arc, Mutex};

use common::{LIBRARY, get, ok};
use cutroom_suite::{OpClient, PullJob, SuiteError, SuiteLink, SuiteState, router};
use serde_json::{Value, json};
use wiremock::MockServer;

#[derive(Clone, Default)]
struct State {
    op: Option<OpClient>,
    jobs: Arc<Mutex<Vec<PullJob>>>,
}

#[cfg(test)]
impl SuiteState for State {
    fn op_client(&self) -> impl Future<Output = Result<OpClient, SuiteError>> + Send {
        ready(self.op.clone().ok_or(SuiteError::NotConfigured))
    }

    fn submit_pull(&self, job: PullJob) -> impl Future<Output = Result<Value, SuiteError>> + Send {
        self.jobs.lock().unwrap().push(job);
        ready(Ok(json!({"id": "job-1"})))
    }

    fn pull_links(&self, image_id: &str) -> impl Future<Output = Result<Vec<SuiteLink>, SuiteError>> + Send {
        let link = |library: &str| SuiteLink {
            project_id: "p1".into(),
            media_id: "m1".into(),
            op_project: library.into(),
            image_id: image_id.into(),
        };
        ready(Ok(vec![link("family"), link("other")]))
    }
}

#[cfg(test)]
async fn serve(state: State) -> String {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let app = router::<State>().split_for_parts().0.with_state(state);
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    base
}

#[cfg(test)]
async fn call(request: reqwest::RequestBuilder) -> (u16, Value) {
    let response = request.send().await.unwrap();
    let status = response.status().as_u16();
    (status, response.json().await.unwrap_or(Value::Null))
}

#[tokio::test]
async fn an_album_is_listed_in_cutrooms_shape() {
    let server = MockServer::start().await;
    let tiles = json!({"photos": [{"image_id": "ab", "media_kind": "video", "duration_s": 8.0, "badges": ["location"],
                                   "thumbnail_url": "/x"}], "next_cursor": "n"});
    get(&server, &format!("{LIBRARY}/albums/al1/photos"), ok(tiles)).await;
    let base = serve(State { op: Some(common::client(&server)), ..State::default() }).await;
    let (status, body) =
        call(reqwest::Client::new().get(format!("{base}/api/op/projects/family/items?album=al1&limit=5000"))).await;
    assert_eq!(status, 200);
    assert_eq!(body["items"][0]["image_id"], "ab");
    assert_eq!(body["next_cursor"], "n");
    let asked = &server.received_requests().await.unwrap()[0];
    assert_eq!(asked.url.query(), Some("limit=200"), "cutroom's own bound");
}

#[tokio::test]
async fn errors_use_cutrooms_shape() {
    let base = serve(State::default()).await;
    let http = reqwest::Client::new();
    let (status, body) = call(http.get(format!("{base}/api/op/projects"))).await;
    assert_eq!((status, &body["error"]["code"]), (409, &json!("op_not_configured")));
    let (status, body) = call(http.get(format!("{base}/api/op/projects?limit=x"))).await;
    assert_eq!((status, &body["error"]["code"]), (400, &json!("bad_request")));
    let (status, body) = call(http.get(format!("{base}/api/op/moments?q=+"))).await;
    assert_eq!((status, &body["error"]["code"]), (400, &json!("bad_request")));
}

#[tokio::test]
async fn a_pull_is_checked_then_queued() {
    let server = MockServer::start().await;
    let state = State { op: Some(common::client(&server)), ..State::default() };
    let jobs = state.jobs.clone();
    let base = serve(state).await;
    let http = reqwest::Client::new();
    let url = format!("{base}/api/projects/p1/pull");

    for bad in [json!({}), json!({"item_ids": ["../x"]}), json!({"items": ["a"]})] {
        let (status, _) = call(http.post(&url).json(&bad)).await;
        assert_eq!(status, 400, "{bad}");
    }
    assert!(jobs.lock().unwrap().is_empty());

    let (status, body) = call(http.post(&url).json(&json!({"op_project": "family", "item_ids": ["a"]}))).await;
    assert_eq!((status, &body["job"]["id"]), (202, &json!("job-1")));
    assert_eq!(jobs.lock().unwrap()[0].project_id, "p1");
}

#[tokio::test]
async fn links_can_be_narrowed_to_a_library() {
    let base = serve(State::default()).await;
    let http = reqwest::Client::new();
    let (status, body) = call(http.get(format!("{base}/api/op/links?asset=ab&op_project=family"))).await;
    assert_eq!(status, 200);
    assert_eq!(body["items"].as_array().map(Vec::len), Some(1));
    let (status, _) = call(http.get(format!("{base}/api/op/links?asset=a%2Fb"))).await;
    assert_eq!(status, 400);
}

#[test]
fn every_route_is_in_the_openapi_document() {
    let (_, document) = router::<State>().split_for_parts();
    let mut paths: Vec<&str> = document.paths.paths.keys().map(String::as_str).collect();
    paths.sort_unstable();
    assert_eq!(
        paths,
        [
            "/api/op/links",
            "/api/op/moments",
            "/api/op/people",
            "/api/op/projects",
            "/api/op/projects/{id}/albums",
            "/api/op/projects/{id}/items",
            "/api/op/projects/{id}/items/{image_id}",
            "/api/op/projects/{id}/memories",
            "/api/op/projects/{id}/thumbnails/{image_id}",
            "/api/projects/{pid}/pull",
        ]
    );
}
