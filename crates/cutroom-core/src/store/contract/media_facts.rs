use serde_json::json;

use crate::store::Store;
use crate::store::media_facts::{MediaFacts, RATING_MAX};

pub(super) async fn marks_and_measurements_do_not_overwrite_each_other(store: Store) {
    let (p, m) = (|| "p".to_owned(), || "m1".to_owned());
    store.set_media_marks(p(), m(), 4, &["beach".into()]).await.unwrap();
    store.set_media_measured(p(), m(), &json!({"cuts": [2.0]})).await.unwrap();
    store.set_media_marks(p(), m(), 5, &[]).await.unwrap();
    let ids = [m(), "m2".to_owned()];
    let kept = MediaFacts { media_id: m(), rating: 5, keywords: vec![], measured: Some(json!({"cuts": [2.0]})) };
    assert_eq!(store.media_facts(p(), &ids).await.unwrap(), [kept]);
    assert_eq!(store.media_facts("q".into(), &ids).await.unwrap(), []);
    assert!(store.set_media_marks(p(), m(), RATING_MAX + 1, &[]).await.is_err());
}
