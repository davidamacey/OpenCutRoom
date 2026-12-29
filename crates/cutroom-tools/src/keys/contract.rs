//! What [`KeyStore`] answers, tested once for every database. A case gets an empty store; what only one database has
//! (its file, its query plans, its migrations) is tested beside its SQL.

use super::*;

/// Makes one test of each case for each database. A case missing here is dead code, which the lint step refuses.
macro_rules! cases {
    ($($case:ident,)+) => {
        mod sqlite {
            $(
                #[tokio::test]
                async fn $case() {
                    let dir = tempfile::tempdir().unwrap();
                    let keys = super::KeyStore::open(&dir.path().join("keys.sqlite")).await.unwrap();
                    super::$case(keys).await;
                }
            )+
        }

        #[cfg(feature = "postgres-tests")]
        mod postgres {
            $(
                #[tokio::test]
                async fn $case() {
                    let config = cutroom_core::postgres::testing::config().await.unwrap();
                    super::$case(super::KeyStore::connect(&config).await.unwrap()).await;
                }
            )+
        }
    };
}

cases! {
    a_key_is_shown_once,
    only_the_right_key_gets_in_and_revoking_ends_it,
    a_new_key_never_gets_a_revoked_keys_answers,
    an_answer_is_kept_for_its_own_key,
    a_key_still_works_when_its_use_cannot_be_noted,
    keys_page_by_cursor_and_are_bounded,
    keys_made_at_once_stay_within_the_limit,
}

async fn a_key_is_shown_once(keys: KeyStore) {
    let made = keys.create(" Open WebUI ", Scope::ReadRun).await.unwrap();
    assert!(well_formed(&made.key));
    assert_eq!(made.item.name, "Open WebUI");
    assert!(made.key.ends_with(&made.item.hint));
    assert!(!format!("{made:?}").contains(&made.key));
    let listed = serde_json::to_string(&keys.list(None, None).await.unwrap()).unwrap();
    assert!(!listed.contains(&made.key));
}

async fn only_the_right_key_gets_in_and_revoking_ends_it(keys: KeyStore) {
    let made = keys.create("a", Scope::Read).await.unwrap();
    let caller = keys.verify(&made.key).await.unwrap().unwrap();
    assert_eq!(caller.scope, Scope::Read);
    let other = format!("{KEY_PREFIX}{}", "0".repeat(64));
    assert_eq!(keys.verify(&other).await.unwrap(), None);
    assert_eq!(keys.verify("cutk_short").await.unwrap(), None);
    assert!(keys.list(None, None).await.unwrap().items[0].last_used_at.is_some());
    keys.revoke(&made.item.id).await.unwrap();
    assert_eq!(keys.verify(&made.key).await.unwrap(), None);
    assert!(matches!(keys.revoke(&made.item.id).await, Err(ToolError::NotFound(_))));
}

/// The answers are kept by the key's integer id, which must never pass to another key.
async fn a_new_key_never_gets_a_revoked_keys_answers(keys: KeyStore) {
    let old = keys.create("old", Scope::ReadRun).await.unwrap();
    let old_caller = keys.verify(&old.key).await.unwrap().unwrap();
    keys.remember(old_caller.id, "r1", [1; 32], "the old key's answer".into()).await.unwrap();
    keys.revoke(&old.item.id).await.unwrap();
    let new = keys.create("new", Scope::ReadRun).await.unwrap();
    let new_caller = keys.verify(&new.key).await.unwrap().unwrap();
    // Work the old key had started can end after another key was made.
    keys.remember(old_caller.id, "r2", [2; 32], "a late answer".into()).await.unwrap();
    for request in ["r1", "r2"] {
        assert_eq!(keys.recall(new_caller.id, request).await.unwrap(), None, "{request}");
    }
    assert_eq!(keys.db.answers().await, 0, "a deleted key's answers are kept");
}

async fn an_answer_is_kept_for_its_own_key(keys: KeyStore) {
    let mut callers = Vec::new();
    for name in ["a", "b"] {
        let made = keys.create(name, Scope::ReadRun).await.unwrap();
        callers.push(keys.verify(&made.key).await.unwrap().unwrap().id);
    }
    keys.remember(callers[0], "r", [1; 32], "first".into()).await.unwrap();
    keys.remember(callers[0], "r", [2; 32], "second".into()).await.unwrap();
    assert_eq!(keys.recall(callers[0], "r").await.unwrap(), Some(([2; 32], "second".to_owned())));
    assert_eq!(keys.recall(callers[1], "r").await.unwrap(), None);
}

/// A full or read-only disk: reading works, writing does not.
async fn a_key_still_works_when_its_use_cannot_be_noted(keys: KeyStore) {
    let made = keys.create("a", Scope::Read).await.unwrap();
    keys.db.refuse_changes().await;
    let caller = keys.verify(&made.key).await.unwrap().expect("the key is valid");
    assert_eq!(caller.scope, Scope::Read);
}

async fn keys_page_by_cursor_and_are_bounded(keys: KeyStore) {
    for n in 0..MAX_KEYS {
        keys.create(&format!("key {n}"), Scope::Read).await.unwrap();
    }
    assert!(matches!(keys.create("one more", Scope::Read).await, Err(ToolError::Invalid(_))));
    let first = keys.list(None, Some(30)).await.unwrap();
    assert_eq!(first.items.len(), 30);
    assert_eq!(first.items[0].name, "key 49");
    let rest = keys.list(first.next_cursor, Some(30)).await.unwrap();
    assert_eq!(rest.items.len(), 20);
    assert_eq!(rest.next_cursor, None);
    assert!(matches!(keys.list(Some("nope".into()), None).await, Err(ToolError::Invalid(_))));
    assert!(matches!(keys.list(None, Some(201)).await, Err(ToolError::Invalid(_))));
}

async fn keys_made_at_once_stay_within_the_limit(keys: KeyStore) {
    let near = MAX_KEYS - 5;
    for n in 0..near {
        keys.create(&format!("key {n}"), Scope::Read).await.unwrap();
    }
    let mut making = tokio::task::JoinSet::new();
    for n in 0..20 {
        let keys = keys.clone();
        making.spawn(async move { keys.create(&format!("at once {n}"), Scope::Read).await.is_ok() });
    }
    let made = making.join_all().await.into_iter().filter(|made| *made).count();
    assert_eq!(made, 5);
    assert_eq!(i64::try_from(keys.list(None, Some(200)).await.unwrap().items.len()).unwrap(), MAX_KEYS);
}
