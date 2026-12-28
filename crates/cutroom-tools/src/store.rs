//! Where the tool keys are kept: a database of their own. Every SQL statement of this crate is in the module of its
//! database, now only `sqlite` (`docs/design/15_postgresql_plan.md`). Only the SHA-256 of a key is stored.
//!
//! An integer id is never given to a second key: the answers kept for a key are found by it.

mod sqlite;

use std::path::Path;

use crate::error::ToolError;

/// An answer kept for a request id: the hash of what was asked, and what was answered.
pub(crate) type Kept = ([u8; 32], String);

/// One stored key, without its hash.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct KeyRow {
    pub public_id: String,
    pub name: String,
    pub scope: String,
    pub hint: String,
    pub created_at: i64,
    pub last_used_at: Option<i64>,
}

/// What a presented key hash matched.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Match {
    pub id: i64,
    pub scope: String,
    pub last_used_at: Option<i64>,
}

/// The database the keys are in.
#[derive(Clone)]
enum Backend {
    Sqlite(sqlite::Db),
}

/// Awaits one call on the database the keys are in.
macro_rules! on_backend {
    ($store:expr, $db:ident => $call:expr) => {
        match &$store.backend {
            Backend::Sqlite($db) => $call.await,
        }
    };
}

#[derive(Clone)]
pub(crate) struct Db {
    backend: Backend,
}

impl Db {
    /// Opens (or creates) the `SQLite` file at `path`.
    pub(crate) async fn open(path: &Path) -> Result<Self, ToolError> {
        Ok(Self { backend: Backend::Sqlite(sqlite::Db::open(path).await?) })
    }

    /// Stores a key unless `max` keys exist already; `false` then.
    pub(crate) async fn insert(&self, row: KeyRow, hash: [u8; 32], max: i64) -> Result<bool, ToolError> {
        on_backend!(self, db => db.insert(row, hash, max))
    }

    /// The key with this hash.
    pub(crate) async fn find(&self, hash: [u8; 32]) -> Result<Option<Match>, ToolError> {
        on_backend!(self, db => db.find(hash))
    }

    /// Notes when a key was last used.
    pub(crate) async fn touch(&self, id: i64, at: i64) -> Result<(), ToolError> {
        on_backend!(self, db => db.touch(id, at))
    }

    /// Up to `limit` keys older than the key `after` (all from the newest when `None`). `None` for an unknown cursor.
    pub(crate) async fn page(&self, after: Option<String>, limit: i64) -> Result<Option<Vec<KeyRow>>, ToolError> {
        on_backend!(self, db => db.page(after, limit))
    }

    /// What a key was answered for this request id.
    pub(crate) async fn recall(&self, key: i64, request: String) -> Result<Option<Kept>, ToolError> {
        on_backend!(self, db => db.recall(key, request))
    }

    /// Keeps an answer, unless the key is gone, and drops those older than `forget_before`.
    pub(crate) async fn remember(
        &self,
        key: i64,
        request: String,
        kept: Kept,
        at: i64,
        forget_before: i64,
    ) -> Result<(), ToolError> {
        on_backend!(self, db => db.remember(key, request, kept, at, forget_before))
    }

    /// Removes a key and the answers kept for it; `false` when no key has that id.
    pub(crate) async fn delete(&self, public_id: String) -> Result<bool, ToolError> {
        on_backend!(self, db => db.delete(public_id))
    }

    /// Makes the database refuse to change a key, as a full disk would.
    #[cfg(test)]
    pub(crate) async fn refuse_changes(&self) {
        on_backend!(self, db => db.refuse_changes());
    }

    /// How many answers are kept, for any key.
    #[cfg(test)]
    pub(crate) async fn answers(&self) -> i64 {
        on_backend!(self, db => db.answers())
    }
}
