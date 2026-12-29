use serde_json::json;

use crate::store::Store;
use crate::store::sound_facts::{ListedMoment, MomentFilter, SoundAnalysis, SoundMoment};
use crate::{Error, Page, PageRequest};

fn analysis(project: &str, media: &str, file: &str) -> SoundAnalysis {
    SoundAnalysis {
        project: project.into(),
        media_id: media.into(),
        file_key: file.into(),
        engine_key: "e1".into(),
        facts: json!({ "n": 1 }),
    }
}

fn moment(kind: &str, start: f64, score: f64) -> SoundMoment {
    SoundMoment { kind: kind.into(), label: kind.into(), start_s: start, end_s: start + 1.0, score }
}

fn starts(page: &Page<ListedMoment>) -> Vec<f64> {
    page.items.iter().map(|m| m.moment.start_s).collect()
}

fn all() -> MomentFilter {
    MomentFilter { emotion: true, ..MomentFilter::default() }
}

pub(super) async fn moments_page_best_first_by_keyset_and_filter(store: Store) {
    let p = || "p".to_owned();
    let of_a = vec![moment("laughter", 1.0, 0.9), moment("pause", 2.0, 0.5), moment("emotion", 3.0, 0.8)];
    store.save_sound(analysis("p", "a", "fa"), of_a).await.unwrap();
    // Two equal scores: the key still tells the pages apart.
    let of_b = vec![moment("pause", 4.0, 0.5), moment("laughter", 5.0, 0.7)];
    store.save_sound(analysis("p", "b", "fb"), of_b).await.unwrap();
    store.save_sound(analysis("q", "c", "fc"), vec![moment("laughter", 6.0, 1.0)]).await.unwrap();

    let first = store.sound_moments(p(), all(), PageRequest::new(None, Some(2)).unwrap()).await.unwrap();
    assert_eq!(starts(&first), [1.0, 3.0]);
    let cursor = first.next_cursor.clone();
    let second = store.sound_moments(p(), all(), PageRequest::new(cursor, Some(2)).unwrap()).await.unwrap();
    assert_eq!(starts(&second), [5.0, 4.0]);
    let third =
        store.sound_moments(p(), all(), PageRequest::new(second.next_cursor.clone(), Some(2)).unwrap()).await.unwrap();
    assert_eq!((starts(&third), third.next_cursor), (vec![2.0], None));

    let of = |filter| store.sound_moments(p(), filter, PageRequest::first());
    let without = of(MomentFilter::default()).await.unwrap();
    assert!(without.items.iter().all(|m| m.moment.kind != "emotion"));
    let paused = of(MomentFilter { kind: Some("pause".into()), ..all() }).await.unwrap();
    assert_eq!(starts(&paused), [4.0, 2.0]);
    let one = of(MomentFilter { media_ids: vec!["b".into()], ..all() }).await.unwrap();
    assert_eq!(starts(&one), [5.0, 4.0]);
    let other = PageRequest::new(first.next_cursor, None).unwrap();
    assert!(matches!(store.sound_moments("q".into(), all(), other).await, Err(Error::Invalid(_))));
}

pub(super) async fn an_analysis_is_replaced_added_to_and_found_by_its_file(store: Store) {
    let p = || "p".to_owned();
    store.save_sound(analysis("p", "a", "fa"), vec![moment("laughter", 1.0, 0.9)]).await.unwrap();
    store.save_sound(analysis("p", "a", "fa2"), vec![moment("pause", 2.0, 0.5)]).await.unwrap();
    let more = vec![moment("sound", 3.0, 0.6)];
    assert!(store.add_sound_moments(p(), "a".into(), json!({ "n": 2 }), more).await.unwrap());
    assert!(!store.add_sound_moments(p(), "z".into(), json!({}), vec![]).await.unwrap());
    let listed = store.sound_moments(p(), all(), PageRequest::first()).await.unwrap();
    assert_eq!(starts(&listed), [3.0, 2.0]);

    let kept = store.sound_analyses(p(), &["a".into(), "z".into()]).await.unwrap();
    assert_eq!(kept.len(), 1);
    assert_eq!((kept[0].file_key.as_str(), &kept[0].facts), ("fa2", &json!({ "n": 2 })));
    assert!(store.sound_of_file("fa".into(), "e1".into()).await.unwrap().is_none(), "replaced");
    assert!(store.sound_of_file("fa2".into(), "e2".into()).await.unwrap().is_none(), "another engine");
    let (found, moments) = store.sound_of_file("fa2".into(), "e1".into()).await.unwrap().unwrap();
    assert_eq!((found.media_id.as_str(), moments.len()), ("a", 2));
    assert_eq!(store.sound_of_media(p(), "a".into()).await.unwrap(), Some((found, moments)));
    assert_eq!(store.sound_of_media("q".into(), "a".into()).await.unwrap(), None);
}

pub(super) async fn saves_of_one_item_at_once_leave_one_whole_analysis(store: Store) {
    for round in 0..5 {
        let mut saving = tokio::task::JoinSet::new();
        for n in 0..8_u8 {
            let store = store.clone();
            let moments = vec![moment("pause", f64::from(n), 0.5); 20];
            saving.spawn(async move { store.save_sound(analysis("p", "a", &format!("f{n}")), moments).await });
        }
        for saved in saving.join_all().await {
            saved.unwrap();
        }
        let (kept, moments) = store.sound_of_media("p".into(), "a".into()).await.unwrap().unwrap();
        let start: f64 = kept.file_key[1..].parse().unwrap();
        assert_eq!(moments.iter().map(|m| m.start_s).collect::<Vec<_>>(), [start; 20], "round {round}");
        let listed = store.sound_moments("p".into(), all(), PageRequest::first()).await.unwrap();
        assert_eq!(starts(&listed), [start; 20], "round {round}");
    }
}
