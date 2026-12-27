//! What is known of a project's media: the job that fills it in, and the routes, with a fake library and engine.

#[cfg(test)]
mod common;

use std::collections::HashMap;
use std::future::{Future, ready};
use std::path::Path;
use std::sync::{Arc, Mutex};

use common::{LIBRARY, get, ok};
use cutroom_core::Store;
use cutroom_core::store::suite_links::SuiteLink as Stored;
use cutroom_suite::{
    EngineReads, FactsContext, FactsResult, OpClient, PullJob, SuiteError, SuiteLink, SuiteState, Tools, router,
    run_facts,
};
use serde_json::{Value, json};
use tokio_util::sync::CancellationToken;
use wiremock::{MockServer, ResponseTemplate};

/// The server as these routes see it. The engine answers from `engine`, by path.
#[derive(Clone)]
struct State {
    store: Store,
    op: Option<OpClient>,
    engine: Arc<HashMap<String, Value>>,
    started: Arc<Mutex<usize>>,
    /// What the engine keeps of each media item's library facts, and lists with it.
    told: Arc<Mutex<HashMap<String, Value>>>,
    /// Every body it was sent.
    puts: Arc<Mutex<Vec<(String, Value)>>>,
}

#[cfg(test)]
impl EngineReads for State {
    fn read(&self, path: &str) -> impl Future<Output = Result<Value, SuiteError>> + Send {
        let mut answer = self.engine.get(path).cloned();
        if let Some(media) = answer.as_mut().and_then(|a| a["media"].as_array_mut()) {
            let told = self.told.lock().unwrap();
            for item in media {
                if let Some(facts) = item["id"].as_str().and_then(|id| told.get(id)) {
                    item["facts"] = facts.clone();
                }
            }
        }
        ready(answer.ok_or_else(|| SuiteError::NotFound(format!("no {path}"))))
    }

    fn put(&self, path: &str, body: &Value) -> impl Future<Output = Result<(), SuiteError>> + Send {
        self.puts.lock().unwrap().push((path.to_owned(), body.clone()));
        let media = path.split('/').nth(4).unwrap_or_default().to_owned();
        let mut told = self.told.lock().unwrap();
        match body["facts"].as_str() {
            Some(facts) => told.insert(media, facts.into()),
            None => told.remove(&media),
        };
        ready(Ok(()))
    }

    fn open(&self, _: &str) -> impl Future<Output = Result<reqwest::Response, SuiteError>> + Send {
        ready(Ok(axum::http::Response::new("video").into()))
    }
}

#[cfg(test)]
impl SuiteState for State {
    fn store(&self) -> &Store {
        &self.store
    }

    fn start_facts(&self, _: &str) -> impl Future<Output = Result<Option<Value>, SuiteError>> + Send {
        *self.started.lock().unwrap() += 1;
        ready(Ok(Some(json!({"id": "job-1"}))))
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

/// A project of three videos: two pulled from the library before facts were kept, one from elsewhere.
#[cfg(test)]
async fn project(dir: &Path, op: Option<OpClient>) -> State {
    let store = Store::open(&dir.join("t.sqlite")).await.unwrap();
    let link = |id: &str| Stored {
        project: "p1".into(),
        media_id: format!("m-{id}"),
        service: "openprocessor".into(),
        remote_id: id.into(),
        op_project: Some("family".into()),
        created_at: 1,
    };
    store.upsert_suite_links(vec![link("v1"), link("gone")]).await.unwrap();
    let video = |id: &str| json!({"id": id, "kind": "video", "name": id, "duration": 9.0, "status": "ready"});
    let engine = [
        ("/projects/p1/media", json!({"media": [video("m-v1"), video("m-gone"), video("own")]})),
        ("/projects/p1/media/own/picture-cuts?wait=50", json!({"cuts": [{"at": 4.0}], "done": true})),
        ("/projects/p1/media/own/faces?wait=50", json!({"spans": [{"start": 1.0, "end": 2.0}], "done": true})),
        ("/projects/p1/media/m-gone/picture-cuts?wait=50", json!({"cuts": [], "done": true})),
        ("/projects/p1/media/m-gone/faces?wait=50", json!({"spans": [], "done": true})),
    ];
    let engine = engine.into_iter().map(|(path, answer)| (path.to_owned(), answer)).collect();
    let (started, told, puts) = Default::default();
    State { store, op, engine: Arc::new(engine), started, told, puts }
}

/// The library as release 0.7.0 answers, with coordinates and a hidden person where it has them. Ana's face was
/// confirmed by a person, Rui's only recognized, and Sam is named on the picture with no state at all.
#[cfg(test)]
async fn library() -> MockServer {
    let server = MockServer::start().await;
    let detail = json!({"image_id": "v1", "media_kind": "video", "file_name": "beach.mp4", "caption": "At the beach",
        "capture": {"taken_local": "2026-06-14T10:12:00", "has_location": true,
            "location": {"latitude": 38.7223, "longitude": -9.1393}},
        "place": {"label": "Lisbon, Portugal", "point": {"key": "point:1", "name": "38.7223"}},
        "people": [{"person_id": "ana", "name": "Ana"}, {"person_id": "hid", "name": "Hidden"},
            {"person_id": "sam", "name": "Sam"}],
        "annotations": {"favourite": true}, "near_dup_group_id": "stack-1"});
    get(&server, &format!("{LIBRARY}/photos/v1"), ok(detail)).await;
    let video = json!({"image_id": "v1", "file_name": "beach.mp4", "duration_s": 9.0,
        "analysis": {"state": "done", "words": "Analyzed."},
        "captions": [
            {"caption_id": "sub", "source": "embedded", "cue_count": 90, "language": "en", "speakers": [], "url": "/x"},
            {"caption_id": "say", "source": "speech", "cue_count": 1, "language": "en", "speakers": [], "url": "/x"}],
        "highlight": {"start_s": 2.0, "end_s": 6.0, "score": 0.82, "reasons": ["A face in view"], "words": "Best."},
        "objects": [{"class_name": "dog", "spans": [{"start_s": 1.0, "end_s": 3.0, "words": ""}], "words": "A dog."}],
        "trim": null});
    get(&server, &format!("{LIBRARY}/videos/v1"), ok(video)).await;
    let people = json!({"image_id": "v1", "note": "", "people": [
        {"person_id": "ana", "name": "Ana", "cover_url": "/c", "spans": [{"start_s": 1.0, "end_s": 5.0, "words": ""}]},
        {"person_id": "rui", "name": "Rui", "cover_url": "/c", "spans": [{"start_s": 6.0, "end_s": 8.0, "words": ""}]}]});
    get(&server, &format!("{LIBRARY}/videos/v1/people"), ok(people)).await;
    let tracks = json!({"image_id": "v1", "note": "", "next_cursor": null, "tracks": [
        {"track_no": 1, "start_s": 1.0, "end_s": 5.0, "exemplar_face_id": "f", "person_id": "ana",
         "state": "confirmed"},
        {"track_no": 2, "start_s": 2.0, "end_s": 6.0, "exemplar_face_id": "g", "person_id": "rui",
         "state": "assigned"}]});
    get(&server, &format!("{LIBRARY}/videos/v1/face_tracks"), ok(tracks)).await;
    let vtt = ResponseTemplate::new(200)
        .set_body_raw("WEBVTT\n\n00:02.000 --> 00:03.000\n<v Ana>Look at the dog\n", "text/vtt");
    get(&server, &format!("{LIBRARY}/videos/v1/captions/say.vtt"), vtt).await;
    let named = |id: &str, name: &str| json!({"person_id": id, "name": name, "hidden": false});
    let visible =
        json!({"people": [named("ana", "Ana"), named("rui", "Rui"), named("sam", "Sam")], "next_cursor": null});
    get(&server, &format!("{LIBRARY}/people"), ok(visible)).await;
    server
}

#[cfg(test)]
async fn fill(state: &State, dir: &Path) -> Result<FactsResult, SuiteError> {
    use std::os::unix::fs::PermissionsExt;
    let ffmpeg = dir.join("ffmpeg");
    std::fs::write(&ffmpeg, "#!/bin/sh\nprintf 'pts_time:0\\nlavfi.blur=5\\n'\n").unwrap();
    std::fs::set_permissions(&ffmpeg, std::fs::Permissions::from_mode(0o755)).unwrap();
    let (imports, cancel) = (dir.join("imports"), CancellationToken::new());
    let tools = Tools { engine: state, ffmpeg: &ffmpeg, imports: &imports, cancel: &cancel };
    let client = state.op.as_ref();
    run_facts(FactsContext { client, tools, store: &state.store, project: "p1", progress: &|_, _| {} }).await
}

#[cfg(test)]
async fn serve(state: State) -> String {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}/api/projects/p1", listener.local_addr().unwrap());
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
async fn the_first_read_starts_a_job_that_fills_the_facts_in() {
    let (dir, server) = (tempfile::tempdir().unwrap(), library().await);
    let state = project(dir.path(), Some(common::client(&server))).await;
    let base = serve(state.clone()).await;
    let http = reqwest::Client::new();

    let (status, before) = call(http.get(format!("{base}/media-facts"))).await;
    assert_eq!((status, &before["job"]["id"]), (200, &json!("job-1")), "{before}");
    assert_eq!(before["items"][0]["analysis"]["source"], "waiting");

    // The item the library no longer has is measured by the next job, as any other video.
    assert_eq!(fill(&state, dir.path()).await.unwrap(), FactsResult { read: 2, measured: 1, failed: 0 });
    assert_eq!(fill(&state, dir.path()).await.unwrap(), FactsResult { read: 0, measured: 1, failed: 0 });
    assert_eq!(fill(&state, dir.path()).await.unwrap(), FactsResult::default());

    let (_, body) = call(http.get(format!("{base}/media-facts"))).await;
    assert_eq!((&body["job"], &body["note"]), (&Value::Null, &Value::Null), "{body}");
    assert_eq!(*state.started.lock().unwrap(), 1);
    let beach = &body["items"][0];
    assert_eq!(beach["people"], json!([{"name": "Ana", "confirmed": true}]));
    assert_eq!((&beach["caption"], &beach["place"]), (&json!("At the beach"), &json!("Lisbon, Portugal")));
    assert_eq!((&beach["favourite"], &beach["stack_id"]), (&json!(true), &json!("stack-1")));
    assert_eq!((&beach["highlight"]["score"], &beach["objects"]), (&json!(0.82), &json!(["dog"])));
    assert_eq!((&beach["speech"], &beach["analysis"]["source"]), (&json!("Look at the dog"), &json!("library")));
    let own = &body["items"][2];
    assert_eq!((&own["analysis"]["source"], &own["sharpness"]), (&json!("measured"), &json!(1.0)));
    assert_eq!((&own["cuts"], &own["face_spans"]), (&json!(1), &json!(1)));
    for secret in ["38.7223", "9.1393", "Hidden", "point", "Rui", "Sam"] {
        assert!(!body.to_string().contains(secret), "{secret} in {body}");
    }
}

#[tokio::test]
async fn a_library_without_the_analysis_still_gives_the_rest() {
    let (dir, server) = (tempfile::tempdir().unwrap(), MockServer::start().await);
    let detail = json!({"image_id": "v1", "media_kind": "video", "file_name": "beach.mp4", "caption": "At the beach"});
    get(&server, &format!("{LIBRARY}/photos/v1"), ok(detail)).await;
    let state = project(dir.path(), Some(common::client(&server))).await;
    assert_eq!(fill(&state, dir.path()).await.unwrap().read, 2);
    let (_, body) = call(reqwest::Client::new().get(format!("{}/media-facts", serve(state).await))).await;
    assert_eq!(body["items"][0]["caption"], "At the beach");
    assert_eq!(body["items"][0]["analysis"]["source"], "waiting", "it is measured instead");
}

#[tokio::test]
async fn without_a_library_every_video_is_measured() {
    let dir = tempfile::tempdir().unwrap();
    let mut state = project(dir.path(), None).await;
    let known = Arc::make_mut(&mut state.engine);
    for reading in ["picture-cuts", "faces"] {
        known.insert(format!("/projects/p1/media/m-v1/{reading}?wait=50"), json!({"done": true}));
    }
    assert_eq!(fill(&state, dir.path()).await.unwrap(), FactsResult { read: 0, measured: 3, failed: 0 });
    let (_, body) = call(reqwest::Client::new().get(format!("{}/media-facts", serve(state).await))).await;
    assert!(body["note"].as_str().unwrap().contains("not set up"), "{body}");
}

#[tokio::test]
async fn a_library_that_does_not_answer_leaves_its_items_to_be_read() {
    let (dir, server) = (tempfile::tempdir().unwrap(), library().await);
    let state = project(dir.path(), Some(common::client(&server))).await;
    drop(server);
    let deaf = MockServer::start().await;
    get(&deaf, &format!("{LIBRARY}/people"), ok(json!({"people": []}))).await;
    get(&deaf, &format!("{LIBRARY}/photos/v1"), ResponseTemplate::new(500)).await;
    get(&deaf, &format!("{LIBRARY}/photos/gone"), ResponseTemplate::new(500)).await;
    let state = State { op: Some(common::client(&deaf)), ..state };
    assert_eq!(fill(&state, dir.path()).await.unwrap(), FactsResult { read: 0, measured: 1, failed: 2 });
    // Nothing else is left to do, so the job says it failed and is not started again at every look.
    assert!(fill(&state, dir.path()).await.is_err());
}

#[tokio::test]
async fn facts_come_in_pages_of_the_projects_own_order() {
    let dir = tempfile::tempdir().unwrap();
    let base = serve(project(dir.path(), None).await).await;
    let http = reqwest::Client::new();
    let mut seen = Vec::new();
    let mut next = String::new();
    loop {
        let (status, body) = call(http.get(format!("{base}/media-facts?limit=2&cursor={next}"))).await;
        assert_eq!(status, 200);
        seen.extend(body["items"].as_array().unwrap().iter().map(|i| i["media_id"].as_str().unwrap().to_owned()));
        match body["next_cursor"].as_str() {
            Some(cursor) => cursor.clone_into(&mut next),
            None => break,
        }
    }
    assert_eq!(seen, ["m-v1", "m-gone", "own"]);
    for wrong in ["limit=0", "limit=201", "cursor=deleted"] {
        assert_eq!(call(http.get(format!("{base}/media-facts?{wrong}"))).await.0, 400, "{wrong}");
    }
}

#[tokio::test]
async fn shots_are_ranked_and_what_nobody_looked_at_is_named() {
    let (dir, server) = (tempfile::tempdir().unwrap(), library().await);
    let state = project(dir.path(), Some(common::client(&server))).await;
    let base = serve(state.clone()).await;
    let http = reqwest::Client::new();
    let shots = |query: &str| call(http.get(format!("{base}/shots?{query}")));

    let (status, body) = shots("").await;
    assert_eq!((status, body["items"].as_array().map(Vec::len)), (200, Some(0)), "{body}");
    assert_eq!(body["without_analysis"][2], json!({"media_id": "own", "name": "own", "why": "Still to be read."}));
    assert_eq!(body["job"]["id"], "job-1");

    fill(&state, dir.path()).await.unwrap();
    let (_, body) = shots("").await;
    let best = &body["items"][0];
    assert_eq!((&best["media_id"], &best["start_s"], &best["end_s"]), (&json!("m-v1"), &json!(2.0), &json!(6.0)));
    assert_eq!(best["people"], json!([{"name": "Ana", "confirmed": true}]));
    assert_eq!((&best["words"], &best["objects"]), (&json!("Look at the dog"), &json!(["dog"])));
    // One of the stack, then the two shots of the measured video.
    let from: Vec<_> = body["items"].as_array().unwrap().iter().map(|i| i["media_id"].as_str().unwrap()).collect();
    assert_eq!(from, ["m-v1", "own", "own"]);

    let (_, first) = shots("limit=1").await;
    let (_, second) = shots(&format!("limit=1&cursor={}", first["next_cursor"].as_str().unwrap())).await;
    assert_eq!(second["items"][0], body["items"][1]);

    for (query, found) in [
        ("person=ana&object=dog&place=lisbon&favourite=true", 1),
        ("person=Rui", 0),
        ("q=Sam", 0),
        ("min_rating=1", 0),
        ("q=look+dog", 1),
        ("media=own", 2),
    ] {
        assert_eq!(shots(query).await.1["items"].as_array().unwrap().len(), found, "{query}");
    }
    assert_eq!(shots("media=elsewhere").await.0, 404);
}

#[tokio::test]
async fn one_video_is_searched_by_the_library_itself() {
    let (dir, server) = (tempfile::tempdir().unwrap(), library().await);
    let state = project(dir.path(), Some(common::client(&server))).await;
    fill(&state, dir.path()).await.unwrap();
    let base = serve(state).await;
    let ask = async || {
        call(reqwest::Client::new().get(format!("{base}/shots?media=m-v1&q=somebody+dancing"))).await.1["items"].take()
    };
    // Without the library's answer, nothing kept is about it.
    assert_eq!(ask().await, json!([]));
    let moments = json!({"image_id": "v1", "note": "", "q": "somebody dancing", "moments": [
        {"t_s": 4.0, "time_words": "0:04", "start_s": 3.0, "end_s": 7.0, "why": "picture",
         "why_words": "What is in the picture matches.", "frame": null}]});
    get(&server, &format!("{LIBRARY}/videos/v1/moments"), ok(moments)).await;
    let found = ask().await;
    assert_eq!((&found[0]["start_s"], &found[0]["end_s"]), (&json!(3.0), &json!(7.0)));
    assert_eq!(found[0]["reasons"][0], "What is in the picture matches.");
}

#[tokio::test]
async fn a_rating_and_keywords_are_kept_for_media_of_the_project() {
    let dir = tempfile::tempdir().unwrap();
    let base = serve(project(dir.path(), None).await).await;
    let http = reqwest::Client::new();
    let marks = json!({"rating": 4, "keywords": [" beach ", "Beach"]});
    let (status, body) = call(http.put(format!("{base}/media/own/marks")).json(&marks)).await;
    assert_eq!((status, body), (200, json!({"rating": 4, "keywords": ["beach"]})));
    let (_, body) = call(http.get(format!("{base}/media-facts"))).await;
    assert_eq!((&body["items"][2]["rating"], &body["items"][2]["keywords"]), (&json!(4), &json!(["beach"])));

    let put = |media: &str, body: Value| call(http.put(format!("{base}/media/{media}/marks")).json(&body));
    assert_eq!(put("own", json!({"rating": 6})).await.0, 400);
    assert_eq!(put("own", json!({"rating": -1})).await.0, 400);
    assert_eq!(put("elsewhere", json!({"rating": 1})).await.0, 404);
}

#[tokio::test]
async fn the_engine_is_told_what_the_library_knows_of_each_file() {
    let (dir, server) = (tempfile::tempdir().unwrap(), library().await);
    let state = project(dir.path(), Some(common::client(&server))).await;
    fill(&state, dir.path()).await.unwrap();
    let line = "Taken 2026-06-14 10:12. Place: Lisbon, Portugal. People: Ana. A favourite. In view: dog. \
                Caption: At the beach.";
    let told = vec![("/projects/p1/media/m-v1/facts".to_owned(), json!({"facts": line}))];
    assert_eq!(*state.puts.lock().unwrap(), told, "only the file the library knows");

    // What the engine already has is not sent again, and no job is started for it.
    fill(&state, dir.path()).await.unwrap();
    let base = serve(state.clone()).await;
    let http = reqwest::Client::new();
    call(http.get(format!("{base}/media-facts"))).await;
    assert_eq!((state.puts.lock().unwrap().len(), *state.started.lock().unwrap()), (1, 0));

    // The engine lost it, or the facts were read before anyone told it: the next look sends it.
    state.told.lock().unwrap().clear();
    let (_, body) = call(http.get(format!("{base}/media-facts"))).await;
    assert_eq!((*state.started.lock().unwrap(), &body["job"]), (1, &Value::Null), "nothing is waiting to be read");
    fill(&state, dir.path()).await.unwrap();
    assert_eq!(state.puts.lock().unwrap().len(), 2);
}
