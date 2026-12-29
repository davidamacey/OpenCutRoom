use crate::store::Store;
use crate::store::suite_links::{LibraryFacts, PersonSeen, SuiteLink};

fn link_to(remote_id: &str, media: &str) -> SuiteLink {
    SuiteLink {
        project: "p".into(),
        media_id: media.into(),
        service: "openprocessor".into(),
        remote_id: remote_id.into(),
        op_project: Some("family".into()),
        created_at: 0,
    }
}

pub(super) async fn facts_are_read_back_for_the_media_asked_about(store: Store) {
    store.upsert_suite_links(vec![link_to("a1", "m1"), link_to("a2", "m2"), link_to("a3", "m3")]).await.unwrap();
    let service = || "openprocessor".to_owned();
    let facts = LibraryFacts {
        caption: Some("Cake".into()),
        people: vec![PersonSeen { name: "Ana".into(), confirmed: true }],
        favourite: true,
        analysis: Some(serde_json::json!({"state": "done"})),
        read_at: Some(5),
        ..LibraryFacts::default()
    };
    store.set_library_facts("p".into(), service(), "a1".into(), facts.clone()).await.unwrap();
    // The same item in another project keeps its own row.
    store.set_library_facts("q".into(), service(), "a2".into(), facts.clone()).await.unwrap();

    let ids = ["m1", "m2", "m9"].map(str::to_owned);
    let mut found = store.library_facts("p".into(), service(), &ids).await.unwrap();
    found.sort_by(|a, b| a.media_id.cmp(&b.media_id));
    assert_eq!(found.iter().map(|f| f.media_id.as_str()).collect::<Vec<_>>(), ["m1", "m2"]);
    assert_eq!(found[0].facts, facts);
    assert_eq!(found[1].facts, LibraryFacts::default());
}

pub(super) async fn a_batch_is_written_whole_or_not_at_all(store: Store) {
    store.refuse_links_to("bad").await;
    let batch = vec![link_to("a1", "m1"), link_to("bad", "m2")];
    assert!(store.upsert_suite_links(batch).await.is_err());
    let left = store.suite_links_of("openprocessor".into(), "a1".into(), 10).await.unwrap();
    assert_eq!(left.len(), 0, "{left:?}");
}

pub(super) async fn one_link_per_item(store: Store) {
    let link = |media: &str| link_to("a1", media);
    store.upsert_suite_links(vec![link("m1")]).await.unwrap();
    store.upsert_suite_links(vec![link("m2")]).await.unwrap();
    let all = store.suite_links_of("openprocessor".into(), "a1".into(), 10).await.unwrap();
    assert_eq!(all.iter().map(|l| l.media_id.as_str()).collect::<Vec<_>>(), ["m2"]);
    let mut other = link("m9");
    other.project = "q".into();
    store.upsert_suite_links(vec![other]).await.unwrap();
    let used = store.suite_links_of("openprocessor".into(), "a1".into(), 10).await.unwrap();
    assert_eq!(used.iter().map(|l| l.project.as_str()).collect::<Vec<_>>(), ["q", "p"]);
    assert_eq!(used[0].op_project.as_deref(), Some("family"));
    assert_eq!(store.suite_links_of("openprocessor".into(), "a1".into(), 1).await.unwrap().len(), 1);
}

pub(super) async fn the_last_of_a_repeated_link_in_a_batch_stands(store: Store) {
    store.upsert_suite_links(vec![link_to("a1", "m1"), link_to("a1", "m2")]).await.unwrap();
    let all = store.suite_links_of("openprocessor".into(), "a1".into(), 10).await.unwrap();
    assert_eq!(all.iter().map(|l| l.media_id.as_str()).collect::<Vec<_>>(), ["m2"]);
}
