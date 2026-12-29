use crate::now_ms;
use crate::store::Store;

pub(super) async fn sessions_expire_and_end(store: Store) {
    store.insert_session(vec![1], now_ms() + 60_000).await.unwrap();
    store.insert_session(vec![2], now_ms() - 1).await.unwrap();
    assert!(store.session_valid(vec![1]).await.unwrap());
    assert!(!store.session_valid(vec![2]).await.unwrap());
    assert!(!store.session_valid(vec![3]).await.unwrap());
    assert_eq!(store.purge_expired_sessions().await.unwrap(), 1);
    store.delete_session(vec![1]).await.unwrap();
    assert!(!store.session_valid(vec![1]).await.unwrap());
}
