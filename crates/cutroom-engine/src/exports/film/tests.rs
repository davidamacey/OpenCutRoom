use super::*;
use crate::exports::fake::{Control, FakeEngine, FakeLibrary, Pace, Scratch, TALL, WIDE};
use crate::exports::{HandoffBundle, Shape};

fn inputs(dir: &Path, ingest: bool) -> FilmInputs {
    FilmInputs {
        project_id: "p1".into(),
        version: "v7".into(),
        quality: Quality::Original,
        mix: None,
        ingest,
        job_id: "0f6c9a52-7d0e-4f0a-9a57-1f2f6e4b8c11".into(),
        films_dir: dir.join("films"),
        media_roots: vec![dir.join("media")],
        configured_films_dir: None,
    }
}

fn names(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(dir)
        .expect("list")
        .map(|e| e.expect("entry").file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

#[test]
fn each_level_asks_for_scarlets_own_render() {
    let compressed = Quality::Compressed.spec("v1", "o", None);
    assert_eq!((compressed.kind, compressed.quality), ("export", "preview"));
    let high = Quality::High.spec("v1", "o", None);
    assert_eq!((high.kind, high.quality, high.export_options), ("full", "delivery", None));
    assert_eq!(
        serde_json::to_value(Quality::Original.spec("v1", "o", None)).expect("json"),
        serde_json::json!({"version": "v1", "kind": "export", "quality": "delivery",
            "exportOptions": {"bestQuality": true}, "owner": "o"})
    );
}

#[tokio::test]
async fn writes_the_film_and_its_sidecar_then_ingests() {
    let dir = Scratch::new("film-ok");
    let engine = FakeEngine::new();
    let library = FakeLibrary::new(Ok(Some("run-1".into())));
    let control = Control::default();

    let done = run_film(&engine, &library, &inputs(dir.path(), true), &control).await.expect("export");

    let stem = format!("Lake trip {}", today());
    assert_eq!(done.film, format!("{stem}.mp4"));
    assert_eq!(done.bytes, 5);
    assert_eq!(done.ingest, IngestState::Started { run_id: "run-1".into() });
    let films = dir.path().join("films");
    assert_eq!(names(&films), [format!("{stem}.json"), format!("{stem}.mp4")]);
    let sidecar: serde_json::Value =
        serde_json::from_slice(&std::fs::read(films.join(format!("{stem}.json"))).expect("read")).expect("json");
    assert_eq!(sidecar["format"], "opencutroom_film/1");
    assert_eq!(sidecar["film"], done.film);
    assert_eq!(sidecar["bytes"], 5);
    assert_eq!(sidecar["project"], serde_json::json!({"id": "p1", "name": "Lake: trip"}));
    assert_eq!(sidecar["timeline_version"], "v7");
    assert_eq!(sidecar["render"], serde_json::json!({"id": "r1", "quality": "original"}));
    assert_eq!(sidecar["sources"], serde_json::json!([{"media_id": "m1", "name": "IMG_1.MOV"}]));
    assert_eq!(engine.released(), ["r1"]);
    assert_eq!(library.films(), [films.join(&done.film)]);
    assert_eq!(control.last_progress(), 1.0);
}

#[tokio::test]
async fn a_second_export_keeps_the_first() {
    let dir = Scratch::new("film-twice");
    let engine = FakeEngine::new();
    let library = FakeLibrary::new(Ok(None));
    let control = Control::default();
    let inputs = inputs(dir.path(), true);

    let first = run_film(&engine, &library, &inputs, &control).await.expect("first");
    let second = run_film(&engine, &library, &inputs, &control).await.expect("second");

    assert_eq!(second.film, format!("Lake trip {} 2.mp4", today()));
    assert_ne!(first.film, second.film);
    assert_eq!(second.ingest, IngestState::LeftForScan);
    assert_eq!(names(&inputs.films_dir).len(), 4);
}

#[tokio::test]
async fn a_library_refusal_keeps_the_film() {
    let dir = Scratch::new("film-refused");
    let engine = FakeEngine::new();
    let library = FakeLibrary::new(Err("busy".into()));

    let done = run_film(&engine, &library, &inputs(dir.path(), true), &Control::default()).await.expect("export");

    assert_eq!(done.ingest, IngestState::Failed { message: "busy".into() });
    assert!(dir.path().join("films").join(done.film).exists());
}

#[tokio::test]
async fn a_failed_render_leaves_nothing_behind() {
    let dir = Scratch::new("film-failed");
    let engine = FakeEngine::failing("no space");
    let library = FakeLibrary::new(Ok(None));

    let error = run_film(&engine, &library, &inputs(dir.path(), true), &Control::default()).await.expect_err("fails");

    assert_eq!(error.to_string(), "the render failed: no space");
    assert_eq!(names(&dir.path().join("films")), [] as [String; 0]);
    assert_eq!(engine.released(), ["r1"]);
    assert_eq!(library.films(), [] as [std::path::PathBuf; 0]);
}

#[tokio::test]
async fn a_cancelled_job_releases_the_render() {
    let dir = Scratch::new("film-cancel");
    let engine = FakeEngine::new();
    let control = Control::default();
    control.cancel();

    let error = run_film(&engine, &FakeLibrary::new(Ok(None)), &inputs(dir.path(), false), &control)
        .await
        .expect_err("cancelled");

    assert!(matches!(error, ExportError::Cancelled));
    assert_eq!(engine.released(), ["r1"]);
    assert_eq!(names(&dir.path().join("films")), [] as [String; 0]);
}

#[tokio::test]
async fn films_never_go_among_the_originals() {
    let dir = Scratch::new("film-media");
    let engine = FakeEngine::new();
    let mut bad = inputs(dir.path(), false);
    bad.films_dir = dir.path().join("media/films");

    let error = run_film(&engine, &FakeLibrary::new(Ok(None)), &bad, &Control::default()).await.expect_err("refused");

    assert!(matches!(error, ExportError::NotConfigured(_)));
    assert!(!bad.films_dir.exists());

    bad.films_dir = dir.path().join("films/../media/films");
    let error = run_film(&engine, &FakeLibrary::new(Ok(None)), &bad, &Control::default()).await.expect_err("refused");
    assert!(matches!(error, ExportError::NotConfigured(_)));
}

#[tokio::test]
async fn the_configured_films_folder_may_sit_in_a_media_folder_but_no_other_may() {
    // The desktop default: ~/Videos/OpenCutRoom, with ~/Videos a media folder.
    let dir = Scratch::new("film-configured");
    let engine = FakeEngine::new();
    let mut desktop = inputs(dir.path(), false);
    desktop.films_dir = dir.path().join("media/OpenCutRoom");
    desktop.configured_films_dir = Some(desktop.films_dir.clone());
    run_film(&engine, &FakeLibrary::new(Ok(None)), &desktop, &Control::default()).await.expect("exported");

    let mut other = desktop.clone();
    other.films_dir = dir.path().join("media/Holiday");
    let error = run_film(&engine, &FakeLibrary::new(Ok(None)), &other, &Control::default()).await.expect_err("refused");
    assert!(matches!(error, ExportError::NotConfigured(_)));

    let mut root = desktop.clone();
    root.films_dir = dir.path().join("media");
    root.configured_films_dir = Some(root.films_dir.clone());
    let error = run_film(&engine, &FakeLibrary::new(Ok(None)), &root, &Control::default()).await.expect_err("refused");
    assert!(matches!(error, ExportError::NotConfigured(_)), "a media folder itself is never the films folder");
}

/// The fake engine, whose next wait call gets no answer.
struct Flaky {
    engine: FakeEngine,
    unanswered: std::sync::atomic::AtomicBool,
}

impl ExportEngine for Flaky {
    async fn cut(&self, project: &str, version: &str) -> Result<CutInfo, ExportError> {
        self.engine.cut(project, version).await
    }

    async fn mix_shape(&self, project: &str, mix: &str) -> Result<Shape, ExportError> {
        self.engine.mix_shape(project, mix).await
    }

    async fn export_report(&self, project: &str, id: &str, wait: Duration) -> Result<Value, ExportError> {
        self.engine.export_report(project, id, wait).await
    }

    async fn request_render(&self, project: &str, spec: &RenderSpec) -> Result<Render, ExportError> {
        self.engine.request_render(project, spec).await
    }

    async fn wait_render(&self, id: &str, wait: Duration) -> Result<Render, ExportError> {
        if self.unanswered.swap(false, std::sync::atomic::Ordering::SeqCst) {
            return Err(ExportError::Engine("the engine did not answer".into()));
        }
        self.engine.wait_render(id, wait).await
    }

    async fn release_render(&self, id: &str, owner: &str) -> Result<(), ExportError> {
        self.engine.release_render(id, owner).await
    }

    async fn download_render(&self, id: &str, dest: &Path) -> Result<(), ExportError> {
        self.engine.download_render(id, dest).await
    }

    async fn handoff(
        &self,
        project: &str,
        version: &str,
        branch: Option<&str>,
        folder: &str,
        processed_audio: bool,
    ) -> Result<HandoffBundle, ExportError> {
        self.engine.handoff(project, version, branch, folder, processed_audio).await
    }

    async fn release_handoff(&self, staging: &str) -> Result<(), ExportError> {
        self.engine.release_handoff(staging).await
    }
}

#[tokio::test]
async fn one_unanswered_poll_does_not_end_the_render() {
    let dir = Scratch::new("film-flaky");
    let engine = Flaky { engine: FakeEngine::new(), unanswered: true.into() };

    let done = run_film(&engine, &FakeLibrary::new(Ok(None)), &inputs(dir.path(), false), &Control::default())
        .await
        .expect("exported");

    assert_eq!(done.bytes, 5);
}

#[tokio::test]
async fn a_job_id_that_is_not_a_uuid_is_refused() {
    for bad in [String::new(), "../x".into(), "a_b".into(), "a.b".into(), "a".repeat(129)] {
        let dir = Scratch::new("film-job-id");
        let mut inputs = inputs(dir.path(), false);
        inputs.job_id = bad.clone();
        let refused = check(&inputs).await;
        assert!(matches!(refused, Err(ExportError::Invalid(_))), "{bad}: {refused:?}");
    }
}

#[tokio::test]
async fn parts_left_by_a_killed_export_are_swept() {
    let dir = Scratch::new("film-sweep");
    let films = dir.path().join("films");
    std::fs::create_dir_all(&films).expect("films");
    let old = std::time::SystemTime::now() - Duration::from_secs(2 * 60 * 60);
    let age = |name: &str| {
        let file = std::fs::File::create(films.join(name)).expect("create");
        file.set_modified(old).expect("age");
    };
    age(".film-dead.part");
    age("Holiday.mp4");
    age("notes.part");
    // Another export writing now.
    std::fs::write(films.join(".film-live.part"), b"x").expect("write");

    run_film(&FakeEngine::new(), &FakeLibrary::new(Ok(None)), &inputs(dir.path(), false), &Control::default())
        .await
        .expect("exported");

    let left = names(&films);
    assert!(!left.contains(&".film-dead.part".to_owned()), "{left:?}");
    for kept in [".film-live.part", "Holiday.mp4", "notes.part"] {
        assert!(left.contains(&kept.to_owned()), "{kept} is gone: {left:?}");
    }
}

/// Exports through an engine whose render reports what `pace` says, and tells how long it took.
async fn paced(name: &str, pace: Pace) -> (Result<FilmResult, ExportError>, Duration, Vec<String>) {
    let dir = Scratch::new(name);
    let engine = FakeEngine::paced(pace);
    let started = Instant::now();
    let outcome = run_film(&engine, &FakeLibrary::new(Ok(None)), &inputs(dir.path(), false), &Control::default()).await;
    assert_eq!(engine.released(), ["r1"]);
    (outcome, started.elapsed(), names(&dir.path().join("films")))
}

const MINUTE: Duration = Duration::from_secs(60);
const HOUR: Duration = Duration::from_secs(60 * 60);
const STALLED: &str = "the render made no progress for 30 minutes";

#[tokio::test(start_paused = true)]
async fn a_render_that_keeps_advancing_may_take_longer_than_six_hours() {
    let eight_hours = |t: Duration| {
        let state = if t < 8 * HOUR { RenderState::Running } else { RenderState::Done };
        (state, t.div_duration_f64(8 * HOUR))
    };
    let (outcome, took, files) = paced("film-long", eight_hours).await;

    outcome.expect("exported");
    assert!(took >= 8 * HOUR, "{took:?}");
    assert_eq!(files.len(), 2);
}

#[tokio::test(start_paused = true)]
async fn a_render_whose_progress_stands_still_is_stopped() {
    let stuck_after_an_hour = |t: Duration| (RenderState::Running, t.min(HOUR).div_duration_f64(2 * HOUR));
    let (outcome, took, files) = paced("film-stuck", stuck_after_an_hour).await;

    assert_eq!(outcome.expect_err("stopped").to_string(), STALLED);
    assert!((HOUR + 30 * MINUTE..HOUR + 31 * MINUTE).contains(&took), "{took:?}");
    assert_eq!(files, [] as [String; 0]);
}

#[tokio::test(start_paused = true)]
async fn the_silent_join_after_the_last_section_has_its_own_window() {
    // Every section drawn after an hour, then nothing until the film is written 90 minutes later.
    let joining = |t: Duration| match t {
        t if t < HOUR => (RenderState::Running, 0.9 * t.div_duration_f64(HOUR)),
        t if t < HOUR + 90 * MINUTE => (RenderState::Running, 0.97),
        _ => (RenderState::Done, 1.0),
    };
    let (outcome, took, _) = paced("film-joining", joining).await;

    outcome.expect("exported");
    assert!(took >= HOUR + 90 * MINUTE, "{took:?}");
}

#[tokio::test(start_paused = true)]
async fn a_join_that_never_ends_is_stopped() {
    let stuck = |t: Duration| (RenderState::Running, t.min(HOUR).div_duration_f64(HOUR) * 0.97);
    let (outcome, took, _) = paced("film-join-stuck", stuck).await;

    assert_eq!(outcome.expect_err("stopped").to_string(), "the render made no progress for 120 minutes");
    assert!((3 * HOUR..3 * HOUR + MINUTE).contains(&took), "{took:?}");
}

#[tokio::test(start_paused = true)]
async fn a_render_that_advances_for_ever_is_stopped_at_the_ceiling() {
    // Looked at directly: two days of wait calls would be most of a million timer ticks.
    let mut watchdog = Watchdog::new();
    let mut render = Render {
        id: "r1".into(),
        version: "v7".into(),
        state: RenderState::Running,
        progress: 0.0,
        error: None,
        settings: None,
    };
    let started = Instant::now();
    let mut stopped = None;
    while stopped.is_none() && started.elapsed() < 100 * HOUR {
        tokio::time::advance(20 * MINUTE).await;
        render.progress += 0.001;
        stopped = watchdog.look(&render).err();
    }

    let stopped = stopped.expect("stopped").to_string();
    assert_eq!(stopped, "the render did not finish within 48 hours");
    assert_eq!(started.elapsed(), 48 * HOUR);
}

#[tokio::test(start_paused = true)]
async fn waiting_in_the_engines_queue_is_not_a_stall() {
    let queued_for_six_hours = |t: Duration| match t {
        t if t < 6 * HOUR => (RenderState::Queued, 0.0),
        t if t < 7 * HOUR => (RenderState::Running, t.saturating_sub(6 * HOUR).div_duration_f64(HOUR)),
        _ => (RenderState::Done, 1.0),
    };
    let (outcome, _, _) = paced("film-queued", queued_for_six_hours).await;

    outcome.expect("exported");
}

#[tokio::test(start_paused = true)]
async fn going_back_to_the_queue_does_not_restart_the_stall_window() {
    // Ten minutes running, ten queued, over and over, never past the same point.
    let flapping = |t: Duration| {
        let running = (t.as_secs() / 600).is_multiple_of(2);
        if running { (RenderState::Running, 0.4) } else { (RenderState::Queued, 0.0) }
    };
    let (outcome, took, _) = paced("film-flapping", flapping).await;

    assert_eq!(outcome.expect_err("stopped").to_string(), STALLED);
    assert!(took < 2 * HOUR, "{took:?}");
}

fn of_mix(dir: &Path, mix: &str) -> FilmInputs {
    FilmInputs { mix: Some(mix.into()), ..inputs(dir, false) }
}

#[tokio::test]
async fn a_finished_film_carries_the_engines_report_read_before_the_render_is_released() {
    let dir = Scratch::new("film-report");
    let engine = FakeEngine::new();
    let report = json!({"state": "ready", "renderId": "r1", "matches": {"integratedLufs": false}});
    *engine.reports.lock().expect("lock") = vec![json!({"state": "measuring", "renderId": "r1"}), report.clone()];

    let done = run_film(&engine, &FakeLibrary::new(Ok(None)), &inputs(dir.path(), false), &Control::default())
        .await
        .expect("exported");

    assert_eq!(done.report, Some(report));
    assert_eq!(engine.log(), ["report", "report", "release"]);
}

#[tokio::test]
async fn a_report_the_engine_cannot_make_keeps_the_film_and_says_why() {
    let dir = Scratch::new("film-no-report");
    let engine = FakeEngine::new();
    engine.reports.lock().expect("lock").clear();

    let done = run_film(&engine, &FakeLibrary::new(Ok(None)), &inputs(dir.path(), false), &Control::default())
        .await
        .expect("exported");

    assert!(dir.path().join("films").join(&done.film).exists());
    let report = done.report.expect("a report");
    assert_eq!(report["state"], "unavailable");
    assert_eq!(report["problem"], "the engine did not do it: no report");
    assert_eq!(engine.released(), ["r1"]);
}

#[tokio::test(start_paused = true)]
async fn a_report_that_never_finishes_is_given_up_on() {
    let dir = Scratch::new("film-slow-report");
    let engine = FakeEngine::new();
    *engine.reports.lock().expect("lock") = vec![json!({"state": "measuring"})];
    let started = Instant::now();

    let done = run_film(&engine, &FakeLibrary::new(Ok(None)), &inputs(dir.path(), false), &Control::default())
        .await
        .expect("exported");

    assert_eq!(done.report.expect("a report")["state"], "measuring");
    assert!((REPORT_LIMIT..REPORT_LIMIT + MINUTE).contains(&started.elapsed()), "{:?}", started.elapsed());
}

#[tokio::test]
async fn a_mix_names_its_film_and_is_asked_of_the_engine() {
    let dir = Scratch::new("film-mix");
    let engine = FakeEngine::shaped(TALL, TALL);

    let done = run_film(&engine, &FakeLibrary::new(Ok(None)), &of_mix(dir.path(), "9:16"), &Control::default())
        .await
        .expect("exported");

    assert_eq!(done.film, format!("Lake trip - 9 16 {}.mp4", today()));
    assert_eq!(done.mix.as_deref(), Some("9:16"));
    assert_eq!(engine.render_mix().as_deref(), Some("9:16"));
}

#[tokio::test]
async fn the_main_mix_keeps_the_plain_name() {
    let dir = Scratch::new("film-main");

    let done =
        run_film(&FakeEngine::new(), &FakeLibrary::new(Ok(None)), &of_mix(dir.path(), "main"), &Control::default())
            .await
            .expect("exported");

    assert_eq!(done.film, format!("Lake trip {}.mp4", today()));
}

#[tokio::test]
async fn a_mix_drawn_in_another_shape_than_its_own_is_refused_and_leaves_nothing() {
    let dir = Scratch::new("film-wrong-shape");
    // The engine drew with another mix's settings.
    let engine = FakeEngine::shaped(WIDE, TALL);

    let error = run_film(&engine, &FakeLibrary::new(Ok(None)), &of_mix(dir.path(), "9:16"), &Control::default())
        .await
        .expect_err("refused");

    assert!(error.to_string().contains("other settings than 9:16 has"), "{error}");
    assert_eq!(engine.released(), ["r1"]);
    assert_eq!(names(&dir.path().join("films")), [] as [String; 0]);
}

/// Cancels the job when the film is reported written, and keeps what was reported.
#[derive(Default)]
struct CancelOncePublished(Control, std::sync::Mutex<Vec<String>>);

impl JobControl for CancelOncePublished {
    fn progress(&self, _: f64) {}

    fn cancelled(&self) -> bool {
        self.0.cancelled()
    }

    fn published(&self, result: &FilmResult) {
        self.1.lock().expect("lock").push(result.film.clone());
        self.0.cancel();
    }
}

#[tokio::test]
async fn a_cancel_while_the_report_is_read_keeps_the_film_and_names_it() {
    let dir = Scratch::new("film-cancel-report");
    let engine = FakeEngine::new();
    let control = CancelOncePublished::default();

    let error = run_film(&engine, &FakeLibrary::new(Ok(None)), &inputs(dir.path(), true), &control)
        .await
        .expect_err("cancelled");

    assert!(matches!(error, ExportError::Cancelled));
    let named = control.1.lock().expect("lock").clone();
    assert_eq!(named, [format!("Lake trip {}.mp4", today())]);
    assert!(dir.path().join("films").join(&named[0]).exists());
    assert_eq!(engine.released(), ["r1"]);
}

#[cfg(unix)]
#[tokio::test]
async fn a_link_into_a_media_folder_is_seen_through() {
    let dir = Scratch::new("film-link");
    std::fs::create_dir_all(dir.path().join("media/inside")).expect("media");
    std::os::unix::fs::symlink(dir.path().join("media/inside"), dir.path().join("linked")).expect("link");
    let mut bad = inputs(dir.path(), false);
    bad.films_dir = dir.path().join("linked/films");
    let error = run_film(&FakeEngine::new(), &FakeLibrary::new(Ok(None)), &bad, &Control::default())
        .await
        .expect_err("refused");
    assert!(matches!(error, ExportError::NotConfigured(_)));
}
