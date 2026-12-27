use std::{future::ready, sync::Mutex};

use super::*;
use crate::{
    takes::NewTake,
    testing::{FakeProvider, Folder, Log, MemoryTakes, engine, sent},
};

#[derive(Clone)]
struct Server {
    provider: Option<Arc<FakeProvider>>,
    engine: HttpEngine,
    takes: MemoryTakes,
    folder: Arc<Folder>,
    queued: Arc<Mutex<Vec<GenJob>>>,
}

impl GenState for Server {
    type Takes = MemoryTakes;

    fn provider(&self) -> Option<Arc<dyn GenerationProvider>> {
        self.provider.clone().map(|p| p as Arc<dyn GenerationProvider>)
    }
    fn engine(&self) -> HttpEngine {
        self.engine.clone()
    }
    fn takes(&self) -> MemoryTakes {
        self.takes.clone()
    }
    fn data_dir(&self) -> PathBuf {
        self.folder.path().to_path_buf()
    }
    fn previews(&self) -> Previews {
        Previews::from_anywhere()
    }
    fn submit(&self, job: GenJob) -> impl Future<Output = Result<Value, GenError>> + Send {
        self.queued.lock().unwrap().push(job);
        ready(Ok(json!({ "id": "job-1" })))
    }
}

async fn start(configured: bool) -> (String, Server, Log) {
    let (engine, log) = engine().await;
    let server = Server {
        provider: configured.then(Arc::default),
        engine,
        takes: MemoryTakes::default(),
        folder: Arc::new(Folder::new()),
        queued: Arc::default(),
    };
    let app = axum::Router::from(router::<Server>()).with_state(server.clone());
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    (url, server, log)
}

async fn call(request: reqwest::RequestBuilder) -> (u16, Value) {
    let response = request.send().await.unwrap();
    let status = response.status().as_u16();
    (status, response.json().await.unwrap_or_default())
}

#[tokio::test]
async fn models_say_why_generation_is_off() {
    let (url, ..) = start(false).await;
    let (status, body) = call(reqwest::Client::new().get(format!("{url}/api/gen/models"))).await;
    assert_eq!((status, body["available"].as_bool()), (200, Some(false)));
    assert_eq!(body["items"], json!([]));
    assert!(body["reason"].as_str().unwrap().contains("Settings"));
    assert_eq!(body["configured"], false, "the page shows a setup notice, not a failure");
    let (status, body) =
        call(reqwest::Client::new().post(format!("{url}/api/projects/p1/gen/image")).json(&json!({ "prompt": "x" })))
            .await;
    assert_eq!((status, body["error"]["code"].as_str()), (409, Some("generation_not_configured")));
}

#[tokio::test]
async fn a_video_request_is_queued_as_a_job() {
    let (url, server, _) = start(true).await;
    let client = reqwest::Client::new();
    let (_, models) = call(client.get(format!("{url}/api/gen/models"))).await;
    assert_eq!((models["items"][1]["id"].as_str(), models["chat_model"].as_str()), (Some("vid"), Some("chat")));
    assert_eq!(models["configured"], true);
    let request = json!({ "prompt": "x", "seconds": 4, "from_frame": { "time": 2.0 } });
    let (status, body) = call(client.post(format!("{url}/api/projects/p1/gen/video")).json(&request)).await;
    assert_eq!((status, body["job"]["id"].as_str()), (202, Some("job-1")));
    let job = server.queued.lock().unwrap()[0].clone();
    let seconds = serde_json::to_value(&job).unwrap()["params"]["seconds"].as_f64();
    assert_eq!((job.kind(), job.project_id.as_str(), seconds), ("gen_video", "p1", Some(4.0)));
    let bad = json!({ "prompt": "x", "size": "huge" });
    let (status, body) = call(client.post(format!("{url}/api/projects/p1/gen/video")).json(&bad)).await;
    assert_eq!((status, body["error"]["code"].as_str()), (400, Some("invalid_request")));
    let (status, body) = call(client.post(format!("{url}/api/projects/p1/gen/video")).json(&json!({}))).await;
    assert_eq!((status, body["error"]["code"].as_str()), (400, Some("invalid_request")));
    assert_eq!(server.queued.lock().unwrap().len(), 1);
}

#[tokio::test]
async fn a_sound_request_is_queued_and_a_wrong_one_is_not() {
    let (url, server, _) = start(true).await;
    let client = reqwest::Client::new();
    let send = |body: Value| call(client.post(format!("{url}/api/projects/p1/gen/sound")).json(&body));
    let (status, body) = send(json!({ "sound": "music", "prompt": "a piano", "seconds": 20, "at": 3 })).await;
    assert_eq!((status, body["job"]["id"].as_str()), (202, Some("job-1")));
    assert_eq!(server.queued.lock().unwrap()[0].kind(), "gen_sound");
    for bad in [
        json!({ "sound": "music", "prompt": "a piano" }),
        json!({ "sound": "speech", "prompt": "a piano", "seconds": 20 }),
        json!({ "sound": "music", "prompt": "a piano", "seconds": 20, "tempo": 90 }),
    ] {
        let (status, body) = send(bad).await;
        assert_eq!((status, body["error"]["code"].as_str()), (400, Some("invalid_request")));
    }
    assert_eq!(server.queued.lock().unwrap().len(), 1);
}

#[tokio::test]
async fn the_version_chosen_is_placed_as_one_change_to_review() {
    let (url, _, log) = start(true).await;
    let client = reqwest::Client::new();
    let send = |body: Value| call(client.post(format!("{url}/api/projects/p1/gen/sound/place")).json(&body));
    let (status, body) = send(json!({ "media_id": "new-media", "sound": "music", "at": 6, "seconds": 2 })).await;
    assert_eq!((status, body["change_id"].as_str()), (200, Some("change-1")));
    let change: Value = serde_json::from_str(&sent(&log, "/changes?summary=true").unwrap().body).unwrap();
    let clip = &change["ops"][0]["clip"];
    assert_eq!((clip["timelineIn"].as_f64(), clip["sourceOut"].as_f64()), (Some(6.0), Some(2.0)));
    assert_eq!(body["clip_id"], clip["id"]);
    assert!(change.get("autoApprove").is_none());
    let (status, body) = send(json!({ "media_id": "reading", "sound": "music", "at": 6 })).await;
    assert_eq!((status, body["error"]["code"].as_str()), (409, Some("not_ready")));
    let both = json!({ "track_id": "A1", "start": 5, "end": 6 });
    for bad in
        [json!({}), json!({ "at": 1, "gap": both }), json!({ "gap": { "track_id": "V1", "start": 4, "end": 7 } })]
    {
        let mut request = json!({ "media_id": "new-media", "sound": "sound_effect" });
        request.as_object_mut().unwrap().extend(bad.as_object().unwrap().clone());
        assert_eq!(send(request).await.0, 400, "{bad}");
    }
}

#[tokio::test]
async fn free_sounds_are_searched_only_with_words_and_added_as_a_job() {
    let (url, server, _) = start(true).await;
    let provider = server.provider.clone().unwrap();
    let client = reqwest::Client::new();
    let (_, library) = call(client.get(format!("{url}/api/sounds"))).await;
    assert_eq!(library, json!({ "available": true, "reason": null }));
    for bad in ["q=&sound=music", "q=rain", "q=rain&sound=speech", "q=rain&sound=music&limit=51", "q=a&sound=music&x=1"]
    {
        let (status, body) = call(client.get(format!("{url}/api/sounds/search?{bad}"))).await;
        assert_eq!((status, body["error"]["code"].as_str()), (400, Some("invalid_request")), "{bad}");
    }
    // Neither opening the panel nor a wrong request sends a word to a library.
    assert!(provider.searches.lock().unwrap().is_empty());
    let (status, found) = call(client.get(format!("{url}/api/sounds/search?q=rain&sound=sound_effect"))).await;
    assert_eq!((status, found["next_cursor"].as_str()), (200, Some("2")));
    assert_eq!(found["items"][0]["credit"], "\"Rain\" by Ann, CC BY 4.0");

    let send = |body: Value| call(client.post(format!("{url}/api/projects/p1/sounds")).json(&body));
    let (status, body) =
        send(json!({ "source": "freesound", "item_id": "77", "sound": "sound_effect", "at": 3 })).await;
    assert_eq!((status, body["job"]["id"].as_str()), (202, Some("job-1")));
    let job = server.queued.lock().unwrap()[0].clone();
    assert_eq!(job.kind(), "library_sound");
    // A retry reads the stored input.
    let stored = serde_json::to_value(&job).unwrap();
    assert_eq!(serde_json::from_value::<GenJob>(stored).unwrap(), job);
    for bad in
        [json!({ "item_id": "../x" }), json!({ "at": -1 }), json!({ "at": null, "seconds": 3 }), json!({ "x": 1 })]
    {
        let mut request = json!({ "source": "freesound", "item_id": "77", "sound": "music", "at": 1 });
        request.as_object_mut().unwrap().extend(bad.as_object().unwrap().clone());
        assert_eq!(send(request).await.0, 400, "{bad}");
    }
}

#[tokio::test]
async fn without_hearth_free_sounds_are_off_with_a_reason() {
    let (url, ..) = start(false).await;
    let client = reqwest::Client::new();
    let (status, library) = call(client.get(format!("{url}/api/sounds"))).await;
    assert_eq!((status, library["available"].as_bool()), (200, Some(false)));
    assert!(library["reason"].as_str().unwrap().contains("Settings"));
    let (status, _) = call(client.get(format!("{url}/api/sounds/search?q=rain&sound=music"))).await;
    assert_eq!(status, 409);
}

fn take(clip: Option<&str>, media: &str) -> NewTake {
    NewTake {
        project: "p1".into(),
        clip: clip.map(str::to_string),
        media_id: media.into(),
        job: None,
        provider: "hearth".into(),
        model: None,
        prompt: "p".into(),
    }
}

#[tokio::test]
async fn takes_are_paged_marked_and_used_through_a_change() {
    let (url, server, log) = start(true).await;
    server.takes.insert(take(Some("a"), "m1")).await.unwrap();
    let added = server.takes.insert(take(Some("a"), "m9")).await.unwrap();
    let client = reqwest::Client::new();
    let takes = format!("{url}/api/projects/p1/takes?clip=a");

    let (_, page) = call(client.get(format!("{takes}&limit=1"))).await;
    assert_eq!(
        (page["items"][0]["media_id"].as_str(), page["items"][0]["chosen"].as_bool()),
        (Some("m9"), Some(false))
    );
    let cursor = page["next_cursor"].as_str().unwrap();
    let (_, rest) = call(client.get(format!("{takes}&cursor={cursor}"))).await;
    assert_eq!((rest["items"][0]["chosen"].as_bool(), rest["next_cursor"].is_null()), (Some(true), true));
    let (status, _) = call(client.get(format!("{takes}&limit=0"))).await;
    assert_eq!(status, 400);

    let (status, body) = call(client.post(format!("{url}/api/projects/p1/takes/{}/use", added.id))).await;
    assert_eq!((status, body["change_id"].as_str()), (200, Some("change-1")));
    let change: Value = serde_json::from_str(&sent(&log, "/changes?summary=true").unwrap().body).unwrap();
    assert_eq!(
        change["ops"],
        json!([{ "op": "updateClip", "clipId": "a", "patch": { "mediaId": "m9", "sourceIn": 0, "sourceOut": 2.5 } }])
    );
    assert!(server.takes.take(added.id).await.unwrap().used_at.is_some());
}

/// Clip `a` shows `m1`, which is not on the first page; the take there was used before it.
#[tokio::test]
async fn one_take_is_chosen_over_all_pages() {
    let (url, server, _) = start(true).await;
    server.takes.insert(take(Some("a"), "m1")).await.unwrap();
    let used = server.takes.insert(take(Some("a"), "m9")).await.unwrap();
    server.takes.mark_used(used.id).await.unwrap();
    let client = reqwest::Client::new();
    let mut chosen = Vec::new();
    let mut at = format!("{url}/api/projects/p1/takes?clip=a&limit=1");
    loop {
        let (_, page) = call(client.get(&at)).await;
        let items = page["items"].as_array().unwrap();
        chosen.extend(items.iter().filter(|t| t["chosen"] == true).map(|t| t["media_id"].clone()));
        let Some(cursor) = page["next_cursor"].as_str() else { break };
        at = format!("{url}/api/projects/p1/takes?clip=a&limit=1&cursor={cursor}");
    }
    assert_eq!(chosen, ["m1"]);
}

#[tokio::test]
async fn another_projects_take_cannot_be_used() {
    let (url, server, log) = start(true).await;
    let added = server.takes.insert(take(Some("a"), "m9")).await.unwrap();
    let (status, body) =
        call(reqwest::Client::new().post(format!("{url}/api/projects/p2/takes/{}/use", added.id))).await;
    assert_eq!((status, body["error"]["code"].as_str()), (404, Some("not_found")));
    assert!(sent(&log, "/changes").is_none());
}

#[test]
fn the_openapi_document_lists_every_route() {
    let api = router::<Server>().into_openapi();
    let paths: Vec<&str> = api.paths.paths.keys().map(String::as_str).collect();
    assert_eq!(
        paths,
        [
            "/api/gen/models",
            "/api/projects/{pid}/gen/image",
            "/api/projects/{pid}/gen/sound",
            "/api/projects/{pid}/gen/sound/place",
            "/api/projects/{pid}/gen/video",
            "/api/projects/{pid}/sounds",
            "/api/projects/{pid}/takes",
            "/api/projects/{pid}/takes/{take}/use",
            "/api/sounds",
            "/api/sounds/preview",
            "/api/sounds/search",
        ]
    );
}
