//! The routes, served on loopback with a fake server state.

#[cfg(test)]
mod common;

use std::future::{Future, ready};
use std::sync::{Arc, Mutex};

use common::{LIBRARY, get, ok};
use cutroom_core::Store;
use cutroom_suite::{EngineReads, OpClient, PullJob, SuiteError, SuiteLink, SuiteState, router};
use serde_json::{Value, json};
use wiremock::matchers::{method, path, query_param};
use wiremock::{Mock, MockServer};

#[derive(Clone, Default)]
struct State {
    op: Option<OpClient>,
    jobs: Arc<Mutex<Vec<PullJob>>>,
}

#[cfg(test)]
impl EngineReads for State {
    fn read(&self, path: &str) -> impl Future<Output = Result<Value, SuiteError>> + Send {
        ready(Err(SuiteError::NotFound(path.into())))
    }

    fn open(&self, path: &str) -> impl Future<Output = Result<reqwest::Response, SuiteError>> + Send {
        ready(Err(SuiteError::NotFound(path.into())))
    }

    fn put(&self, path: &str, _: &Value) -> impl Future<Output = Result<(), SuiteError>> + Send {
        ready(Err(SuiteError::NotFound(path.into())))
    }
}

#[cfg(test)]
impl SuiteState for State {
    fn store(&self) -> &Store {
        unreachable!("no route tested here keeps anything")
    }

    fn start_facts(&self, _: &str) -> impl Future<Output = Result<Option<Value>, SuiteError>> + Send {
        ready(Ok(None))
    }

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

/// What the library was asked at `path`: the query of each request.
#[cfg(test)]
async fn asked(server: &MockServer, path: &str) -> Vec<Vec<(String, String)>> {
    let requests = server.received_requests().await.unwrap();
    let to = requests.iter().filter(|r| r.url.path() == format!("{LIBRARY}{path}"));
    to.map(|r| r.url.query_pairs().into_owned().collect()).collect()
}

#[tokio::test]
async fn every_filter_of_a_search_reaches_the_library() {
    let server = MockServer::start().await;
    get(&server, &format!("{LIBRARY}/search"), ok(json!({"photos": []}))).await;
    let suggested = json!({"items": [
        {"kind": "keyword", "label": "Lisbon", "filter": {"keyword": ["Lisbon"]}},
        {"kind": "place", "label": "Lisbon", "filter": {"place": ["admin1:PT.14"]}}]});
    get(&server, &format!("{LIBRARY}/search/suggest"), ok(suggested)).await;
    let base = serve(State { op: Some(common::client(&server)), ..State::default() }).await;
    let http = reqwest::Client::new();
    let moments = format!("{base}/api/op/moments?op_project=family");

    let every = "&person=a,b&place=Lisbon&object=dog,car&taken_from=2026-06-01&taken_to=2026-06-30&favourite=true\
                 &quality=ok&media_kind=video&limit=5";
    let (status, body) = call(http.get(format!("{moments}{every}"))).await;
    assert_eq!(status, 200, "{body}");
    // Words are not needed when a filter is given.
    let pairs = asked(&server, "/search").await.remove(0);
    let pairs: Vec<_> = pairs.iter().map(|(k, v)| (k.as_str(), v.as_str())).collect();
    let expected = [
        ("q", ""),
        ("person", "a"),
        ("person", "b"),
        ("place", "admin1:PT.14"),
        ("class_name", "dog"),
        ("class_name", "car"),
        ("taken_from", "2026-06-01"),
        ("taken_to", "2026-06-30"),
        ("favourite", "true"),
        ("quality", "ok"),
        ("media_kind", "video"),
        ("limit", "5"),
    ];
    assert_eq!(pairs, expected);

    // A key is used as it is.
    call(http.get(format!("{moments}&place=country:PT,country:ES"))).await;
    let pairs = asked(&server, "/search").await.remove(1);
    let places: Vec<_> = pairs.iter().filter(|(k, _)| k == "place").map(|(_, v)| v.as_str()).collect();
    assert_eq!(places, ["country:PT", "country:ES"]);

    for wrong in ["taken_from=June", "taken_from=2026-06-0%C3%A9", "quality=best", "favourite=maybe", ""] {
        let (status, _) = call(http.get(format!("{moments}&{wrong}"))).await;
        assert_eq!(status, 400, "{wrong}");
    }
}

#[tokio::test]
async fn a_place_the_library_does_not_know_is_said_so() {
    let server = MockServer::start().await;
    get(&server, &format!("{LIBRARY}/search/suggest"), ok(json!({"items": []}))).await;
    let base = serve(State { op: Some(common::client(&server)), ..State::default() }).await;
    let url = format!("{base}/api/op/moments?op_project=family&place=Atlantis");
    let (status, body) = call(reqwest::Client::new().get(url)).await;
    assert_eq!((status, &body["error"]["message"]), (400, &json!("The library has no place called \"Atlantis\".")));
}

/// `search/understand` reads "at Ana's cabin 2019" as a date and an area of the map, which cutroom does not pass on.
#[tokio::test]
async fn a_sentence_is_read_without_the_terms_cutroom_does_not_pass_on() {
    let server = MockServer::start().await;
    let date = json!({"chip_id": "date:2019", "kind": "date", "label": "2019", "typed": "2019", "applied": true,
        "source": "parser", "filter": {"taken_from": "2019-01-01", "taken_to": "2019-12-31"}, "alternatives": []});
    let area = json!({"chip_id": "area:1", "kind": "place", "label": "38.72", "typed": "at the cabin", "applied": true,
        "source": "parser", "filter": {"geo_bbox": [1.0, 2.0, 3.0, 4.0]}, "alternatives": []});
    let answer = |chips: Value, query: &str, filter: Value| {
        ok(json!({"sentence": "s", "chips": chips, "query": query, "filter": filter, "unsure": false, "note": null,
                  "language": "en"}))
    };
    let at = format!("{LIBRARY}/search/understand");
    let kept = json!({"taken_from": "2019-01-01", "taken_to": "2019-12-31", "visibility": "default"});
    Mock::given(method("GET"))
        .and(path(&at))
        .and(query_param("drop", "area:1"))
        .respond_with(answer(json!([date]), "at the cabin", kept))
        .with_priority(1)
        .mount(&server)
        .await;
    let both = json!({"geo_bbox": [1.0, 2.0, 3.0, 4.0], "taken_from": "2019-01-01"});
    get(&server, &at, answer(json!([date, area]), "", both)).await;
    let base = serve(State { op: Some(common::client(&server)), ..State::default() }).await;
    let http = reqwest::Client::new();

    let (status, body) =
        call(http.get(format!("{base}/api/op/understand?op_project=family&q=at+the+cabin+2019&apply=k"))).await;
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["q"], "at the cabin");
    assert_eq!(body["filter"], json!({"taken_from": "2019-01-01", "taken_to": "2019-12-31"}));
    assert_eq!(body["left_out"], json!(["at the cabin"]));
    assert_eq!(body["chips"].as_array().map(Vec::len), Some(1));
    assert!(!body.to_string().contains("38.72"), "{body}");
    let second = asked(&server, "/search/understand").await.remove(1);
    assert!(second.contains(&("apply".into(), "k".into())), "the caller's own choice is kept: {second:?}");

    let (status, _) = call(http.get(format!("{base}/api/op/understand"))).await;
    assert_eq!(status, 400);
}

#[tokio::test]
async fn an_item_names_nobody_a_person_hid() {
    let server = MockServer::start().await;
    let detail = json!({"image_id": "ab", "media_kind": "photo", "file_name": "a.jpg",
        "people": [{"person_id": "p1", "name": "Ana"}, {"person_id": "p2", "name": "Rui"}]});
    get(&server, &format!("{LIBRARY}/photos/ab"), ok(detail)).await;
    let people = json!({"people": [{"person_id": "p1", "name": "Ana", "hidden": false}], "next_cursor": null});
    get(&server, &format!("{LIBRARY}/people"), ok(people)).await;
    let base = serve(State { op: Some(common::client(&server)), ..State::default() }).await;
    let (_, body) = call(reqwest::Client::new().get(format!("{base}/api/op/projects/family/items/ab"))).await;
    assert_eq!(body["people"], json!(["Ana"]));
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
            "/api/op/understand",
            "/api/projects/{pid}/media-facts",
            "/api/projects/{pid}/media/{mid}/marks",
            "/api/projects/{pid}/pull",
            "/api/projects/{pid}/shots",
        ]
    );
}
