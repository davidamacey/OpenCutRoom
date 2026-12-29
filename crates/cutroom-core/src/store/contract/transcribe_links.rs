use crate::store::Store;

pub(super) async fn one_file_per_media_item(store: Store) {
    let p = || "p".to_owned();
    let m = || "m1".to_owned();
    assert_eq!(store.transcribe_file(p(), m()).await.unwrap(), None);
    store.link_transcribe_file(p(), m(), "f1".into()).await.unwrap();
    store.link_transcribe_file(p(), m(), "f2".into()).await.unwrap();
    assert_eq!(store.transcribe_file(p(), m()).await.unwrap().as_deref(), Some("f2"));
    assert_eq!(store.transcribe_file("q".into(), m()).await.unwrap(), None);
    assert!(store.unlink_transcribe_file(p(), m()).await.unwrap());
    assert!(!store.unlink_transcribe_file(p(), m()).await.unwrap());
    assert_eq!(store.transcribe_file(p(), m()).await.unwrap(), None);
}
