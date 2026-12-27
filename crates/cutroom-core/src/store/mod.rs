//! The `SQLite` store: every SQL statement of `OpenCutRoom` lives in this module tree, except `cutroom-tools`' own
//! store (its separate key database; plan §5).
//!
//! - One file (`<data>/cutroom.sqlite`), WAL, foreign keys on, a busy timeout.
//! - A bounded pool (`deadpool-sqlite`, <https://docs.rs/deadpool-sqlite/0.15.0>): each statement runs on Tokio's blocking pool
//!   through `interact`, so request handlers never block. A full pool answers [`Error::Busy`] after a short wait.
//! - Migrations with `rusqlite_migration` (<https://docs.rs/rusqlite_migration/2.9.0>): forward-only SQL kept in
//!   [`migrations`], tracked by `user_version`.
//! - Integer keys inside; public UUIDs outside; keyset paging; one index per query, each with a query-plan test.
//!   Engine data (projects, timelines, media) is never copied here: rows refer to the engine's own ids.

pub mod jobs;
pub mod media_facts;
pub mod migrations;
pub mod sessions;
pub mod settings;
pub mod sound_facts;
pub mod suite_links;
pub mod takes;
pub mod transcribe_links;

use std::path::Path;
use std::time::Duration;

use deadpool_sqlite::{Hook, HookError, Pool, PoolError, Runtime};
use rusqlite::Connection;

use crate::paths::private_database;
use crate::{Error, Result};

const POOL_SIZE: usize = 8;
const POOL_WAIT: Duration = Duration::from_secs(5);
const PRAGMAS: &str = "PRAGMA journal_mode = WAL; PRAGMA synchronous = NORMAL; PRAGMA foreign_keys = ON; \
                       PRAGMA busy_timeout = 5000;";

/// Handle to the database. Cheap to clone.
#[derive(Clone)]
pub struct Store {
    pool: Pool,
}

impl std::fmt::Debug for Store {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Store").field("status", &self.pool.status()).finish()
    }
}

impl Store {
    /// Opens (or creates) the database at `path` and brings its schema up to date.
    ///
    /// # Errors
    /// [`Error::Io`] when the folder or file cannot be made, [`Error::Pool`] or [`Error::Migration`] when the file cannot be
    /// opened or migrated.
    pub async fn open(path: &Path) -> Result<Self> {
        private_database(path).await.map_err(|e| Error::io(path, e))?;
        let Ok(builder) = deadpool_sqlite::Config::new(path).builder(Runtime::Tokio1);
        let pool = builder
            .max_size(POOL_SIZE)
            .wait_timeout(Some(POOL_WAIT))
            .create_timeout(Some(POOL_WAIT))
            .post_create(Hook::async_fn(|conn, _| {
                Box::pin(async move {
                    conn.interact(|c| c.execute_batch(PRAGMAS))
                        .await
                        .map_err(|e| HookError::message(e.to_string()))?
                        .map_err(HookError::Backend)
                })
            }))
            .build()
            .map_err(|e| Error::Pool(e.to_string()))?;
        let store = Self { pool };
        store.run(migrations::migrate).await?;
        Ok(store)
    }

    /// Runs `f` with a pooled connection on the blocking pool.
    ///
    /// # Errors
    /// [`Error::Busy`] when no connection frees up in time, [`Error::Pool`] when the connection is lost, or what `f`
    /// returns.
    pub(crate) async fn run<T, F>(&self, f: F) -> Result<T>
    where
        T: Send + 'static,
        F: FnOnce(&mut Connection) -> Result<T> + Send + 'static,
    {
        let conn = self.pool.get().await.map_err(|e| match e {
            PoolError::Timeout(_) => Error::Busy("every database connection is in use"),
            other => Error::Pool(other.to_string()),
        })?;
        conn.interact(f).await.map_err(|e| Error::Pool(e.to_string()))?
    }
}

/// Reads `EXPLAIN QUERY PLAN` for `sql` (tests use it to prove each query uses its index).
#[cfg(test)]
pub(crate) fn query_plan(conn: &Connection, sql: &str) -> Vec<String> {
    let mut stmt = conn.prepare(&format!("EXPLAIN QUERY PLAN {sql}")).unwrap();
    let count = stmt.parameter_count();
    let params: Vec<rusqlite::types::Value> = (0..count).map(|_| rusqlite::types::Value::Null).collect();
    stmt.query_map(rusqlite::params_from_iter(params), |r| r.get::<_, String>(3)).unwrap().map(Result::unwrap).collect()
}

#[cfg(test)]
pub(crate) mod test_support {
    use super::*;

    /// A store in a fresh temp folder; keep the folder alive as long as the store.
    pub async fn store() -> (Store, tempfile::TempDir) {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(&dir.path().join("t.sqlite")).await.unwrap();
        (store, dir)
    }

    /// A plain connection with the schema, for query-plan tests.
    pub fn connection() -> Connection {
        let mut conn = Connection::open_in_memory().unwrap();
        migrations::migrate(&mut conn).unwrap();
        conn
    }
}

#[cfg(all(test, unix))]
mod tests {
    use std::os::unix::fs::PermissionsExt;

    use super::*;

    /// Other people on this computer cannot read the suite keys, those of an install from before this rule included.
    #[tokio::test]
    async fn the_database_files_are_the_owners_alone() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("cutroom.sqlite");
        let files = ["cutroom.sqlite", "cutroom.sqlite-wal", "cutroom.sqlite-shm"].map(|name| dir.path().join(name));
        let modes = || files.each_ref().map(|f| std::fs::metadata(f).unwrap().permissions().mode() & 0o777);
        let store = Store::open(&path).await.unwrap();
        assert_eq!(modes(), [0o600; 3], "a new database");
        for file in &files {
            std::fs::set_permissions(file, std::fs::Permissions::from_mode(0o644)).unwrap();
        }
        let _again = Store::open(&path).await.unwrap();
        assert_eq!(modes(), [0o600; 3], "a database from before");
        drop(store);
    }
}
