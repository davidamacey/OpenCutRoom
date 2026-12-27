use std::sync::Arc;

use serde_json::json;
use tokio_util::sync::CancellationToken;

use super::*;
use crate::{
    jobs::{GenJob, GenParams, GenResult, GenWork, run as run_job},
    provider::{GenerationProvider, ModelKind, PollPolicy},
    testing::{FakeProvider, Folder, Log, MemoryTakes, engine, sent},
};

struct Rig {
    deps: JobDeps<MemoryTakes>,
    provider: Arc<FakeProvider>,
    log: Log,
    folder: Folder,
}

async fn rig_with(provider: FakeProvider) -> Rig {
    let (engine, log) = engine().await;
    let provider = Arc::new(provider);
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

async fn rig() -> Rig {
    rig_with(FakeProvider::default()).await
}

fn control(cancel: CancellationToken) -> JobControl {
    JobControl { job_id: None, progress: Box::new(|_, _| {}), cancel }
}

fn params(more: &Value) -> SoundParams {
    let mut all = json!({ "sound": "music", "prompt": "a calm piano", "seconds": 20 });
    for (key, value) in more.as_object().unwrap() {
        all[key] = value.clone();
    }
    serde_json::from_value(all).unwrap()
}

impl Rig {
    async fn make(&self, more: &Value) -> Result<SoundResult, GenError> {
        let job = GenJob { project_id: "p1".into(), work: GenWork::Sound(params(more)) };
        match run_job(&job, &self.deps, &control(CancellationToken::new())).await? {
            GenResult::Sound(made) => Ok(made),
            GenResult::Visual(other) => Err(GenError::Store(format!("not a sound: {other:?}"))),
        }
    }

    fn body(&self, path: &str) -> Value {
        serde_json::from_str(&sent(&self.log, path).unwrap().body).unwrap()
    }

    fn files(&self) -> usize {
        std::fs::read_dir(self.folder.path().join("generated/p1")).map_or(0, Iterator::count)
    }

    fn asked(&self) -> Vec<SoundRequest> {
        self.provider.sounds.lock().unwrap().clone()
    }
}

#[tokio::test]
async fn music_is_proposed_on_its_track_and_never_approved_by_itself() {
    let rig = rig().await;
    let made = rig.make(&json!({ "at": 5, "bpm": 120, "branch": "9:16" })).await.unwrap();
    let change = rig.body("/changes?summary=true");
    // The song on the track Music ends at 4 s, so there is room at 5.
    let op = &change["ops"][0];
    assert_eq!((op["op"].as_str(), op["trackId"].as_str()), (Some("addClip"), Some("A1")));
    assert_eq!((op["clip"]["timelineIn"].as_f64(), op["clip"]["mediaId"].as_str()), (Some(5.0), Some("new-media")));
    assert_eq!(change["branch"], "9:16");
    assert!(!change.to_string().contains("autoApprove"), "{change}");
    assert_eq!(made.change_id.as_deref(), Some("change-1"));
    assert_eq!(made.clip_id.as_deref(), op["clip"]["id"].as_str());
    assert_eq!((rig.asked()[0].bpm, rig.asked()[0].seconds), (Some(120), 20.0));
}

#[tokio::test]
async fn an_effect_goes_on_a_track_of_its_own() {
    let rig = rig().await;
    rig.make(&json!({ "sound": "sound_effect", "seconds": 2, "at": 1 })).await.unwrap();
    let change = rig.body("/changes?summary=true");
    assert_eq!(change["ops"][0]["track"]["name"], "Effects");
    // The file is 2.5 s long; 2 s were asked for.
    assert_eq!(change["ops"][1]["clip"]["sourceOut"], 2.0);
}

#[tokio::test]
async fn the_licence_model_and_revision_stay_with_the_file_and_the_result() {
    let rig = rig().await;
    let made = rig.make(&json!({})).await.unwrap();
    let import = rig.body("/media/import");
    assert_eq!(
        (import["provenance"]["model"].as_str(), import["provenance"]["prompt"].as_str()),
        (Some("plain"), Some("a calm piano"))
    );
    let line = rig.body("/media/new-media/facts")["facts"].as_str().unwrap().to_string();
    for part in ["Licence: MIT (https://example.org/licence).", "For home use only.", "plain, revision d4a0"] {
        assert!(line.contains(part), "{part} is not in {line}");
    }
    assert_eq!((made.licence.id.as_str(), made.revision.as_str(), made.items[0].seed), ("MIT", "d4a0", Some(7)));
    assert!(made.licence.home_use_only && made.change_id.is_none());
    assert!(sent(&rig.log, "/changes").is_none());
}

#[tokio::test]
async fn a_tempo_never_reaches_a_model_that_takes_none() {
    let rig = rig().await;
    let error = rig.make(&json!({ "model": "plain", "bpm": 120 })).await.unwrap_err();
    assert_eq!((error.code(), error.to_string().as_str()), ("invalid_request", "plain does not take a tempo."));
    assert_eq!(rig.asked(), []);
    // Without a named model, the one that takes a tempo gets it; without a tempo, the first in the list.
    rig.make(&json!({ "bpm": 120 })).await.unwrap();
    rig.make(&json!({})).await.unwrap();
    let used: Vec<String> = rig.asked().into_iter().map(|r| r.model).collect();
    assert_eq!(used, ["tune", "plain"]);
}

#[tokio::test]
async fn what_is_outside_a_models_limits_is_refused_with_them() {
    let rig = rig().await;
    for (more, said) in [
        (json!({ "seconds": 4 }), "plain makes 10 to 60 seconds."),
        (json!({ "model": "tune", "bpm": 10 }), "tune takes a tempo of 30 to 300."),
        (json!({ "model": "plain", "count": 3 }), "plain makes at most 2 versions at once."),
        (json!({ "model": "boom" }), "boom cannot do this."),
    ] {
        assert_eq!(rig.make(&more).await.unwrap_err().to_string(), said);
    }
    assert_eq!(rig.asked(), []);
}

#[tokio::test]
async fn cancelling_ends_the_job_on_the_server_and_leaves_no_file() {
    // While it is being made.
    let rig = rig_with(FakeProvider { sound_never_ends: true, ..FakeProvider::default() }).await;
    let cancel = CancellationToken::new();
    let job = GenJob { project_id: "p1".into(), work: GenWork::Sound(params(&json!({}))) };
    let control = control(cancel.clone());
    let stop = async {
        tokio::time::sleep(Duration::from_millis(30)).await;
        cancel.cancel();
    };
    let (ended, ()) = tokio::join!(run_job(&job, &rig.deps, &control), stop);
    assert_eq!(ended.unwrap_err().code(), "cancelled");
    assert_eq!(*rig.provider.sounds_ended.lock().unwrap(), ["sound-1"]);
    assert_eq!(rig.files(), 0);
}

#[tokio::test]
async fn cancelling_after_the_download_imports_nothing_and_leaves_no_file() {
    let cancel = CancellationToken::new();
    let rig = rig_with(FakeProvider { cancel_on_save: Some(cancel.clone()), ..FakeProvider::default() }).await;
    let job = GenJob { project_id: "p1".into(), work: GenWork::Sound(params(&json!({}))) };
    let error = run_job(&job, &rig.deps, &control(cancel)).await.unwrap_err();
    assert_eq!((error.code(), rig.files()), ("cancelled", 0));
    assert!(sent(&rig.log, "/media/import").is_none());
}

#[tokio::test]
async fn without_the_sound_service_pictures_work_and_sound_says_why_it_is_off() {
    let absent = rig_with(FakeProvider { without_sound: true, ..FakeProvider::default() }).await;
    let picture = GenJob {
        project_id: "p1".into(),
        work: GenWork::Image(GenParams { prompt: "a barn".into(), ..GenParams::default() }),
    };
    run_job(&picture, &absent.deps, &control(CancellationToken::new())).await.unwrap();
    let error = absent.make(&json!({})).await.unwrap_err();
    assert_eq!(error.code(), "model_unavailable");
    assert!(error.to_string().contains("OpenSoundRoom"), "{error}");

    let mut catalog = absent.deps.provider.catalog().await.unwrap();
    let mut down = catalog.models[0].clone();
    down.kind = ModelKind::Sound;
    down.capabilities = vec![Capability::Music];
    down.available = false;
    down.reason = Some("its status feed is not reachable".into());
    catalog.models.push(down);
    let error = choose(&catalog, &params(&json!({})), Length::Asked(20.0)).unwrap_err();
    assert_eq!(error.to_string(), "Hearth's pic is not available: its status feed is not reachable.");
}

#[tokio::test]
async fn a_gap_of_an_audio_track_is_filled_and_no_other() {
    let rig = rig().await;
    let gap = |track: &str, start: f64, end: f64| json!({ "seconds": null, "gap": { "track_id": track, "start": start, "end": end } });
    rig.make(&gap("A1", 4.0, 6.0)).await.unwrap();
    // The model makes no less than 10 s; the clip is cut to the gap.
    assert_eq!(rig.asked()[0].seconds, 10.0);
    let clip = rig.body("/changes?summary=true")["ops"][0]["clip"].clone();
    assert_eq!((clip["timelineIn"].as_f64(), clip["sourceOut"].as_f64()), (Some(4.0), Some(2.0)));
    for wrong in [gap("V1", 4.0, 7.0), gap("A1", 3.0, 6.0)] {
        assert_eq!(rig.make(&wrong).await.unwrap_err().code(), "invalid_request");
    }
    assert_eq!(rig.asked().len(), 1);
}

#[tokio::test]
async fn a_sound_clip_gets_its_versions_as_takes_and_stays_as_it_is() {
    let rig = rig().await;
    let made = rig.make(&json!({ "seconds": null, "clip_id": "song", "count": 2 })).await.unwrap();
    assert_eq!(made.items.len(), 2);
    assert!(made.items.iter().all(|item| item.take_id.is_some()));
    assert!(sent(&rig.log, "/changes").is_none());
    let takes = rig.deps.takes.of("song");
    let providers: Vec<&str> = takes.iter().map(|t| t.provider.as_str()).collect();
    assert_eq!(providers, ["hearth", "hearth", "original"]);
    let error = rig.make(&json!({ "seconds": null, "clip_id": "a" })).await.unwrap_err();
    assert_eq!(error.code(), "not_found", "a picture clip has no sound take");
}

#[test]
fn a_request_that_cannot_be_right_is_refused_before_it_is_queued() {
    let gap = json!({ "track_id": "A1", "start": 1, "end": 2 });
    for bad in [
        json!({ "prompt": " " }),
        json!({ "prompt": "x".repeat(2001) }),
        json!({ "seconds": null }),
        json!({ "seconds": -1 }),
        json!({ "sound": "sound_effect", "bpm": 120 }),
        json!({ "sound": "sound_effect", "lyrics": "la" }),
        json!({ "key": "H major" }),
        json!({ "key": "C" }),
        json!({ "count": 5 }),
        json!({ "count": 0 }),
        json!({ "count": 2, "at": 1 }),
        json!({ "at": -1 }),
        json!({ "at": 1, "gap": gap }),
        json!({ "clip_id": "../x" }),
        json!({ "branch": "" }),
    ] {
        assert!(params(&bad).validate().is_err(), "{bad}");
    }
    for fine in [
        json!({ "key": "F# minor", "bpm": 90, "lyrics": "la la", "seed": 1 }),
        json!({ "key": "Bb major", "count": 4 }),
        json!({ "seconds": null, "gap": gap }),
        json!({ "sound": "sound_effect", "seed": 1, "at": 0 }),
    ] {
        assert!(params(&fine).validate().is_ok(), "{fine}");
    }
    // A misspelt or unknown value is not dropped in silence.
    let typo = json!({ "sound": "music", "prompt": "x", "seconds": 20, "tempo": 120 });
    assert!(serde_json::from_value::<SoundParams>(typo).is_err());
}
