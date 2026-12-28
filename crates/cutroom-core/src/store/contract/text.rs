use serde_json::json;

use crate::store::Store;
use crate::store::jobs::{JobFilter, JobOutcome, JobState};
use crate::store::sound_facts::{MomentFilter, SoundAnalysis, SoundMoment};
use crate::store::suite_links::{LibraryFacts, SuiteLink};
use crate::store::takes::NewTake;
use crate::{Error, PageRequest, Result, now_ms};

fn take(media_id: &str) -> NewTake {
    NewTake {
        project: "p".into(),
        clip: None,
        media_id: media_id.into(),
        job: None,
        provider: "hea\0rth".into(),
        model: Some("m\0".into()),
        prompt: "a \0boat".into(),
    }
}

fn link(remote_id: &str) -> SuiteLink {
    SuiteLink {
        project: "p".into(),
        media_id: "m".into(),
        service: "s".into(),
        remote_id: remote_id.into(),
        op_project: None,
        created_at: 0,
    }
}

fn sound(file_key: &str) -> SoundAnalysis {
    SoundAnalysis {
        project: "p".into(),
        media_id: "m".into(),
        file_key: file_key.into(),
        engine_key: "e".into(),
        facts: json!({ "said": "a\0b" }),
    }
}

/// A caption or an engine's error can hold one: the rest of it is kept.
pub(super) async fn a_zero_character_is_left_out_of_text(store: Store) {
    let made = store.insert_take(take("m")).await.unwrap();
    assert_eq!((made.provider.as_str(), made.model.as_deref(), made.prompt.as_str()), ("hearth", Some("m"), "a boat"));

    let (key, _) = store.insert_job(uuid::Uuid::new_v4(), "k".into(), None, json!("in\0put")).await.unwrap();
    store.set_job_running(key).await.unwrap();
    store.set_job_progress(key, 0.5, Some("half\0way".into()), None).await.unwrap();
    let failed = JobOutcome { state: JobState::Failed, result: Some(json!("a\0b")), error: Some("no\0 disk".into()) };
    let job = store.finish_job(key, failed).await.unwrap().unwrap();
    assert_eq!((job.message.as_deref(), job.error.as_deref()), (Some("halfway"), Some("no disk")));
    // JSON writes it as an escape, which every database keeps.
    assert_eq!(job.result, Some(json!("a\0b")));
    store.insert_job(uuid::Uuid::new_v4(), "k".into(), None, json!(null)).await.unwrap();
    store.fail_unfinished_jobs("re\0started").await.unwrap();
    let newest = store.list_jobs(JobFilter::default(), PageRequest::first()).await.unwrap().items.remove(0);
    assert_eq!(newest.error.as_deref(), Some("restarted"));

    store.upsert_suite_links(vec![link("r")]).await.unwrap();
    let text = || Some("Ca\0ke".to_owned());
    let facts = LibraryFacts {
        file_name: text(),
        caption: text(),
        place: text(),
        taken_local: text(),
        stack_id: text(),
        ..LibraryFacts::default()
    };
    store.set_library_facts("p".into(), "s".into(), "r".into(), facts).await.unwrap();
    let kept = store.library_facts("p".into(), "s".into(), &["m".into()]).await.unwrap().remove(0).facts;
    for text in [kept.file_name, kept.caption, kept.place, kept.taken_local, kept.stack_id] {
        assert_eq!(text.as_deref(), Some("Cake"));
    }

    let moment = SoundMoment { kind: "la\0ugh".into(), label: "ha\0".into(), start_s: 0.0, end_s: 1.0, score: 0.5 };
    store.save_sound(sound("f"), vec![moment.clone()]).await.unwrap();
    store.add_sound_moments("p".into(), "m".into(), json!({}), vec![moment]).await.unwrap();
    let (_, moments) = store.sound_of_media("p".into(), "m".into()).await.unwrap().unwrap();
    let texts: Vec<_> = moments.iter().map(|m| (m.kind.as_str(), m.label.as_str())).collect();
    assert_eq!(texts, [("laugh", "ha"); 2]);
}

/// Without the character it would be another id.
pub(super) async fn an_id_with_a_zero_character_is_refused(store: Store) {
    fn refused<T: std::fmt::Debug>(what: &str, answer: &Result<T>) {
        assert!(matches!(answer, Err(Error::Invalid(_))), "{what}: {answer:?}");
    }
    let (p, m) = (|| "p".to_owned(), || "m".to_owned());
    let bad = || "m\0".to_owned();
    let ids = [bad()];
    let first = PageRequest::first;

    refused("a job", &store.insert_job(uuid::Uuid::new_v4(), "k".into(), Some(bad()), json!(null)).await);
    refused("recent jobs", &store.recent_jobs_of_kinds(&["k"], Some(bad()), 1).await);
    refused("unfinished jobs", &store.unfinished_jobs(bad(), 1).await);
    refused("jobs", &store.list_jobs(JobFilter { project: Some(bad()) }, first()).await);
    refused("a take", &store.insert_take(take("m\0")).await);
    refused("the take in use", &store.take_in_use(p(), bad(), None).await);
    refused("takes", &store.list_takes(p(), Some(bad()), first()).await);
    refused("links", &store.upsert_suite_links(vec![link("r"), link("r\0")]).await);
    assert_eq!(store.suite_links_of("s".into(), "r".into(), 1).await.unwrap().len(), 0, "half a batch");
    refused("links of an item", &store.suite_links_of("s".into(), bad(), 1).await);
    refused("facts", &store.set_library_facts(p(), "s".into(), bad(), LibraryFacts::default()).await);
    refused("facts of media", &store.library_facts(p(), "s".into(), &ids).await);
    refused("an analysis", &store.save_sound(sound("f\0"), vec![]).await);
    refused("more moments", &store.add_sound_moments(p(), bad(), json!({}), vec![]).await);
    refused("analyses", &store.sound_analyses(p(), &ids).await);
    refused("a file's analysis", &store.sound_of_file(bad(), "e".into()).await);
    refused("an item's analysis", &store.sound_of_media(p(), bad()).await);
    let filter = MomentFilter { media_ids: vec![bad()], ..MomentFilter::default() };
    refused("moments", &store.sound_moments(p(), filter, first()).await);
    refused("marks", &store.set_media_marks(p(), bad(), 1, &[]).await);
    refused("measurements", &store.set_media_measured(p(), bad(), &json!({})).await);
    refused("media facts", &store.media_facts(p(), &ids).await);
    refused("settings", &store.write_settings(vec![(bad(), json!(1))]).await);
    refused("a transcript", &store.link_transcribe_file(p(), m(), bad()).await);
    refused("a transcript's file", &store.transcribe_file(p(), bad()).await);
    refused("a transcript to forget", &store.unlink_transcribe_file(p(), bad()).await);
    // A session is found by bytes, which may hold any value.
    store.insert_session(vec![0, 1], now_ms() + 60_000).await.unwrap();
    assert!(store.session_valid(vec![0, 1]).await.unwrap());
}
