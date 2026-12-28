use crate::store::Store;

pub(super) async fn settings_are_replaced_and_cleared(store: Store) {
    store.write_settings(vec![("a".into(), 1.into()), ("b".into(), "x".into())]).await.unwrap();
    store.write_settings(vec![("a".into(), 2.into()), ("b".into(), serde_json::Value::Null)]).await.unwrap();
    let rows = store.settings_rows().await.unwrap();
    assert_eq!(rows.get("a"), Some(&serde_json::json!(2)));
    assert_eq!(rows.get("b"), Some(&serde_json::Value::Null));
}
