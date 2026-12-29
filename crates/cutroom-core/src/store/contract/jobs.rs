use uuid::Uuid;

use crate::store::Store;
use crate::store::jobs::{JOB_RETENTION_MS, Job, JobFilter, JobOutcome, JobState, UNREADABLE_RESULT};
use crate::store::takes::NewTake;
use crate::{Error, PageRequest, now_ms};

pub(super) async fn unfinished_jobs_are_one_projects_queued_and_running_ones_newest_first(store: Store) {
    let add =
        |project: &str| store.insert_job(Uuid::new_v4(), "k".into(), Some(project.into()), serde_json::Value::Null);
    let (_, queued) = add("p").await.unwrap();
    let (running_key, running) = add("p").await.unwrap();
    store.set_job_running(running_key).await.unwrap();
    for state in [JobState::Succeeded, JobState::Failed, JobState::Cancelled] {
        let (key, _) = add("p").await.unwrap();
        store.finish_job(key, JobOutcome { state, result: None, error: None }).await.unwrap();
    }
    add("q").await.unwrap();
    let of = |jobs: Vec<Job>| jobs.into_iter().map(|j| j.id).collect::<Vec<_>>();
    assert_eq!(of(store.unfinished_jobs("p".into(), 10).await.unwrap()), [running.id, queued.id]);
    assert_eq!(of(store.unfinished_jobs("p".into(), 1).await.unwrap()), [running.id]);
}

pub(super) async fn recent_jobs_of_several_kinds_are_newest_first(store: Store) {
    let mut ids = Vec::new();
    for (kind, project) in [("a", "p"), ("b", "p"), ("other", "p"), ("a", "q"), ("b", "p")] {
        let (_, job) =
            store.insert_job(Uuid::new_v4(), kind.into(), Some(project.into()), serde_json::Value::Null).await.unwrap();
        ids.push(job.id);
    }
    let of = |jobs: Vec<Job>| jobs.into_iter().map(|j| j.id).collect::<Vec<_>>();
    let all = store.recent_jobs_of_kinds(&["a", "b"], None, 10).await.unwrap();
    assert_eq!(of(all), [ids[4], ids[3], ids[1], ids[0]]);
    let in_p = store.recent_jobs_of_kinds(&["a", "b"], Some("p".into()), 2).await.unwrap();
    assert_eq!(of(in_p), [ids[4], ids[1]]);
}

pub(super) async fn jobs_page_by_keyset_and_filter_by_project(store: Store) {
    for i in 0..5 {
        let project = if i % 2 == 0 { Some("p1".to_owned()) } else { None };
        store.insert_job(Uuid::new_v4(), "k".into(), project, serde_json::json!({ "i": i })).await.unwrap();
    }
    let first = store.list_jobs(JobFilter::default(), PageRequest::new(None, Some(2)).unwrap()).await.unwrap();
    assert_eq!(first.items.len(), 2);
    let second =
        store.list_jobs(JobFilter::default(), PageRequest::new(first.next_cursor, Some(2)).unwrap()).await.unwrap();
    assert_eq!(second.items.len(), 2);
    assert!(second.items[0].created_at <= first.items[1].created_at);
    assert_ne!(second.items[0].id, first.items[1].id);
    let p1 = store.list_jobs(JobFilter { project: Some("p1".into()) }, PageRequest::first()).await.unwrap();
    assert_eq!(p1.items.len(), 3);
    assert!(p1.next_cursor.is_none());
}

/// A result that no longer parses must not pass for "succeeded with nothing".
pub(super) async fn an_unreadable_result_shows_as_a_failed_job(store: Store) {
    let (key, job) =
        store.insert_job(Uuid::new_v4(), "k".into(), Some("p".into()), serde_json::Value::Null).await.unwrap();
    let done = JobOutcome { state: JobState::Succeeded, result: Some(serde_json::json!({"file": "a"})), error: None };
    store.finish_job(key, done).await.unwrap();
    store.execute(&format!("UPDATE jobs SET result = '{{\"file\":' WHERE id = {key}")).await.unwrap();

    let (_, read) = store.job(job.id).await.unwrap();
    let listed = store.list_jobs(JobFilter::default(), PageRequest::first()).await.unwrap().items;
    for job in [&read, &listed[0]] {
        assert_eq!(job.state, JobState::Failed);
        assert_eq!(job.result, None);
        assert_eq!(job.error.as_deref(), Some(UNREADABLE_RESULT));
    }
}

pub(super) async fn a_new_job_removes_only_finished_jobs_past_retention(store: Store) {
    let add = || store.insert_job(Uuid::new_v4(), "k".into(), Some("p".into()), serde_json::Value::Null);
    let done = |key| store.finish_job(key, JobOutcome { state: JobState::Succeeded, result: None, error: None });
    let (old_key, old) = add().await.unwrap();
    done(old_key).await.unwrap();
    let (recent_key, recent) = add().await.unwrap();
    done(recent_key).await.unwrap();
    let (queued_key, queued) = add().await.unwrap();
    let take = store
        .insert_take(NewTake {
            project: "p".into(),
            clip: None,
            media_id: "m".into(),
            job: Some(old.id),
            provider: "hearth".into(),
            model: None,
            prompt: "a boat".into(),
        })
        .await
        .unwrap();
    let past = now_ms() - JOB_RETENTION_MS - 1;
    store.execute(&format!("UPDATE jobs SET updated_at = {past} WHERE id IN ({old_key}, {queued_key})")).await.unwrap();
    add().await.unwrap();
    assert!(matches!(store.job(old.id).await, Err(Error::NotFound(_))));
    assert_eq!(store.job(recent.id).await.unwrap().1.state, JobState::Succeeded);
    assert_eq!(store.job(queued.id).await.unwrap().1.state, JobState::Queued);
    assert_eq!(store.take(take.id).await.unwrap().job, None);
}

pub(super) async fn the_first_end_of_a_job_stands(store: Store) {
    let succeeded = JobOutcome { state: JobState::Succeeded, result: Some(1.into()), error: None };
    let cancelled = JobOutcome { state: JobState::Cancelled, result: None, error: None };
    for (first, second) in [(&succeeded, &cancelled), (&cancelled, &succeeded)] {
        let (key, job) = store.insert_job(Uuid::new_v4(), "k".into(), None, serde_json::Value::Null).await.unwrap();
        assert!(store.finish_job(key, first.clone()).await.unwrap().is_some());
        assert_eq!(store.finish_job(key, second.clone()).await.unwrap(), None);
        assert!(!store.set_job_running(key).await.unwrap(), "an ended job started");
        let job = store.job(job.id).await.unwrap().1;
        assert_eq!((job.state, &job.result), (first.state, &first.result));
    }
}

pub(super) async fn restart_fails_unfinished_jobs(store: Store) {
    let (key, _) = store.insert_job(Uuid::new_v4(), "k".into(), None, serde_json::Value::Null).await.unwrap();
    store.set_job_running(key).await.unwrap();
    let (done, _) = store.insert_job(Uuid::new_v4(), "k".into(), None, serde_json::Value::Null).await.unwrap();
    store
        .finish_job(done, JobOutcome { state: JobState::Succeeded, result: Some(1.into()), error: None })
        .await
        .unwrap();
    assert_eq!(store.fail_unfinished_jobs("restarted").await.unwrap(), 1);
    let page = store.list_jobs(JobFilter::default(), PageRequest::first()).await.unwrap();
    let failed = page.items.iter().find(|j| j.state == JobState::Failed).unwrap();
    assert_eq!(failed.error.as_deref(), Some("restarted"));
    assert_eq!(page.items.iter().filter(|j| j.state == JobState::Succeeded).count(), 1);
}

pub(super) async fn a_discarded_job_is_gone_and_no_other(store: Store) {
    let (_, stays) = store.insert_job(Uuid::new_v4(), "k".into(), None, serde_json::Value::Null).await.unwrap();
    let (_, goes) = store.insert_job(Uuid::new_v4(), "k".into(), None, serde_json::Value::Null).await.unwrap();
    // The second time, and for an id that never was, there is nothing to remove.
    for id in [goes.id, goes.id, Uuid::new_v4()] {
        store.discard_job(id).await.unwrap();
    }
    assert_eq!(store.list_jobs(JobFilter::default(), PageRequest::first()).await.unwrap().items, [stays]);
}

/// Takes too: both lists read their cursor the same way.
pub(super) async fn a_cursor_that_names_no_row_is_refused(store: Store) {
    for cursor in [Uuid::new_v4().to_string(), "7".to_owned()] {
        let page = PageRequest::new(Some(cursor), None).unwrap();
        let jobs = store.list_jobs(JobFilter::default(), page.clone()).await;
        assert!(matches!(jobs, Err(Error::Invalid(_))), "{jobs:?}");
        let takes = store.list_takes("p".into(), None, page).await;
        assert!(matches!(takes, Err(Error::Invalid(_))), "{takes:?}");
    }
}
