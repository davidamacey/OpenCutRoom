//! Contact sheets of a project's media and of library search results, with a fake library, engine and `ffmpeg`.

#[cfg(test)]
mod common;

use std::collections::HashMap;
use std::future::{Future, ready};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use common::{LIBRARY, get, ok};
use cutroom_core::Store;
use cutroom_core::store::suite_links::{LibraryFacts, SuiteLink as Stored};
use cutroom_suite::overview::{OverviewState, router};
use cutroom_suite::{EngineReads, OpClient, PullJob, SuiteError, SuiteLink, SuiteState};
use serde_json::{Value, json};
use wiremock::{MockServer, ResponseTemplate};

/// The server as these routes see it. A frame is the text of the address it was asked at, and the fake `ffmpeg` prints
/// its inputs, so a "sheet" reads as the list of what is on it.
#[derive(Clone)]
struct State {
    store: Store,
    op: Option<OpClient>,
    media: Value,
    /// Every frame asked for.
    asked: Arc<Mutex<Vec<String>>>,
    dir: Arc<PathBuf>,
}

#[cfg(test)]
impl EngineReads for State {
    fn read(&self, path: &str) -> impl Future<Output = Result<Value, SuiteError>> + Send {
        ready(if path == "/projects/p1/media" {
            Ok(json!({ "media": self.media }))
        } else {
            Err(SuiteError::NotFound(format!("no {path}")))
        })
    }

    fn put(&self, _: &str, _: &Value) -> impl Future<Output = Result<(), SuiteError>> + Send {
        ready(Ok(()))
    }

    fn open(&self, path: &str) -> impl Future<Output = Result<reqwest::Response, SuiteError>> + Send {
        self.asked.lock().unwrap().push(path.to_owned());
        ready(Ok(axum::http::Response::new(path.to_owned()).into()))
    }
}

#[cfg(test)]
impl SuiteState for State {
    fn store(&self) -> &Store {
        &self.store
    }

    fn start_facts(&self, _: &str) -> impl Future<Output = Result<Option<Value>, SuiteError>> + Send {
        ready(Ok(None))
    }

    fn op_client(&self) -> impl Future<Output = Result<OpClient, SuiteError>> + Send {
        ready(self.op.clone().ok_or(SuiteError::NotConfigured))
    }

    fn submit_pull(&self, _: PullJob) -> impl Future<Output = Result<Value, SuiteError>> + Send {
        ready(Ok(Value::Null))
    }

    fn pull_links(&self, _: &str) -> impl Future<Output = Result<Vec<SuiteLink>, SuiteError>> + Send {
        ready(Ok(vec![]))
    }
}

#[cfg(test)]
impl OverviewState for State {
    fn ffmpeg(&self) -> PathBuf {
        self.dir.join("ffmpeg")
    }

    fn sheet_folder(&self) -> PathBuf {
        self.dir.join("sheets")
    }
}

#[cfg(test)]
async fn state(dir: &Path, media: Vec<Value>, op: Option<OpClient>) -> State {
    let ffmpeg = dir.join("ffmpeg");
    let script = "#!/bin/sh\nprintf '%s\\n' \"$@\" >> \"$0.args\"\n\
                  for a in \"$@\"; do case \"$a\" in *.part) cat \"$a\"; echo;; esac; done\n";
    std::fs::write(&ffmpeg, script).unwrap();
    std::fs::set_permissions(&ffmpeg, std::fs::Permissions::from_mode(0o755)).unwrap();
    let store = Store::open(&dir.join("t.sqlite")).await.unwrap();
    State { store, op, media: Value::Array(media), asked: Arc::default(), dir: Arc::new(dir.to_owned()) }
}

#[cfg(test)]
fn video(id: &str) -> Value {
    json!({"id": id, "kind": "video", "name": format!("{id}.mp4"), "duration": 10.0, "status": "ready",
        "width": 1920, "height": 1080})
}

/// Records that these media came from the library, under their own ids.
#[cfg(test)]
async fn link(state: &State, ids: &[&str]) {
    let link = |id: &&str| Stored {
        project: "p1".into(),
        media_id: (*id).into(),
        service: "openprocessor".into(),
        remote_id: (*id).into(),
        op_project: Some("family".into()),
        created_at: 1,
    };
    state.store.upsert_suite_links(ids.iter().map(link).collect()).await.unwrap();
}

#[cfg(test)]
async fn serve(state: State) -> String {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}/api", listener.local_addr().unwrap());
    let app = router::<State>().split_for_parts().0.with_state(state);
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    base
}

#[cfg(test)]
async fn call(url: String) -> (u16, Value) {
    let response = reqwest::get(url).await.unwrap();
    let status = response.status().as_u16();
    (status, response.json().await.unwrap_or(Value::Null))
}

/// What the fake `ffmpeg` was given for a sheet, one line a picture.
#[cfg(test)]
fn pictures(sheet: &Value) -> Vec<String> {
    let bytes = STANDARD.decode(sheet["jpeg"].as_str().unwrap()).unwrap();
    String::from_utf8(bytes).unwrap().lines().map(str::to_owned).collect()
}

#[cfg(test)]
fn cells(page: &Value) -> Vec<(String, Option<f64>)> {
    let sheets = page["items"].as_array().unwrap();
    let cells = sheets.iter().flat_map(|sheet| sheet["cells"].as_array().unwrap());
    cells.map(|c| (c["id"].as_str().unwrap().to_owned(), c["at_s"].as_f64())).collect()
}

#[cfg(test)]
fn left_out(page: &Value) -> HashMap<String, String> {
    let list = page["left_out"].as_array().unwrap().iter();
    list.map(|l| (l["id"].as_str().unwrap().to_owned(), l["why"].as_str().unwrap().to_owned())).collect()
}

#[tokio::test]
async fn forty_clips_are_seen_in_ten_sheets_and_the_answer_pages() {
    let dir = tempfile::tempdir().unwrap();
    let media = (0..40).map(|i| video(&format!("v{i:02}"))).collect();
    let base = serve(state(dir.path(), media, None).await).await;
    let ask = |query: &str| call(format!("{base}/projects/p1/overview?{query}"));

    let (status, all) = ask("sheets=10").await;
    assert_eq!((status, all["items"].as_array().map(Vec::len)), (200, Some(10)), "{all}");
    assert_eq!(all["next_cursor"], Value::Null);
    let shown = cells(&all);
    assert_eq!(shown.len(), 120);
    let first: Vec<_> = [2.0, 5.0, 8.0].map(|at| ("v00".to_owned(), Some(at))).to_vec();
    assert_eq!(&shown[..3], &first[..]);
    assert_eq!(shown[119], ("v39".to_owned(), Some(8.0)));
    let sheet = &all["items"][0];
    assert_eq!((&sheet["upright"], &sheet["columns"]), (&json!(false), &json!(3)));
    let drawn = pictures(sheet);
    assert_eq!(drawn.len(), 12);
    for (line, (id, at)) in drawn.iter().zip(&shown) {
        let expected = format!("/projects/p1/media/{id}/frame?t={:.3}&w=320&format=jpeg", at.unwrap());
        assert_eq!(line, &expected, "the pictures are in the order of the labels");
    }

    let (_, first) = ask("").await;
    assert_eq!((first["items"].as_array().map(Vec::len), &first["next_cursor"]), (Some(5), &json!("v19")));
    let (_, second) = ask("cursor=v19").await;
    assert_eq!((second["items"].as_array().map(Vec::len), &second["next_cursor"]), (Some(5), &Value::Null));
    assert_eq!(cells(&second)[0].0, "v20");

    let (_, asked) = ask("media=v07,v03").await;
    assert_eq!(cells(&asked).iter().map(|c| c.0.as_str()).step_by(3).collect::<Vec<_>>(), ["v03", "v07"]);
    assert_eq!(ask("media=nope").await.0, 404);
    assert_eq!(ask("cursor=deleted").await.0, 400);
    let many = vec!["v00"; 51].join(",");
    assert_eq!(ask(&format!("media={many}")).await.0, 400);
}

#[tokio::test]
async fn upright_files_get_their_own_narrow_sheet() {
    let dir = tempfile::tempdir().unwrap();
    let media = vec![
        video("wide"),
        json!({"id": "tall", "kind": "video", "name": "t", "duration": 1.0, "status": "ready",
            "width": 1080, "height": 1920}),
        json!({"id": "photo", "kind": "image", "name": "p.jpg", "status": "ready", "width": 4000, "height": 3000}),
        json!({"id": "sound", "kind": "audio", "name": "a.wav", "duration": 5.0, "status": "ready"}),
        json!({"id": "gone", "kind": "video", "name": "g", "duration": 5.0, "status": "ready", "missing": true}),
    ];
    let base = serve(state(dir.path(), media, None).await).await;
    let (status, page) = call(format!("{base}/projects/p1/overview")).await;
    assert_eq!(status, 200, "{page}");
    let sheets: Vec<_> = page["items"].as_array().unwrap().iter().map(|s| (&s["upright"], &s["columns"])).collect();
    assert_eq!(sheets, [(&json!(false), &json!(3)), (&json!(true), &json!(6))]);
    let shown = cells(&page);
    let expected = [
        ("wide", Some(2.0)),
        ("wide", Some(5.0)),
        ("wide", Some(8.0)),
        ("photo", None),
        ("tall", Some(0.25)),
        ("tall", Some(0.75)),
    ];
    assert_eq!(shown, expected.map(|(id, at)| (id.to_owned(), at)));
    assert!(pictures(&page["items"][1])[0].contains("w=180"), "{page}");
    assert_eq!(left_out(&page).keys().collect::<Vec<_>>(), ["gone"]);
}

/// The library as release 0.8.0 answers about what must be covered.
#[cfg(test)]
async fn redacting_library() -> MockServer {
    let server = MockServer::start().await;
    let boxed = json!([{"x": 0.1, "y": 0.1, "w": 0.2, "h": 0.2}]);
    let details = [
        ("clear", json!({"redact": [], "redact_pending": false})),
        ("old", json!({})),
        ("boxed", json!({"redact": boxed})),
        ("pending", json!({"redact_pending": true})),
        ("moving", json!({})),
    ];
    for (id, answer) in details {
        get(&server, &format!("{LIBRARY}/photos/{id}"), ok(answer)).await;
    }
    get(&server, &format!("{LIBRARY}/photos/down"), ResponseTemplate::new(500)).await;
    // Release 0.7.0 has no such route: a 404.
    let empty = json!({"spans": [], "pending": false, "next_from_s": null});
    get(&server, &format!("{LIBRARY}/videos/clear/redaction"), ok(empty)).await;
    let later = json!({"spans": [], "pending": false, "next_from_s": 60.0});
    get(&server, &format!("{LIBRARY}/videos/moving/redaction"), ok(later)).await;
    server
}

#[tokio::test]
async fn a_picture_that_must_be_blurred_is_not_on_a_sheet() {
    let (dir, server) = (tempfile::tempdir().unwrap(), redacting_library().await);
    let ids = ["clear", "old", "boxed", "pending", "moving", "down", "own"];
    let state = state(dir.path(), ids.map(video).to_vec(), Some(common::client(&server))).await;
    link(&state, &ids[..6]).await;
    // The second page of this video's spans has a face.
    let spans = json!({"spans": [{"start_s": 61.0, "end_s": 62.0}], "pending": false, "next_from_s": null});
    wiremock::Mock::given(wiremock::matchers::path(format!("{LIBRARY}/videos/moving/redaction")))
        .and(wiremock::matchers::query_param("from_s", "60"))
        .respond_with(ok(spans))
        .with_priority(1)
        .mount(&server)
        .await;
    let base = serve(state.clone()).await;
    let (status, page) = call(format!("{base}/projects/p1/overview")).await;
    assert_eq!(status, 200, "{page}");
    let shown: Vec<_> = cells(&page).into_iter().map(|c| c.0).step_by(3).collect();
    assert_eq!(shown, ["clear", "old", "own"]);
    let why = left_out(&page);
    for id in ["boxed", "pending", "moving"] {
        assert!(why[id].contains("blurred"), "{id}: {why:?}");
    }
    assert!(why["down"].contains("could not be asked"), "{why:?}");
    let asked = state.asked.lock().unwrap().join("\n");
    for id in ["boxed", "pending", "moving", "down"] {
        assert!(!asked.contains(&format!("/media/{id}/")), "a frame of {id} was asked for");
    }
}

#[tokio::test]
async fn without_the_library_nothing_pulled_from_it_is_shown() {
    let dir = tempfile::tempdir().unwrap();
    let state = state(dir.path(), ["pulled", "own"].map(video).to_vec(), None).await;
    link(&state, &["pulled"]).await;
    let (_, page) = call(format!("{}/projects/p1/overview", serve(state).await)).await;
    assert_eq!(cells(&page)[0].0, "own");
    assert!(left_out(&page)["pulled"].contains("could not be asked"), "{page}");
}

#[tokio::test]
async fn frames_come_from_the_best_shot_when_one_is_known() {
    let (dir, server) = (tempfile::tempdir().unwrap(), redacting_library().await);
    let state = state(dir.path(), vec![video("clear")], Some(common::client(&server))).await;
    link(&state, &["clear"]).await;
    let analysis = json!({"state": "done", "highlight": {"start_s": 3.0, "end_s": 6.0, "score": 0.9, "reasons": []}});
    let facts = LibraryFacts { analysis: Some(analysis), read_at: Some(1), ..LibraryFacts::default() };
    state.store.set_library_facts("p1".into(), "openprocessor".into(), "clear".into(), facts).await.unwrap();
    let (_, page) = call(format!("{}/projects/p1/overview", serve(state).await)).await;
    let times: Vec<_> = cells(&page).iter().map(|c| c.1.unwrap()).collect();
    assert_eq!(times, [3.5, 4.5, 5.5]);
}

#[tokio::test]
async fn search_results_are_one_sheet_of_the_librarys_own_pictures() {
    let (dir, server) = (tempfile::tempdir().unwrap(), redacting_library().await);
    let tile = |id: &str, kind: &str, more: Value| {
        let mut tile = json!({"image_id": id, "media_kind": kind, "taken_local": "2026-06-14T10:12:00"});
        tile.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
        tile
    };
    let moment = |sheet: &str| {
        json!({"moment": {"t_s": 12.0, "start_s": 10.0, "end_s": 14.0, "frame": {"x": 160, "y": 90, "w": 160,
            "h": 90, "sheet_w": 1600, "sheet_h": 900, "sheet_url": sheet}}})
    };
    let photos = json!([
        tile("clear", "video", moment("http://elsewhere.test/storyboard/2.jpg")),
        tile("still", "photo", json!({})),
        tile("boxed", "photo", json!({"redact": [{"x": 0.0}]})),
        tile("pending", "photo", json!({"redact_pending": true})),
        tile("moving", "video", moment("/x/storyboard/0.jpg")),
        tile("odd", "video", moment("/x/storyboard/../../secret")),
    ]);
    get(&server, &format!("{LIBRARY}/search"), ok(json!({"photos": photos, "next_cursor": null}))).await;
    let projects = json!({"projects": [{"slug": "family", "display_name": "Family", "kind": "library",
        "status": "active"}]});
    get(&server, "/curation/projects", ok(projects)).await;
    let jpeg = |text: &str| ResponseTemplate::new(200).set_body_raw(text.to_owned(), "image/jpeg");
    get(&server, &format!("{LIBRARY}/videos/clear/storyboard/2.jpg"), jpeg("storyboard")).await;
    for id in ["still", "odd"] {
        get(&server, &format!("/curation/projects/family/images/{id}/thumbnail"), jpeg(&format!("thumb {id}"))).await;
    }
    let state = state(dir.path(), vec![], Some(common::client(&server))).await;
    let base = serve(state.clone()).await;
    let (status, page) = call(format!("{base}/op/moments/sheet?q=cake&limit=50")).await;
    assert_eq!(status, 200, "{page}");
    let expected = [("clear", Some(12.0)), ("still", None), ("odd", None)];
    assert_eq!(cells(&page), expected.map(|(id, at)| (id.to_owned(), at)));
    assert_eq!(pictures(&page["items"][0]), ["storyboard", "thumb still", "thumb odd"]);
    assert_eq!(page["items"][0]["cells"][0]["taken_local"], "2026-06-14T10:12:00");
    let why = left_out(&page);
    assert_eq!(why.len(), 3, "{why:?}");
    let args = std::fs::read_to_string(dir.path().join("ffmpeg.args")).unwrap();
    assert!(args.contains("[0:v]crop=160:90:160:90,"), "{args}");
    let requests = server.received_requests().await.unwrap();
    let search = requests.iter().find(|r| r.url.path().ends_with("/search")).unwrap();
    assert!(search.url.query().unwrap().contains("limit=12"), "one sheet holds twelve");
    assert!(!requests.iter().any(|r| r.url.path().contains("secret")));
    assert_eq!(call(format!("{base}/op/moments/sheet")).await.0, 400);
}
