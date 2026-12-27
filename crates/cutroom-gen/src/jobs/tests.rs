use axum::{http::StatusCode, response::IntoResponse as _};

use super::*;
use crate::{
    engine::EngineConnection,
    testing::{FakeProvider, Folder, Log, MemoryTakes, engine, sent, serve},
};

struct Rig {
    deps: JobDeps<MemoryTakes>,
    provider: Arc<FakeProvider>,
    log: Log,
    folder: Folder,
}

async fn rig() -> Rig {
    let (engine, log) = engine().await;
    let provider = Arc::new(FakeProvider::default());
    let folder = Folder::new();
    let deps = JobDeps {
        provider: Arc::clone(&provider) as Arc<dyn GenerationProvider>,
        engine,
        takes: MemoryTakes::default(),
        data_dir: folder.path().to_path_buf(),
        poll: PollPolicy { interval: Duration::from_millis(1), deadline: Duration::from_secs(5), max_failures: 2 },
    };
    Rig { deps, provider, log, folder }
}

fn quiet() -> JobControl {
    JobControl { job_id: None, progress: Box::new(|_, _| {}), cancel: CancellationToken::new() }
}

fn job(video: bool, params: GenParams) -> GenJob {
    let work = if video { GenWork::Video(params) } else { GenWork::Image(params) };
    GenJob { project_id: "p1".into(), work }
}

/// [`super::run`] for a picture or video.
async fn run(job: &GenJob, deps: &JobDeps<MemoryTakes>, control: &JobControl) -> Result<GenOutput, GenError> {
    match super::run(job, deps, control).await? {
        GenResult::Visual(output) => Ok(output),
        GenResult::Sound(other) => Err(GenError::Store(format!("not a picture: {other:?}"))),
    }
}

/// The input column as 0.1.1 wrote it, and as it is written now.
#[test]
fn a_job_stored_by_an_older_version_still_loads() {
    let old = json!({ "project_id": "p1", "video": true, "params": { "prompt": "a dog", "size": null, "model": "ltx",
        "seconds": 4.0, "from_frame": { "media_id": null, "version": "v7", "time": 1.0 }, "to_frame": null,
        "enhance": false, "clip_id": null, "gap": null, "branch": null } });
    let loaded: GenJob = serde_json::from_value(old.clone()).unwrap();
    assert_eq!(loaded.kind(), "gen_video");
    let params = &serde_json::to_value(&loaded).unwrap()["params"];
    assert_eq!(params["from_frame"]["version"], "v7");
    assert_eq!((params["prompt"].as_str(), params["seconds"].as_f64()), (Some("a dog"), Some(4.0)));
    let mut picture = old;
    picture["video"] = false.into();
    assert_eq!(serde_json::from_value::<GenJob>(picture).unwrap().kind(), "gen_image");

    let sound = json!({ "sound": "music", "prompt": "a piano", "seconds": 20.0 });
    let sound = GenJob { project_id: "p1".into(), work: GenWork::Sound(serde_json::from_value(sound).unwrap()) };
    for now in [loaded, sound] {
        let stored = serde_json::to_value(&now).unwrap();
        assert!(stored.get("video").is_none(), "{stored}");
        assert_eq!(serde_json::from_value::<GenJob>(stored).unwrap(), now);
    }
}

fn asking(prompt: &str) -> GenParams {
    GenParams { prompt: prompt.into(), ..GenParams::default() }
}

fn generated(folder: &Folder) -> usize {
    std::fs::read_dir(folder.path().join("generated/p1")).map_or(0, Iterator::count)
}

fn body(log: &Log, path: &str) -> Value {
    serde_json::from_str(&sent(log, path).unwrap().body).unwrap()
}

#[tokio::test]
async fn a_picture_is_saved_and_imported_with_its_provenance() {
    let rig = rig().await;
    let output = run(&job(false, asking("a red barn!")), &rig.deps, &quiet()).await.unwrap();
    assert_eq!((output.media_id.as_str(), output.model.as_str()), ("new-media", "pic"));
    assert_eq!((output.clip_id, output.take_id, output.change_id), (None, None, None));
    let import = body(&rig.log, "/media/import");
    let path = PathBuf::from(import["path"].as_str().unwrap());
    assert_eq!(std::fs::read(&path).unwrap(), crate::testing::PNG);
    assert!(path.starts_with(rig.folder.path().join("generated/p1")));
    assert_eq!(import["name"], "Generated a red barn.png");
    assert_eq!(import["provenance"]["by"], "agent");
    assert_eq!(import["provenance"]["prompt"], "a red barn!");
}

#[tokio::test]
async fn a_gap_fill_starts_from_the_frame_before_and_is_proposed() {
    let rig = rig().await;
    let gap = Gap { track_id: "V1".into(), start: 4.0, end: 7.0 };
    let params = GenParams { gap: Some(gap), enhance: true, ..asking("the dog arrives") };
    let output = run(&job(true, params), &rig.deps, &quiet()).await.unwrap();

    // The last frame of clip a: (4 - 1/25) s is frame 99 of the head version.
    assert!(sent(&rig.log, "/versions/v7/frame?frame=99&view=monitor").is_some());
    let video = rig.provider.videos.lock().unwrap()[0].clone();
    assert_eq!((video.model.as_str(), video.prompt.as_str(), video.seconds), ("vid", "rewritten", 3.0));
    assert_eq!(video.first_frame.unwrap().content_type, "image/jpeg");
    assert!(rig.provider.rewrites.lock().unwrap()[0].contains("fills a gap"));

    let change = body(&rig.log, "/changes?summary=true");
    let clip = &change["ops"][0]["clip"];
    assert_eq!((change["ops"][0]["op"].as_str(), change["ops"][0]["trackId"].as_str()), (Some("addClip"), Some("V1")));
    // The engine read 2.5 s, shorter than the 3 s gap.
    assert_eq!((clip["timelineIn"].as_f64(), clip["sourceOut"].as_f64()), (Some(4.0), Some(2.5)));
    assert_eq!(clip["id"].as_str(), output.clip_id.as_deref());
    assert_eq!(output.change_id.as_deref(), Some("change-1"));
    assert!(output.take_id.is_some());
}

#[tokio::test]
async fn a_gap_is_filled_in_the_mix_it_was_asked_for() {
    let rig = rig().await;
    let on = |branch: &str| {
        let gap = json!({ "track_id": "V1", "start": 4.0, "end": 7.0 });
        job(true, serde_json::from_value(json!({ "prompt": "x", "gap": gap, "branch": branch })).unwrap())
    };
    run(&on("9:16"), &rig.deps, &quiet()).await.unwrap();
    assert!(sent(&rig.log, "/timeline?version=v9").is_some());
    // That mix runs at 50 fps, so the last frame before 4 s is 199.
    assert!(sent(&rig.log, "/versions/v9/frame?frame=199&view=monitor").is_some());
    assert_eq!(body(&rig.log, "/changes?summary=true")["branch"], "9:16");
    assert!(sent(&rig.log, "version=head").is_none());

    assert_eq!(run(&on("gone"), &rig.deps, &quiet()).await.unwrap_err().code(), "not_found");
}

#[tokio::test]
async fn a_gap_is_filled_from_words_by_a_model_that_takes_no_picture() {
    let rig = rig().await;
    let gap = Gap { track_id: "V1".into(), start: 4.0, end: 7.0 };
    let params = GenParams { gap: Some(gap), model: Some("words-only".into()), ..asking("x") };
    run(&job(true, params), &rig.deps, &quiet()).await.unwrap();
    assert_eq!(rig.provider.videos.lock().unwrap()[0].first_frame, None);
    assert!(sent(&rig.log, "/frame?").is_none());

    // A frame the person asked for is not dropped.
    let frame = FromFrame { media_id: None, version: None, time: 1.0 };
    let params = GenParams { from_frame: Some(frame), model: Some("words-only".into()), ..asking("x") };
    assert_eq!(run(&job(true, params), &rig.deps, &quiet()).await.unwrap_err().code(), "invalid_request");
}

#[tokio::test]
async fn a_job_can_run_on_its_own_task() {
    let rig = rig().await;
    let deps = rig.deps;
    let task = tokio::spawn(async move { run(&job(false, asking("x")), &deps, &quiet()).await });
    assert_eq!(task.await.unwrap().unwrap().media_id, "new-media");
}

#[tokio::test]
async fn a_new_take_keeps_the_clip_as_it_is() {
    let rig = rig().await;
    let params = GenParams { clip_id: Some("a".into()), seconds: Some(30.0), ..asking("again") };
    let control = JobControl { job_id: Some(Uuid::nil()), ..quiet() };
    let output = run(&job(true, params.clone()), &rig.deps, &control).await.unwrap();
    assert!(sent(&rig.log, "/changes").is_none());
    assert_eq!(rig.provider.videos.lock().unwrap()[0].seconds, 10.0);
    let takes = rig.deps.takes.of("a");
    let listed: Vec<(&str, &str)> = takes.iter().map(|t| (t.media_id.as_str(), t.provider.as_str())).collect();
    assert_eq!(listed, [("new-media", "hearth"), ("m1", "original")]);
    assert_eq!((output.take_id, takes[0].job), (Some(takes[0].id), Some(Uuid::nil())));
    // The original is recorded once.
    run(&job(true, params), &rig.deps, &quiet()).await.unwrap();
    assert_eq!(rig.deps.takes.of("a").len(), 3);
}

#[tokio::test]
async fn a_cancelled_job_imports_nothing_and_leaves_no_file() {
    let mut rig = rig().await;
    // Cancelled once the video is on disk: the file must go again and nothing reaches the project.
    let cancel = CancellationToken::new();
    let provider = Arc::new(FakeProvider { cancel_on_save: Some(cancel.clone()), ..FakeProvider::default() });
    rig.deps.provider = provider;
    let control = JobControl { cancel, ..quiet() };
    let error = run(&job(true, asking("x")), &rig.deps, &control).await.unwrap_err();
    assert_eq!(error.code(), "cancelled");
    assert!(sent(&rig.log, "/media/import").is_none());
    assert_eq!(generated(&rig.folder), 0);
}

/// An engine that gives every request `status`, or hangs up on it when `None`.
async fn engine_answering(status: Option<StatusCode>) -> HttpEngine {
    let url = if let Some(status) = status {
        serve(move |_| (status, r#"{"error":{"code":"x","message":"No."}}"#).into_response()).await.0
    } else {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        tokio::spawn(async move { while listener.accept().await.is_ok() {} });
        url
    };
    let connection = EngineConnection { base_url: url, token: "editor".into() };
    HttpEngine::new(Arc::new(move || Some(connection.clone()))).unwrap()
}

#[tokio::test]
async fn a_file_the_engine_refuses_is_removed_and_one_it_may_have_taken_is_kept() {
    let cases = [
        (Some(StatusCode::BAD_REQUEST), 0),
        // The engine may have linked the file before it failed or went quiet.
        (Some(StatusCode::INTERNAL_SERVER_ERROR), 1),
        (Some(StatusCode::CREATED), 1),
        (None, 1),
    ];
    for (status, left) in cases {
        let mut rig = rig().await;
        rig.deps.engine = engine_answering(status).await;
        let error = run(&job(false, asking("x")), &rig.deps, &quiet()).await.unwrap_err();
        assert_eq!((error.code(), generated(&rig.folder)), ("engine_failed", left), "{status:?}");
    }
}

#[tokio::test]
async fn a_missing_clip_fails_before_anything_is_generated() {
    let rig = rig().await;
    let params = GenParams { clip_id: Some("gone".into()), ..asking("x") };
    let error = run(&job(true, params), &rig.deps, &quiet()).await.unwrap_err();
    assert_eq!(error.code(), "not_found");
    assert!(rig.provider.videos.lock().unwrap().is_empty());
}

#[test]
fn validation_refuses_bad_requests() {
    let bad = [
        job(true, asking("  ")),
        job(true, GenParams { size: Some("big".into()), ..asking("x") }),
        job(true, GenParams { seconds: Some(-1.0), ..asking("x") }),
        job(false, GenParams { seconds: Some(5.0), ..asking("x") }),
        job(true, GenParams { clip_id: Some("a/../b".into()), ..asking("x") }),
        job(
            true,
            GenParams { from_frame: Some(FromFrame { media_id: None, version: None, time: -1.0 }), ..asking("x") },
        ),
        GenJob { project_id: "../p".into(), ..job(true, asking("x")) },
    ];
    for job in bad {
        assert!(job.validate().is_err(), "{job:?}");
    }
    assert!(
        job(true, GenParams { size: Some("544x960".into()), seconds: Some(4.0), ..asking("x") }).validate().is_ok()
    );
}

fn filling(model: &str) -> GenParams {
    let gap = Gap { track_id: "V1".into(), start: 4.0, end: 7.0 };
    GenParams { gap: Some(gap), model: Some(model.into()), ..asking("x") }
}

#[tokio::test]
async fn a_model_that_ends_on_a_picture_gets_the_frame_after_the_gap() {
    let rig = rig().await;
    run(&job(true, filling("bridge")), &rig.deps, &quiet()).await.unwrap();
    let request = rig.provider.videos.lock().unwrap()[0].clone();
    assert!(request.first_frame.is_some() && request.last_frame.is_some());
    // The first frame of the clip after the gap, at 25 fps.
    assert!(sent(&rig.log, "/versions/v7/frame?frame=175&view=monitor").is_some());
}

#[tokio::test]
async fn no_second_picture_goes_to_a_model_that_does_not_declare_it() {
    let rig = rig().await;
    run(&job(true, filling("vid")), &rig.deps, &quiet()).await.unwrap();
    let frame = FromFrame { media_id: Some("m2".into()), version: None, time: 0.0 };
    let first = FromFrame { media_id: Some("m1".into()), version: None, time: 3.0 };
    let params = GenParams { from_frame: Some(first), to_frame: Some(frame), model: Some("vid".into()), ..asking("x") };
    run(&job(true, params), &rig.deps, &quiet()).await.unwrap();
    assert!(rig.provider.videos.lock().unwrap().iter().all(|v| v.first_frame.is_some() && v.last_frame.is_none()));
    // Nor is it even read.
    assert!(sent(&rig.log, "frame=175").is_none() && sent(&rig.log, "/media/m2/frame").is_none());
}

#[tokio::test]
async fn a_clip_that_will_not_reach_the_next_shot_is_not_told_to_end_on_it() {
    let rig = rig().await;
    for seconds in [2.0, 6.0] {
        let params = GenParams { seconds: Some(seconds), ..filling("bridge") };
        run(&job(true, params), &rig.deps, &quiet()).await.unwrap();
    }
    assert!(rig.provider.videos.lock().unwrap().iter().all(|v| v.last_frame.is_none()));
    assert!(sent(&rig.log, "frame=175").is_none());
}

#[test]
fn a_picture_has_no_last_frame_and_its_time_is_checked() {
    let at = |time| Some(FromFrame { media_id: None, version: None, time });
    assert!(job(false, GenParams { to_frame: at(1.0), ..asking("x") }).validate().is_err());
    assert!(job(true, GenParams { to_frame: at(-1.0), ..asking("x") }).validate().is_err());
    assert!(job(true, GenParams { to_frame: at(1.0), ..asking("x") }).validate().is_ok());
}

#[tokio::test]
async fn without_a_last_frame_the_prompt_rewrite_sees_both_neighbouring_frames() {
    let rig = rig().await;
    for model in ["vid", "words-only"] {
        let params = GenParams { enhance: true, ..filling(model) };
        run(&job(true, params), &rig.deps, &quiet()).await.unwrap();
    }
    let both = vec!["The last frame of the shot before the clip:", "The first frame of the shot after it:"];
    assert_eq!(*rig.provider.shown.lock().unwrap(), [both.clone(), both]);
}

#[tokio::test]
async fn a_model_given_the_last_frame_needs_no_pictures_in_the_rewrite() {
    let rig = rig().await;
    let params = GenParams { enhance: true, ..filling("bridge") };
    run(&job(true, params), &rig.deps, &quiet()).await.unwrap();
    assert_eq!(*rig.provider.shown.lock().unwrap(), [Vec::<&str>::new()]);
}
