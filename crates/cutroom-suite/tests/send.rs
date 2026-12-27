//! Sending a project's footage to the library (`cutroom_suite::op::write::send`) against a fake library and engine.

#[cfg(test)]
mod common;

use std::collections::HashMap;
use std::future::{Future, ready};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::Duration;

use common::{KEY, LIBRARY, client, get, ok};
use cutroom_core::store::suite_links::SuiteLink;
use cutroom_core::{Secret, Store};
use cutroom_suite::op::write::WriteClient;
use cutroom_suite::op::write::send::{
    Folders, SendContext, SendItem, SendReport, SendRequest, SendState, Waits, send_footage,
};
use cutroom_suite::{EngineReads, SuiteError};
use serde_json::{Value, json};
use tokio_util::sync::CancellationToken;
use wiremock::matchers::{header, method, path};
use wiremock::{Mock, MockServer, Request, ResponseTemplate};

const WRITE_KEY: &str = "op_write_key";
const PROJECT: &str = "/curation/projects/family";
const IN_LIBRARY: &str = "/library/films";

/// An engine whose project `p1` holds these media.
struct Engine(Value);

impl EngineReads for Engine {
    fn read(&self, path: &str) -> impl Future<Output = Result<Value, SuiteError>> + Send {
        assert_eq!(path, "/projects/p1/media");
        ready(Ok(json!({ "media": self.0 })))
    }

    fn open(&self, path: &str) -> impl Future<Output = Result<reqwest::Response, SuiteError>> + Send {
        ready(Err(SuiteError::Engine(format!("not asked for in a send: {path}"))))
    }

    fn put(&self, path: &str, _body: &Value) -> impl Future<Output = Result<(), SuiteError>> + Send {
        ready(Err(SuiteError::Engine(format!("not asked for in a send: {path}"))))
    }
}

/// The folders of one install, with a secret outside all of them.
struct Install {
    dir: tempfile::TempDir,
    store: Store,
    folders: Folders,
}

#[cfg(test)]
impl Install {
    async fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let data = dir.path().join("data");
        for folder in ["media", "data/films", "data/imports", "data/library/projects/p1/media", "outside"] {
            std::fs::create_dir_all(dir.path().join(folder)).unwrap();
        }
        let folders = Folders {
            films: data.join("films"),
            films_in_library: IN_LIBRARY.into(),
            readable: vec![dir.path().join("media"), data.join("imports"), data.join("generated")],
            engine_data: data.join("library"),
        };
        let store = Store::open(&data.join("cutroom.sqlite")).await.unwrap();
        Self { dir, store, folders }
    }

    fn file(&self, at: &str, bytes: &str) -> PathBuf {
        let file = self.dir.path().join(at);
        std::fs::write(&file, bytes).unwrap();
        file
    }

    /// The engine's own copy of a video of `p1`.
    fn copy(&self, id: &str, name: &str, bytes: &str) -> Value {
        self.file(&format!("data/library/projects/p1/media/{name}"), bytes);
        json!({ "id": id, "kind": "video", "path": name, "storage": "library" })
    }

    /// The copies made for the library, sorted.
    fn sent(&self) -> Vec<PathBuf> {
        let Ok(found) = std::fs::read_dir(self.folders.films.join("sent")) else { return Vec::new() };
        let mut files: Vec<PathBuf> = found.map(|f| f.unwrap().path()).collect();
        files.sort();
        files
    }
}

#[cfg(test)]
fn linked(id: &str, kind: &str, file: &Path) -> Value {
    json!({ "id": id, "kind": kind, "path": file, "storage": "linked" })
}

#[cfg(test)]
fn waits() -> Waits {
    let ms = Duration::from_millis;
    Waits { poll: ms(10), register: ms(200), busy: Duration::from_secs(5) }
}

#[cfg(test)]
async fn send(
    server: &MockServer,
    install: &Install,
    media: Value,
    ids: &[&str],
    cancel: &CancellationToken,
    seen: &Mutex<Vec<SendReport>>,
) -> Result<SendReport, SuiteError> {
    let reader = client(server);
    let writer = WriteClient::new(Some(&server.uri()), Some(&Secret::new(WRITE_KEY))).unwrap();
    let engine = Engine(media);
    let report = |_: f64, report: &SendReport| seen.lock().unwrap().push(report.clone());
    let ctx = SendContext {
        reader: &reader,
        writer: &writer,
        engine: &engine,
        store: &install.store,
        folders: &install.folders,
        project: "p1",
        job: "job-1",
        waits: waits(),
        cancel,
        report: &report,
    };
    let request = SendRequest { op_project: "family".into(), media_ids: ids.iter().map(|&id| id.into()).collect() };
    let request = request.checked().unwrap();
    let sending = send_footage(ctx, &request);
    tokio::time::timeout(Duration::from_secs(20), sending).await.expect("the send did not end")
}

/// A send that runs to its end.
#[cfg(test)]
async fn sent(server: &MockServer, install: &Install, media: Value, ids: &[&str]) -> Vec<SendItem> {
    let report = send(server, install, media, ids, &CancellationToken::new(), &Mutex::default()).await.unwrap();
    report.items
}

/// A write, which must carry the write key.
#[cfg(test)]
fn write(to: String) -> wiremock::MockBuilder {
    Mock::given(method("POST")).and(path(to)).and(header("authorization", format!("Bearer {WRITE_KEY}")))
}

/// The library's id of the file at `at` there.
#[cfg(test)]
fn image_of(at: &str) -> String {
    format!("img-{}", at.rsplit('/').next().unwrap().split('.').next().unwrap())
}

#[cfg(test)]
async fn takes_a_run(server: &MockServer, times: u64, status: &str) {
    write(format!("{PROJECT}/ingest/bulk"))
        .respond_with(ResponseTemplate::new(202).set_body_json(json!({ "run_id": "r1", "status": "queued" })))
        .expect(times)
        .mount(server)
        .await;
    get(server, &format!("{PROJECT}/ingest/bulk/r1"), ok(json!({ "run_id": "r1", "status": status }))).await;
}

/// The library has listed whatever it is asked about.
#[cfg(test)]
async fn lists_everything(server: &MockServer) {
    write(format!("{PROJECT}/ingest/path_lookup"))
        .respond_with(|request: &Request| {
            let asked: HashMap<String, Vec<String>> = request.body_json().unwrap();
            let known: HashMap<&String, String> = asked["image_paths"].iter().map(|at| (at, image_of(at))).collect();
            ok(json!({ "known_paths": known }))
        })
        .mount(server)
        .await;
}

#[cfg(test)]
async fn analysis(server: &MockServer, image: &str, state: Value) {
    let answer = ok(json!({ "image_id": image, "analysis": state }));
    Mock::given(method("GET"))
        .and(path(format!("{LIBRARY}/videos/{image}")))
        .and(header("authorization", format!("Bearer {KEY}")))
        .respond_with(answer)
        .mount(server)
        .await;
}

/// Every video is new: nothing analysed yet.
#[cfg(test)]
async fn knows_nothing_of_videos(server: &MockServer) {
    Mock::given(method("GET"))
        .and(wiremock::matchers::path_regex(format!("^{LIBRARY}/videos/[^/]+$")))
        .respond_with(ok(json!({ "analysis": null })))
        .mount(server)
        .await;
}

#[cfg(test)]
async fn takes_analysis(server: &MockServer, times: u64) {
    write(format!("{LIBRARY}/videos/analyse"))
        .respond_with(ResponseTemplate::new(202).set_body_json(json!({ "id": "j1", "kind": "k" })))
        .expect(times)
        .mount(server)
        .await;
}

/// The body of each request to `at`.
#[cfg(test)]
async fn bodies(server: &MockServer, at: &str) -> Vec<Value> {
    let all = server.received_requests().await.unwrap();
    all.iter().filter(|r| r.url.path() == at).map(|r| r.body_json().unwrap()).collect()
}

#[test]
fn a_request_names_each_item_once_and_is_bounded() {
    let request = |ids: Vec<String>| SendRequest { op_project: "family".into(), media_ids: ids }.checked();
    let twice = request(vec!["b".into(), "a".into(), "b".into()]).unwrap();
    assert_eq!(twice.media_ids, ["b", "a"]);
    assert!(request(Vec::new()).is_err());
    assert!(request(vec!["../x".into()]).is_err());
    assert!(request((0..201).map(|n| n.to_string()).collect()).is_err());
}

#[tokio::test]
async fn a_video_is_copied_under_a_name_that_says_nothing_taken_in_analysed_and_linked() {
    let server = MockServer::start().await;
    takes_a_run(&server, 1, "completed").await;
    lists_everything(&server).await;
    knows_nothing_of_videos(&server).await;
    takes_analysis(&server, 1).await;
    let install = Install::new().await;
    let footage = install.file("media/holiday at the lake.MOV", "second");
    let media = json!([install.copy("med_a", "med_a.mov", "first"), linked("med_b", "video", &footage)]);

    let items = sent(&server, &install, media, &["med_a", "med_b"]).await;

    let copies = install.sent();
    let mut bytes: Vec<String> = copies.iter().map(|f| std::fs::read_to_string(f).unwrap()).collect();
    bytes.sort();
    assert_eq!(bytes, ["first", "second"]);
    for copy in &copies {
        let name = copy.file_name().unwrap().to_str().unwrap();
        assert_eq!((name.len(), copy.extension().unwrap().to_str()), (68, Some("mov")), "{name}");
    }
    assert!(items.iter().all(|i| i.state == SendState::Waiting && i.sent && i.image_id.is_some()), "{items:?}");

    let run = bodies(&server, &format!("{PROJECT}/ingest/bulk")).await;
    assert_eq!(run, [json!({ "folder": "/library/films/sent", "source": "opencutroom" })]);
    let analysed = bodies(&server, &format!("{LIBRARY}/videos/analyse")).await;
    assert_eq!(analysed[0]["image_ids"].as_array().unwrap().len(), 2);

    let links = install.store.library_facts("p1".into(), "openprocessor".into(), &["med_a".into()]).await.unwrap();
    assert_eq!(links[0].remote_id, items[0].image_id.clone().unwrap());
    assert_eq!(links[0].op_project.as_deref(), Some("family"));

    let own = install.dir.path().to_str().unwrap().to_owned();
    for request in server.received_requests().await.unwrap() {
        let said = format!("{} {:?} {}", request.url, request.headers, String::from_utf8_lossy(&request.body));
        for private in ["p1", "med_a", "med_b", "holiday", own.as_str()] {
            assert!(!said.contains(private), "{private} went along: {said}");
        }
    }
}

#[tokio::test]
async fn a_retry_makes_one_library_item() {
    let server = MockServer::start().await;
    takes_a_run(&server, 1, "completed").await;
    lists_everything(&server).await;
    takes_analysis(&server, 1).await;
    let install = Install::new().await;
    let media = json!([install.copy("med_a", "med_a.mov", "first")]);
    let new = Mock::given(method("GET"))
        .and(wiremock::matchers::path_regex(format!("^{LIBRARY}/videos/[^/]+$")))
        .respond_with(ok(json!({ "analysis": null })))
        .up_to_n_times(1);
    new.mount(&server).await;
    Mock::given(method("GET"))
        .and(wiremock::matchers::path_regex(format!("^{LIBRARY}/videos/[^/]+$")))
        .respond_with(ok(json!({ "analysis": { "state": "done" } })))
        .mount(&server)
        .await;

    let first = sent(&server, &install, media.clone(), &["med_a"]).await;
    let again = sent(&server, &install, media, &["med_a"]).await;

    assert_eq!(install.sent().len(), 1);
    assert_eq!(again[0].image_id, first[0].image_id);
    assert_eq!((again[0].state, again[0].sent), (SendState::Analysed, false), "{again:?}");
}

#[tokio::test]
async fn a_file_in_the_films_folder_is_named_by_its_path_and_not_copied() {
    let server = MockServer::start().await;
    takes_a_run(&server, 1, "completed").await;
    lists_everything(&server).await;
    analysis(&server, "img-Lake day", json!({ "state": "analysing" })).await;
    takes_analysis(&server, 0).await;
    let install = Install::new().await;
    let film = install.file("data/films/Lake day.mp4", "film");

    let items = sent(&server, &install, json!([linked("med_f", "video", &film)]), &["med_f"]).await;

    let asked = bodies(&server, &format!("{PROJECT}/ingest/path_lookup")).await;
    assert_eq!(asked[0], json!({ "image_paths": ["/library/films/Lake day.mp4"] }));
    assert_eq!(install.sent(), Vec::<PathBuf>::new());
    assert_eq!(items[0].state, SendState::Waiting);
}

#[tokio::test]
async fn a_file_outside_the_allowed_folders_is_refused_and_nothing_leaves() {
    let server = MockServer::start().await;
    let install = Install::new().await;
    let secret = install.file("outside/secret.mp4", "secret");
    let link = install.dir.path().join("media/innocent.mp4");
    std::os::unix::fs::symlink(&secret, &link).unwrap();
    let song = install.file("media/song.mp3", "song");
    let climbing = json!({ "id": "climb", "kind": "video", "path": "../../../../outside/secret.mp4" });
    let gone = json!({ "id": "gone", "kind": "video", "path": "gone.mp4", "missing": true });
    let media = json!([
        linked("direct", "video", &secret),
        linked("linked", "video", &link),
        climbing,
        gone,
        linked("song", "audio", &song),
        { "id": "relative", "kind": "video", "path": "media/x.mp4", "storage": "linked" },
    ]);
    let ids = ["direct", "linked", "climb", "gone", "song", "relative", "unknown"];

    let items = sent(&server, &install, media, &ids).await;

    assert!(items.iter().all(|i| i.state == SendState::Refused && !i.sent && i.note.is_some()), "{items:?}");
    assert_eq!(install.sent(), Vec::<PathBuf>::new());
    assert_eq!(server.received_requests().await.unwrap().len(), 0);
}

#[tokio::test]
async fn photos_go_in_as_a_batch_and_one_the_library_holds_is_linked_too() {
    let server = MockServer::start().await;
    write(format!("{PROJECT}/ingest/batch"))
        .respond_with(|request: &Request| {
            let asked: Value = request.body_json().unwrap();
            let results: Vec<Value> = asked["items"]
                .as_array()
                .unwrap()
                .iter()
                .map(|item| {
                    let at = item["path"].as_str().unwrap();
                    if Path::new(at).extension().is_some_and(|kind| kind == "png") {
                        json!({ "status": "failed", "image_path": at, "error": "not\nreadable" })
                    } else {
                        json!({ "status": "duplicate", "image_path": at, "image_id": image_of(at) })
                    }
                })
                .collect();
            ok(json!({ "status": "partial", "summary": {}, "results": results }))
        })
        .mount(&server)
        .await;
    takes_a_run(&server, 0, "completed").await;
    let install = Install::new().await;
    let good = install.file("media/a.jpg", "a");
    let bad = install.file("media/b.png", "b");

    let media = json!([linked("good", "image", &good), linked("bad", "image", &bad)]);
    let items = sent(&server, &install, media, &["good", "bad"]).await;

    assert_eq!((items[0].state, items[0].image_id.is_some()), (SendState::InLibrary, true), "{items:?}");
    assert_eq!((items[1].state, items[1].note.as_deref()), (SendState::Failed, Some("not readable")));
}

#[tokio::test]
async fn a_video_the_library_does_not_list_is_said_to_be_waiting() {
    let server = MockServer::start().await;
    takes_a_run(&server, 1, "completed").await;
    write(format!("{PROJECT}/ingest/path_lookup")).respond_with(ok(json!({ "known_paths": {} }))).mount(&server).await;
    takes_analysis(&server, 0).await;
    let install = Install::new().await;
    let media = json!([install.copy("med_a", "med_a.mov", "first")]);

    let items = sent(&server, &install, media, &["med_a"]).await;

    assert_eq!((items[0].state, items[0].sent, &items[0].image_id), (SendState::Waiting, true, &None));
    assert!(items[0].note.as_deref().unwrap().contains("source"), "{items:?}");
}

#[tokio::test]
async fn a_busy_library_is_waited_for() {
    let server = MockServer::start().await;
    let busy = json!({ "detail": { "error": "bulk_ingest_busy", "message": "A run is going." } });
    write(format!("{PROJECT}/ingest/bulk"))
        .respond_with(ResponseTemplate::new(409).set_body_json(busy))
        .up_to_n_times(2)
        .mount(&server)
        .await;
    takes_a_run(&server, 1, "completed").await;
    lists_everything(&server).await;
    knows_nothing_of_videos(&server).await;
    takes_analysis(&server, 1).await;
    let install = Install::new().await;
    let media = json!([install.copy("med_a", "med_a.mov", "first")]);

    let items = sent(&server, &install, media, &["med_a"]).await;

    assert!(items[0].image_id.is_some(), "{items:?}");
}

#[tokio::test]
async fn cancel_ends_the_wait_and_says_what_was_sent() {
    let server = MockServer::start().await;
    takes_a_run(&server, 1, "running").await;
    let install = Install::new().await;
    let media = json!([install.copy("med_a", "med_a.mov", "first")]);
    let cancel = CancellationToken::new();
    let seen = Mutex::default();
    let stop = async {
        tokio::time::sleep(Duration::from_millis(200)).await;
        cancel.cancel();
    };

    let (ended, ()) = tokio::join!(send(&server, &install, media, &["med_a"], &cancel, &seen), stop);

    assert!(matches!(ended, Err(SuiteError::Cancelled)), "{ended:?}");
    let last = seen.lock().unwrap().last().cloned().unwrap();
    assert!(last.items[0].sent, "{last:?}");
    assert!(last.note.unwrap().contains("stays"), "says what left");
}

#[tokio::test]
async fn a_video_linked_by_an_earlier_send_and_never_analysed_is_asked_for() {
    let server = MockServer::start().await;
    knows_nothing_of_videos(&server).await;
    takes_analysis(&server, 1).await;
    let install = Install::new().await;
    let media = json!([install.copy("med_a", "med_a.mov", "first")]);
    let link = SuiteLink {
        project: "p1".into(),
        media_id: "med_a".into(),
        service: "openprocessor".into(),
        remote_id: "img-a".into(),
        op_project: Some("family".into()),
        created_at: 0,
    };
    install.store.upsert_suite_links(vec![link]).await.unwrap();

    let items = sent(&server, &install, media, &["med_a"]).await;

    assert_eq!((items[0].state, items[0].sent), (SendState::Waiting, false), "{items:?}");
    let asked = bodies(&server, &format!("{LIBRARY}/videos/analyse")).await;
    assert_eq!(asked, [json!({ "image_ids": ["img-a"] })]);
}

#[tokio::test]
async fn a_video_no_run_was_started_for_is_not_said_to_be_sent() {
    let server = MockServer::start().await;
    write(format!("{PROJECT}/ingest/bulk"))
        .respond_with(ResponseTemplate::new(409).set_body_json(json!({ "detail": { "error": "bulk_ingest_busy" } })))
        .mount(&server)
        .await;
    let install = Install::new().await;
    let media = json!([install.copy("med_a", "med_a.mov", "first")]);
    let cancel = CancellationToken::new();
    let seen = Mutex::default();
    let stop = async {
        tokio::time::sleep(Duration::from_millis(200)).await;
        cancel.cancel();
    };

    let (ended, ()) = tokio::join!(send(&server, &install, media, &["med_a"], &cancel, &seen), stop);

    assert!(matches!(ended, Err(SuiteError::Cancelled)), "{ended:?}");
    let last = seen.lock().unwrap().last().cloned().unwrap();
    assert!(!last.items[0].sent, "{last:?}");
}
