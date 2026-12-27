use std::sync::Arc;

use serde_json::Value;
use tokio_util::sync::CancellationToken;

use super::*;
use crate::{
    jobs::{GenJob, GenResult, GenWork, run as run_job},
    provider::GenerationProvider,
    testing::{FakeProvider, Folder, Log, MemoryTakes, engine, sent},
};

struct Rig {
    deps: JobDeps<MemoryTakes>,
    provider: Arc<FakeProvider>,
    log: Log,
    folder: Folder,
}

impl Rig {
    async fn new(provider: FakeProvider) -> Self {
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
        Self { deps, provider, log, folder }
    }

    async fn add(&self, more: &Value, cancel: CancellationToken) -> Result<AddedSound, GenError> {
        let mut request = json!({ "source": "freesound", "item_id": "77", "sound": "sound_effect" });
        request.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
        let work = GenWork::LibrarySound(serde_json::from_value(request).unwrap());
        let control = JobControl { job_id: None, progress: Box::new(|_, _| {}), cancel };
        match run_job(&GenJob { project_id: "p1".into(), work }, &self.deps, &control).await? {
            GenResult::LibrarySound(added) => Ok(added),
            other => Err(GenError::Store(format!("not a library sound: {other:?}"))),
        }
    }

    fn body(&self, path: &str) -> Value {
        serde_json::from_str(&sent(&self.log, path).unwrap().body).unwrap()
    }

    fn files(&self) -> usize {
        std::fs::read_dir(self.folder.path().join("generated/p1")).map_or(0, Iterator::count)
    }
}

#[tokio::test]
async fn an_added_sound_is_a_proposal_and_keeps_its_licence_and_credit() {
    let rig = Rig::new(FakeProvider::default()).await;
    let more = json!({ "at": 1, "seconds": 2, "branch": "9:16" });
    let added = rig.add(&more, CancellationToken::new()).await.unwrap();
    let change = rig.body("/changes?summary=true");
    assert_eq!((&change["ops"][0]["track"]["name"], &change["branch"]), (&json!("Effects"), &json!("9:16")));
    assert_eq!(change["ops"][1]["clip"]["sourceOut"], 2.0);
    assert!(!change.to_string().contains("autoApprove"), "{change}");
    assert_eq!((added.change_id.as_deref(), added.preview), (Some("change-1"), true));
    assert_eq!(added.credit.as_deref(), Some("\"Rain\" by Ann, CC BY 4.0"));
    assert_eq!(rig.body("/media/import")["name"], "Rain ontin - Ann.mp3");
    let line = rig.body("/media/new-media/facts")["facts"].as_str().unwrap().to_owned();
    for part in ["Licence: CC-BY-4.0.", "Credit on the closing card: \"Rain\" by Ann, CC BY 4.0", "freesound.org/s/77"]
    {
        assert!(line.contains(part), "{part} is not in {line}");
    }
}

#[tokio::test]
async fn without_a_time_it_only_joins_the_media() {
    let rig = Rig::new(FakeProvider::default()).await;
    let added = rig.add(&json!({}), CancellationToken::new()).await.unwrap();
    assert_eq!((added.media_id.as_str(), added.change_id), ("new-media", None));
    assert!(sent(&rig.log, "/changes").is_none());
}

#[tokio::test]
async fn a_sound_that_needs_a_credit_and_has_none_is_refused_before_it_is_copied() {
    let rig = Rig::new(FakeProvider { uncredited: true, ..FakeProvider::default() }).await;
    let error = rig.add(&json!({ "at": 1 }), CancellationToken::new()).await.unwrap_err();
    assert_eq!(error.code(), "invalid_request");
    assert!(error.to_string().contains("asks for a credit line"), "{error}");
    assert!(sent(&rig.log, "/media/import").is_none());
    assert_eq!(rig.files(), 0);
}

#[tokio::test]
async fn cancelling_ends_the_fetch_on_the_server() {
    let rig = Rig::new(FakeProvider { sound_never_ends: true, ..FakeProvider::default() }).await;
    let cancel = CancellationToken::new();
    let stop = async {
        tokio::time::sleep(Duration::from_millis(30)).await;
        cancel.cancel();
    };
    let more = json!({});
    let (ended, ()) = tokio::join!(rig.add(&more, cancel.clone()), stop);
    assert_eq!(ended.unwrap_err().code(), "cancelled");
    assert_eq!(*rig.provider.sounds_ended.lock().unwrap(), ["import-1"]);
    assert_eq!(rig.files(), 0);
}

#[test]
fn a_credit_is_asked_for_unless_the_licence_is_known_to_need_none() {
    let licence = |id: &str| SoundLicence { id: id.into(), url: None, home_use_only: false };
    for free in ["CC0-1.0", "LicenseRef-PDM-1.0"] {
        assert_eq!(credit("Rain", None, &licence(free), "\"Rain\""), Ok(None));
    }
    for needs in ["CC-BY-4.0", "CC-BY-SA-3.0", "something new"] {
        assert!(credit("Rain", Some("Ann"), &licence(needs), "").is_err(), "{needs}");
    }
    // A credit line is never cut in the middle: a very long one is made anew from its parts.
    let long = credit(&"t".repeat(300), Some("Ann"), &licence("CC-BY-4.0"), &"x".repeat(600)).unwrap().unwrap();
    assert!(long.ends_with("\" by Ann, CC-BY-4.0") && long.len() <= CREDIT_CHARS, "{long}");
}
