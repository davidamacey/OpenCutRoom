//! The pull job against the fake library and engine.

#[cfg(test)]
mod common;

use std::future::{Future, ready};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use common::{LIBRARY, client, get, ok};
use cutroom_suite::{MomentRange, Progress, PullContext, PullEngine, PullRequest, PullResult, SuiteError, run_pull};
use serde_json::{Value, json};
use wiremock::matchers::{method, path_regex};
use wiremock::{Mock, MockServer, ResponseTemplate};

/// (file name, import id)
#[derive(Clone, Default)]
struct FakeEngine {
    imported: Arc<Mutex<Vec<(String, String)>>>,
    proposals: Arc<Mutex<Vec<Value>>>,
    /// (media id, the line kept with it)
    described: Arc<Mutex<Vec<(String, String)>>>,
    /// What the project's timeline is; an empty video track when unset.
    timeline: Option<Value>,
}

#[cfg(test)]
impl PullEngine for FakeEngine {
    fn import_media(
        &self,
        _: &str,
        path: &Path,
        name: &str,
        import_id: &str,
    ) -> impl Future<Output = Result<String, SuiteError>> + Send {
        assert!(path.is_file(), "the engine is given a file that exists");
        let mut imported = self.imported.lock().unwrap();
        imported.push((name.to_owned(), import_id.to_owned()));
        ready(Ok(format!("media-{}", imported.len())))
    }

    fn imported(&self, _: &str, _: &PullResult) -> impl Future<Output = ()> + Send {
        ready(())
    }

    fn describe_media(&self, _: &str, media: &str, facts: &str) -> impl Future<Output = Result<(), SuiteError>> + Send {
        self.described.lock().unwrap().push((media.to_owned(), facts.to_owned()));
        ready(Ok(()))
    }

    fn timeline(&self, _: &str) -> impl Future<Output = Result<Value, SuiteError>> + Send {
        let empty = || json!({"tracks": [{"id": "v1", "kind": "video", "clips": []}]});
        ready(Ok(self.timeline.clone().unwrap_or_else(empty)))
    }

    fn propose_change(&self, _: &str, body: &Value) -> impl Future<Output = Result<(), SuiteError>> + Send {
        self.proposals.lock().unwrap().push(body.clone());
        ready(Ok(()))
    }
}

#[cfg(test)]
fn photo(id: &str, taken: &str, bytes: u64) -> Value {
    json!({"image_id": id, "media_kind": "photo", "file_name": "IMG.JPG", "file_size_bytes": bytes,
           "width": 400, "height": 300, "source_state": "present",
           "capture": {"taken_local": taken, "location": {"lat": 1.5, "lon": 2.5}},
           "place": {"label": "Lisbon"}, "people": [{"person_id": "p1", "name": "Ana"}]})
}

/// Serve one item's detail and bytes.
#[cfg(test)]
async fn item(server: &MockServer, id: &str, detail: Value, bytes: &[u8]) {
    let video = detail["media_kind"] == "video";
    get(server, &format!("{LIBRARY}/photos/{id}"), ok(detail)).await;
    let at = if video {
        format!("{LIBRARY}/videos/{id}/file")
    } else {
        format!("/curation/projects/family/images/{id}/file")
    };
    get(server, &at, ResponseTemplate::new(200).set_body_bytes(bytes.to_vec())).await;
}

#[cfg(test)]
async fn pull(
    server: &MockServer,
    engine: &FakeEngine,
    imports: &Path,
    request: PullRequest,
    cancelled: &(dyn Fn() -> bool + Send + Sync),
) -> Result<PullResult, SuiteError> {
    let client = client(server);
    let progress = |_: Progress| {};
    let ctx = PullContext { client: &client, engine, imports, project: "proj1", progress: &progress, cancelled };
    run_pull(ctx, &request).await
}

#[cfg(test)]
fn scratch(name: &str) -> std::path::PathBuf {
    let folder = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("pull-{name}-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&folder).unwrap();
    folder
}

#[cfg(test)]
fn items(ids: &[&str]) -> PullRequest {
    PullRequest {
        op_project: Some("family".into()),
        item_ids: ids.iter().map(|id| (*id).to_owned()).collect(),
        ..PullRequest::default()
    }
}

const NEVER: &(dyn Fn() -> bool + Send + Sync) = &|| false;

#[tokio::test]
async fn copies_oldest_first_and_reuses_complete_files() {
    let server = MockServer::start().await;
    item(&server, "b", photo("b", "2026-06-12T09:00:00", 4), b"bbbb").await;
    item(&server, "a", photo("a", "2026-06-10T14:32:00", 3), b"aaa").await;
    get(&server, &format!("{LIBRARY}/photos/lost"), ResponseTemplate::new(404)).await;
    let people = json!({"people": [{"person_id": "p1", "name": "Ana", "hidden": false}]});
    get(&server, &format!("{LIBRARY}/people"), ok(people)).await;
    let (engine, imports) = (FakeEngine::default(), scratch("reuse"));

    let result = pull(&server, &engine, &imports, items(&["b", "lost", "a"]), NEVER).await.unwrap();
    let names: Vec<_> = engine.imported.lock().unwrap().iter().map(|(name, _)| name.clone()).collect();
    assert_eq!(names, ["2026-06-10_1432_a.jpg", "2026-06-12_0900_b.jpg"]);
    assert_eq!(std::fs::read(imports.join("proj1").join(&names[0])).unwrap(), b"aaa");
    assert_eq!(result.failed.len(), 1);
    assert_eq!(result.items[0].source.place.as_deref(), Some("Lisbon"));
    let record = serde_json::to_string(&result).unwrap();
    // A photo's names carry no confirmation, and the assistant reads this record.
    assert!(!record.contains("Ana"), "{record}");
    assert!(!record.contains("location") && !record.contains(imports.to_str().unwrap()), "{record}");
    assert!(engine.proposals.lock().unwrap().is_empty(), "picked items alone make no timeline");

    let downloads =
        |requests: Vec<wiremock::Request>| requests.iter().filter(|r| r.url.path().ends_with("/file")).count();
    assert_eq!(downloads(server.received_requests().await.unwrap()), 2);
    pull(&server, &engine, &imports, items(&["a"]), NEVER).await.unwrap();
    assert_eq!(downloads(server.received_requests().await.unwrap()), 2, "a complete file is not fetched again");
    let imported = engine.imported.lock().unwrap();
    assert_eq!(imported[0].1, imported[2].1, "the same item keeps its import id");
}

#[tokio::test]
async fn a_track_that_cannot_be_read_stops_the_proposal_instead_of_vanishing() {
    let server = MockServer::start().await;
    let video = json!({"image_id": "v", "media_kind": "video", "file_name": "MVI.MOV", "file_size_bytes": 3});
    item(&server, "v", video, b"mov").await;
    // The second track has no id: dropped silently, its thirty seconds would be laid over.
    let timeline = json!({"tracks": [
        {"id": "v1", "kind": "video", "clips": []},
        {"kind": "video", "clips": [{"timelineIn": 0.0, "sourceIn": 0.0, "sourceOut": 30.0}]}
    ]});
    let engine = FakeEngine { timeline: Some(timeline), ..FakeEngine::default() };
    let request = PullRequest {
        op_project: Some("family".into()),
        moments: vec![MomentRange { image_id: "v".into(), start_s: 1.0, end_s: 2.0 }],
        ..PullRequest::default()
    };

    let result = pull(&server, &engine, &scratch("bad-track"), request, NEVER).await.unwrap();

    assert_eq!(result.items.len(), 1, "the file is still imported");
    assert!(engine.proposals.lock().unwrap().is_empty(), "{:?}", engine.proposals.lock().unwrap());
    assert!(result.warnings.iter().any(|w| w.contains("no timeline was proposed")), "{:?}", result.warnings);
}

#[tokio::test]
async fn picked_moments_become_a_proposal() {
    let server = MockServer::start().await;
    let video = json!({"image_id": "v", "media_kind": "video", "file_name": "MVI.MOV", "file_size_bytes": 3});
    item(&server, "v", video, b"mov").await;
    let (engine, imports) = (FakeEngine::default(), scratch("moments"));
    let request = PullRequest {
        op_project: Some("family".into()),
        moments: vec![MomentRange { image_id: "v".into(), start_s: 40.0, end_s: 42.0 }],
        ..PullRequest::default()
    };
    let result = pull(&server, &engine, &imports, request, NEVER).await.unwrap();
    assert_eq!(result.timeline_clips, 1);
    let proposals = engine.proposals.lock().unwrap();
    assert_eq!(proposals[0]["ops"][0]["clip"]["mediaId"], "media-1");
    assert_eq!(proposals[0]["ops"][0]["clip"]["sourceIn"], 40.0);
}

#[tokio::test]
async fn cancelling_keeps_what_was_copied_and_leaves_no_partial_file() {
    let server = MockServer::start().await;
    item(&server, "a", photo("a", "2026-01-01T00:00:00", 3), b"aaa").await;
    item(&server, "b", photo("b", "2026-01-02T00:00:00", 3), b"bbb").await;
    let (engine, imports) = (FakeEngine::default(), scratch("cancel"));
    let flag = AtomicBool::new(false);
    let seen = Mutex::new(Vec::new());
    let client = client(&server);
    // Cancel while the first file is being handled: the second must not be fetched.
    let progress = |p: Progress| {
        seen.lock().unwrap().push(p.done);
        flag.store(p.done == 1, Ordering::SeqCst);
    };
    let cancelled = || flag.load(Ordering::SeqCst);
    let ctx = PullContext {
        client: &client,
        engine: &engine,
        imports: &imports,
        project: "proj1",
        progress: &progress,
        cancelled: &cancelled,
    };
    let result = run_pull(ctx, &items(&["a", "b"])).await.unwrap();
    assert!(result.cancelled);
    assert_eq!(result.items.len(), 1);
    let files: Vec<_> = std::fs::read_dir(imports.join("proj1")).unwrap().map(|f| f.unwrap().file_name()).collect();
    assert_eq!(files, ["2026-01-01_0000_a.jpg"]);
}

#[tokio::test]
async fn a_refused_key_stops_the_pull_with_its_reason() {
    let server = MockServer::start().await;
    get(&server, &format!("{LIBRARY}/photos/a"), ResponseTemplate::new(401)).await;
    let engine = FakeEngine::default();
    let error = pull(&server, &engine, &scratch("refused"), items(&["a"]), NEVER).await.unwrap_err();
    assert_eq!(error.status_and_code().1, "op_http_401");
}

#[tokio::test]
async fn without_a_named_library_the_default_one_is_used() {
    let server = MockServer::start().await;
    let project =
        |slug: &str, kind: &str| json!({"slug": slug, "display_name": slug, "kind": kind, "status": "active"});
    let projects = json!({"projects": [project("work", "workspace"), project("family", "library")],
                          "default_slug": "work"});
    get(&server, "/curation/projects", ok(projects)).await;
    item(&server, "a", photo("a", "2026-01-01T00:00:00", 3), b"aaa").await;
    let request = PullRequest { op_project: None, ..items(&["a"]) };
    let result = pull(&server, &FakeEngine::default(), &scratch("default"), request, NEVER).await.unwrap();
    assert_eq!(result.op_project, "family");
    assert_eq!(result.items.len(), 1);
}

#[tokio::test]
async fn the_built_in_library_is_found_though_no_list_names_it() {
    // OpenProcessor never lists its built-in library; it is asked for by name.
    let server = MockServer::start().await;
    let project =
        |slug: &str, kind: &str| json!({"slug": slug, "display_name": slug, "kind": kind, "status": "active"});
    let listed = json!({"projects": [project("default", "workspace")], "default_slug": "default"});
    get(&server, "/curation/projects", ok(listed)).await;
    get(&server, "/curation/projects/core", ok(project("core", "library"))).await;
    Mock::given(method("GET"))
        .and(path_regex("^/curation/projects/core/.*"))
        .respond_with(ResponseTemplate::new(404))
        .mount(&server)
        .await;
    let request = PullRequest { op_project: None, ..items(&["a"]) };
    let pulled = pull(&server, &FakeEngine::default(), &scratch("core"), request, NEVER).await;
    let asked = server.received_requests().await.unwrap();
    assert!(
        asked.iter().any(|r| r.url.path().starts_with("/curation/projects/core/")),
        "the pull must read from the built-in library: {pulled:?}"
    );
}

/// A memory of one photo with a song, in a library that lists `tracks`.
#[cfg(test)]
async fn memory_with_song(server: &MockServer, tracks: Value) {
    item(server, "a", photo("a", "2026-06-10T14:32:00", 3), b"aaa").await;
    let timeline = json!({"timeline": {"version": 1, "items": [
        {"image_id": "a", "start_s": 0.0, "duration_s": 3.0, "transition": "cut", "transition_s": 0}],
        "music": {"track_id": "t", "start_s": 0.0, "gain_db": 0.0, "fade_in_s": 0.0, "fade_out_s": 1.0}}});
    get(server, &format!("{LIBRARY}/memories/m1/timeline"), ok(timeline)).await;
    get(server, &format!("{LIBRARY}/music"), ok(json!({ "tracks": tracks }))).await;
    let sound = ResponseTemplate::new(200).set_body_raw(b"ID3sound".to_vec(), "audio/mpeg");
    get(server, &format!("{LIBRARY}/music/t/audio"), sound).await;
}

#[cfg(test)]
fn memory() -> PullRequest {
    PullRequest { op_project: Some("family".into()), memory_id: Some("m1".into()), ..PullRequest::default() }
}

#[tokio::test]
async fn a_memory_keeps_its_song() {
    let server = MockServer::start().await;
    let track = json!([{"track_id": "t", "title": "Dawn", "artist": "A", "licence": "cc0", "duration_s": 90.0}]);
    memory_with_song(&server, track).await;
    let engine = FakeEngine::default();

    let result = pull(&server, &engine, &scratch("song"), memory(), NEVER).await.unwrap();

    assert!(result.warnings.is_empty(), "{:?}", result.warnings);
    assert_eq!(engine.imported.lock().unwrap().len(), 2);
    assert_eq!(engine.described.lock().unwrap()[0].0, "media-2");
    let ops = engine.proposals.lock().unwrap()[0]["ops"].clone();
    let song = ops.as_array().unwrap().iter().find(|op| op["clip"]["mediaId"] == "media-2").expect("no song");
    assert_eq!(song["clip"]["sourceOut"], 3.0);
}

#[tokio::test]
async fn a_song_that_cannot_come_along_is_a_warning_not_a_failure() {
    let gone = json!([]);
    let uncredited = json!([{"track_id": "t", "title": "Dawn", "artist": "", "licence": "cc_by"}]);
    for (tracks, why) in [(gone, "no such track"), (uncredited, "artist")] {
        let server = MockServer::start().await;
        memory_with_song(&server, tracks).await;
        let engine = FakeEngine::default();

        let result = pull(&server, &engine, &scratch("no-song"), memory(), NEVER).await.unwrap();

        assert_eq!((result.items.len(), result.timeline_clips), (1, 1), "the film is still proposed");
        assert_eq!(engine.imported.lock().unwrap().len(), 1);
        assert!(result.warnings.iter().any(|w| w.contains(why)), "{why}: {:?}", result.warnings);
        let requests = server.received_requests().await.unwrap();
        assert!(requests.iter().all(|r| !r.url.path().ends_with("/audio")), "{why}");
    }
}
