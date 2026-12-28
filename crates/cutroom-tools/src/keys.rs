//! Tool keys: made here, shown once, stored hashed, with a scope.
//!
//! A key is 32 random bytes, so a plain SHA-256 is enough to store it: there is nothing to guess (slow password
//! hashes are for secrets a person chose).

use std::fmt::Write as _;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use utoipa::ToSchema;
use uuid::Uuid;

use crate::error::ToolError;
use crate::store::{Db, KeyRow};

/// What every tool key starts with, so a leaked one is recognisable.
pub const KEY_PREFIX: &str = "cutk_";
/// Most keys that may exist at once.
pub const MAX_KEYS: i64 = 50;
/// Longest key name.
const NAME_MAX: usize = 80;
/// How long a request id is remembered.
const REMEMBERED_MS: i64 = 7 * 24 * 60 * 60 * 1000;
/// Least time between two writes of "last used".
const TOUCH_MS: i64 = 60_000;

/// What a key may do.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub enum Scope {
    /// Look: projects, status, exports, links.
    #[serde(rename = "read")]
    Read,
    /// Look, and also start an edit request or a film export.
    #[serde(rename = "read+run")]
    ReadRun,
}

impl Scope {
    fn as_str(self) -> &'static str {
        match self {
            Self::Read => "read",
            Self::ReadRun => "read+run",
        }
    }

    fn parse(text: &str) -> Self {
        // The column is checked by the database; anything else gets the smaller right.
        if text == "read+run" { Self::ReadRun } else { Self::Read }
    }
}

/// A key as it is listed: never the key itself.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, ToSchema)]
pub struct ToolKey {
    /// Public id, used to revoke it.
    pub id: String,
    /// The name the owner gave it.
    pub name: String,
    /// What it may do.
    pub scope: Scope,
    /// The last four characters of the key.
    pub hint: String,
    /// When it was made (Unix milliseconds).
    pub created_at: i64,
    /// When it was last used, to the minute (Unix milliseconds).
    pub last_used_at: Option<i64>,
}

impl From<KeyRow> for ToolKey {
    fn from(row: KeyRow) -> Self {
        Self {
            id: row.public_id,
            name: row.name,
            scope: Scope::parse(&row.scope),
            hint: row.hint,
            created_at: row.created_at,
            last_used_at: row.last_used_at,
        }
    }
}

/// A new key. `key` is answered this once and cannot be read again.
#[derive(Clone, Serialize, ToSchema)]
pub struct NewToolKey {
    /// The key to paste into Open `WebUI`.
    pub key: String,
    /// How it is listed from now on.
    pub item: ToolKey,
}

impl std::fmt::Debug for NewToolKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("NewToolKey").field("item", &self.item).finish_non_exhaustive()
    }
}

/// One page of keys, newest first.
#[derive(Clone, Debug, Serialize, ToSchema)]
pub struct ToolKeyPage {
    /// The keys.
    pub items: Vec<ToolKey>,
    /// Pass back as `cursor` for the next page; `null` on the last one.
    pub next_cursor: Option<String>,
}

/// The key that signed a request.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Caller {
    pub id: i64,
    pub scope: Scope,
}

/// The keys. Cheap to clone.
#[derive(Clone)]
pub struct KeyStore {
    db: Db,
}

impl std::fmt::Debug for KeyStore {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("KeyStore").finish_non_exhaustive()
    }
}

impl KeyStore {
    /// Opens (or creates) the key database at `path`.
    ///
    /// # Errors
    /// [`ToolError::Store`] when the file cannot be opened or brought up to date.
    pub async fn open(path: &Path) -> Result<Self, ToolError> {
        Ok(Self { db: Db::open(path).await? })
    }

    /// Makes a key.
    ///
    /// # Errors
    /// [`ToolError::Invalid`] for an empty or long name, or when [`MAX_KEYS`] exist.
    pub async fn create(&self, name: &str, scope: Scope) -> Result<NewToolKey, ToolError> {
        let name = name.trim();
        if name.is_empty() || name.chars().count() > NAME_MAX || name.chars().any(char::is_control) {
            return Err(ToolError::Invalid(format!("a key name is 1 to {NAME_MAX} characters")));
        }
        let mut bytes = [0_u8; 32];
        getrandom::fill(&mut bytes).map_err(|e| ToolError::store(&e))?;
        let key = bytes.iter().fold(String::from(KEY_PREFIX), |mut key, byte| {
            let _ = write!(key, "{byte:02x}");
            key
        });
        let row = KeyRow {
            public_id: Uuid::new_v4().to_string(),
            name: name.to_owned(),
            scope: scope.as_str().to_owned(),
            hint: key[key.len() - 4..].to_owned(),
            created_at: now_ms(),
            last_used_at: None,
        };
        if !self.db.insert(row.clone(), hash(&key), MAX_KEYS).await? {
            return Err(ToolError::Invalid(format!("there are already {MAX_KEYS} keys; revoke one first")));
        }
        Ok(NewToolKey { key, item: row.into() })
    }

    /// Keys newest first; `limit` is 1 to 200, 50 when absent.
    ///
    /// # Errors
    /// [`ToolError::Invalid`] for a bad limit or an unknown cursor.
    pub async fn list(&self, cursor: Option<String>, limit: Option<u32>) -> Result<ToolKeyPage, ToolError> {
        let limit = limit.unwrap_or(50);
        if !(1..=200).contains(&limit) {
            return Err(ToolError::Invalid("limit must be 1 to 200".into()));
        }
        let cursor = cursor.filter(|c| !c.is_empty());
        let Some(mut rows) = self.db.page(cursor, i64::from(limit) + 1).await? else {
            return Err(ToolError::Invalid("unknown cursor".into()));
        };
        let more = rows.len() > limit as usize;
        rows.truncate(limit as usize);
        let next_cursor = if more { rows.last().map(|r| r.public_id.clone()) } else { None };
        Ok(ToolKeyPage { items: rows.into_iter().map(ToolKey::from).collect(), next_cursor })
    }

    /// Removes a key; it stops working at once.
    ///
    /// # Errors
    /// [`ToolError::NotFound`] for an unknown id.
    pub async fn revoke(&self, id: &str) -> Result<(), ToolError> {
        if self.db.delete(id.to_owned()).await? { Ok(()) } else { Err(ToolError::NotFound("that key".into())) }
    }

    /// The answer kept for a request id, with the hash of what was asked then.
    pub(crate) async fn recall(&self, key: i64, request: &str) -> Result<Option<([u8; 32], String)>, ToolError> {
        self.db.recall(key, request.to_owned()).await
    }

    /// Keeps an answer for [`REMEMBERED_MS`], so the same request is not started again.
    pub(crate) async fn remember(
        &self,
        key: i64,
        request: &str,
        args: [u8; 32],
        answer: String,
    ) -> Result<(), ToolError> {
        let now = now_ms();
        self.db.remember(key, request.to_owned(), args, answer, now, now - REMEMBERED_MS).await
    }

    /// Which key this is, if it is one.
    pub(crate) async fn verify(&self, key: &str) -> Result<Option<Caller>, ToolError> {
        if !well_formed(key) {
            return Ok(None);
        }
        let Some(found) = self.db.find(hash(key)).await? else { return Ok(None) };
        let now = now_ms();
        // The key is good whether or not its use can be noted (a full or locked disk).
        if found.last_used_at.is_none_or(|at| now - at >= TOUCH_MS)
            && let Err(error) = self.db.touch(found.id, now).await
        {
            tracing::warn!(%error, "could not note when a tool key was last used");
        }
        Ok(Some(Caller { id: found.id, scope: Scope::parse(&found.scope) }))
    }
}

fn well_formed(key: &str) -> bool {
    key.strip_prefix(KEY_PREFIX).is_some_and(|hex| hex.len() == 64 && hex.bytes().all(|b| b.is_ascii_hexdigit()))
}

fn hash(key: &str) -> [u8; 32] {
    Sha256::digest(key.as_bytes()).into()
}

fn now_ms() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| i64::try_from(d.as_millis()).unwrap_or(i64::MAX))
}

#[cfg(test)]
mod tests {
    use super::*;

    async fn store() -> (KeyStore, tempfile::TempDir) {
        let dir = tempfile::tempdir().unwrap();
        (KeyStore::open(&dir.path().join("keys.sqlite")).await.unwrap(), dir)
    }

    #[tokio::test]
    async fn a_key_is_shown_once_and_stored_hashed() {
        let (keys, dir) = store().await;
        let made = keys.create(" Open WebUI ", Scope::ReadRun).await.unwrap();
        assert!(well_formed(&made.key));
        assert_eq!(made.item.name, "Open WebUI");
        assert!(made.key.ends_with(&made.item.hint));
        assert!(!format!("{made:?}").contains(&made.key));
        for entry in std::fs::read_dir(dir.path()).unwrap() {
            let bytes = std::fs::read(entry.unwrap().path()).unwrap();
            let secret = &made.key.as_bytes()[KEY_PREFIX.len()..];
            assert!(!bytes.windows(secret.len()).any(|w| w == secret), "the key is in the database files");
        }
        let listed = serde_json::to_string(&keys.list(None, None).await.unwrap()).unwrap();
        assert!(!listed.contains(&made.key));
    }

    #[tokio::test]
    async fn only_the_right_key_gets_in_and_revoking_ends_it() {
        let (keys, _dir) = store().await;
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
    #[tokio::test]
    async fn a_new_key_never_gets_a_revoked_keys_answers() {
        let (keys, _dir) = store().await;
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
    }

    /// A full or read-only disk: reading works, writing does not.
    #[tokio::test]
    async fn a_key_still_works_when_its_use_cannot_be_noted() {
        let (keys, dir) = store().await;
        let made = keys.create("a", Scope::Read).await.unwrap();
        let refuse = "CREATE TRIGGER full BEFORE UPDATE ON tool_keys BEGIN SELECT RAISE(FAIL, 'disk full'); END";
        rusqlite::Connection::open(dir.path().join("keys.sqlite")).unwrap().execute_batch(refuse).unwrap();
        let caller = keys.verify(&made.key).await.unwrap().expect("the key is valid");
        assert_eq!(caller.scope, Scope::Read);
    }

    /// Other people on this computer cannot read the keys, those of an install from before this rule included.
    #[cfg(unix)]
    #[tokio::test]
    async fn the_key_database_is_the_owners_alone() {
        use std::os::unix::fs::PermissionsExt;
        let (_keys, dir) = store().await;
        let file = dir.path().join("keys.sqlite");
        let mode = |file: &Path| std::fs::metadata(file).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode(&file), 0o600);
        std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o644)).unwrap();
        let _again = KeyStore::open(&file).await.unwrap();
        assert_eq!(mode(&file), 0o600);
    }

    #[tokio::test]
    async fn keys_page_by_cursor_and_are_bounded() {
        let (keys, _dir) = store().await;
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
}
