use uuid::Uuid;

use crate::store::Store;
use crate::store::takes::NewTake;
use crate::{Error, PageRequest};

async fn used_at(store: &Store, id: Uuid, at: i64) {
    store.execute(&format!("UPDATE takes SET used_at = {at} WHERE public_id = '{id}'")).await.unwrap();
}

/// Takes `a`, `b`, `c` of clip `c1`, and one of another clip that was used last of all.
async fn three_takes(store: &Store) -> [Uuid; 3] {
    let add = |clip: &str, media: &str| {
        store.insert_take(NewTake {
            project: "p".into(),
            clip: Some(clip.into()),
            media_id: media.into(),
            job: None,
            provider: "hearth".into(),
            model: None,
            prompt: String::new(),
        })
    };
    let ids = [add("c1", "a").await.unwrap().id, add("c1", "b").await.unwrap().id, add("c1", "c").await.unwrap().id];
    let other = add("c2", "z").await.unwrap().id;
    for (id, at) in [(ids[0], 8), (ids[1], 3), (other, 9)] {
        used_at(store, id, at).await;
    }
    ids
}

pub(super) async fn the_file_on_the_timeline_is_the_chosen_take(store: Store) {
    let [_, b, c] = three_takes(&store).await;
    for (shown, take) in [("b", b), ("c", c)] {
        assert_eq!(store.take_in_use("p".into(), "c1".into(), Some(shown.into())).await.unwrap(), Some(take));
    }
}

pub(super) async fn without_a_match_the_take_used_last_is_chosen(store: Store) {
    let [a, ..] = three_takes(&store).await;
    for shown in [Some("z".to_owned()), None] {
        assert_eq!(store.take_in_use("p".into(), "c1".into(), shown).await.unwrap(), Some(a));
    }
    assert_eq!(store.take_in_use("p".into(), "gone".into(), None).await.unwrap(), None);
}

/// One file can be two takes of a clip. Databases sort a missing time differently.
pub(super) async fn of_two_takes_of_one_file_the_used_one_is_chosen(store: Store) {
    let add = || {
        store.insert_take(NewTake {
            project: "p".into(),
            clip: Some("c".into()),
            media_id: "m".into(),
            job: None,
            provider: "hearth".into(),
            model: None,
            prompt: String::new(),
        })
    };
    let (used, _unused) = (add().await.unwrap().id, add().await.unwrap().id);
    used_at(&store, used, 5).await;
    assert_eq!(store.take_in_use("p".into(), "c".into(), Some("m".into())).await.unwrap(), Some(used));
}

pub(super) async fn takes_list_per_clip_and_record_use(store: Store) {
    let (_, job) = store
        .insert_job(uuid::Uuid::new_v4(), "gen_video".into(), Some("p".into()), serde_json::Value::Null)
        .await
        .unwrap();
    let new = |clip: Option<&str>, media: &str| NewTake {
        project: "p".into(),
        clip: clip.map(str::to_owned),
        media_id: media.into(),
        job: Some(job.id),
        provider: "hearth".into(),
        model: None,
        prompt: "a boat".into(),
    };
    store.insert_take(new(Some("c1"), "m1")).await.unwrap();
    let second = store.insert_take(new(Some("c1"), "m2")).await.unwrap();
    store.insert_take(new(None, "m3")).await.unwrap();
    let page = store.list_takes("p".into(), Some("c1".into()), PageRequest::first()).await.unwrap();
    assert_eq!(page.items.iter().map(|t| t.media_id.as_str()).collect::<Vec<_>>(), ["m2", "m1"]);
    assert_eq!(page.items[0].job, Some(job.id));
    let loose = store.list_takes("p".into(), None, PageRequest::first()).await.unwrap();
    assert_eq!(loose.items.len(), 1);
    assert!(store.mark_take_used(second.id).await.unwrap().used_at.is_some());
    assert!(matches!(store.mark_take_used(Uuid::new_v4()).await, Err(Error::NotFound(_))));
}
