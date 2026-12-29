//! The store in one `SQLite` file.
//!
//! - WAL, foreign keys on, a busy timeout.
//! - A bounded pool (`deadpool-sqlite`, <https://docs.rs/deadpool-sqlite/0.15.0>): each statement runs on Tokio's
//!   blocking pool through `interact`, so request handlers never block. A full pool answers [`Error::Busy`] after a short
//!   wait.
//! - Migrations with `rusqlite_migration` (<https://docs.rs/rusqlite_migration/2.9.0>): forward-only SQL kept in
//!   [`migrations`], tracked by `user_version`.
//! - One index per query, each with a query-plan test.

mod jobs;
mod media_facts;
mod migrations;
mod sessions;
mod settings;
mod sound_facts;
mod suite_links;
mod takes;
mod transcribe_links;

use std::path::Path;
use std::time::Duration;

use deadpool_sqlite::{Hook, HookError, Pool, PoolError, Runtime};
use rusqlite::Connection;
use uuid::Uuid;

use crate::paths::private_database;
use crate::{Error, Result};

const POOL_SIZE: usize = 8;
const POOL_WAIT: Duration = Duration::from_secs(5);
const PRAGMAS: &str = "PRAGMA journal_mode = WAL; PRAGMA synchronous = NORMAL; PRAGMA foreign_keys = ON; \
                       PRAGMA busy_timeout = 5000;";

#[cfg(feature = "postgres")]
pub(super) use migrations::migrate as upgrade;

/// The pool of one database file.
#[derive(Clone)]
pub(super) struct Db {
    pool: Pool,
    /// What a test makes go wrong.
    #[cfg(test)]
    pub(super) fault: std::sync::Arc<std::sync::Mutex<super::test_support::Fault>>,
}

impl std::fmt::Debug for Db {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Sqlite").field("status", &self.pool.status()).finish_non_exhaustive()
    }
}

impl Db {
    /// Opens (or creates) the file at `path` and brings its schema up to date.
    pub(super) async fn open(path: &Path) -> Result<Self> {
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
        let db = Self {
            pool,
            #[cfg(test)]
            fault: std::sync::Arc::default(),
        };
        db.run(migrations::migrate).await?;
        Ok(db)
    }

    /// Runs `f` with a pooled connection on the blocking pool.
    ///
    /// # Errors
    /// [`Error::Busy`] when no connection frees up in time, [`Error::Pool`] when the connection is lost, or what `f`
    /// returns.
    pub(super) async fn run<T, F>(&self, f: F) -> Result<T>
    where
        T: Send + 'static,
        F: FnOnce(&mut Connection) -> Result<T> + Send + 'static,
    {
        #[cfg(test)]
        self.fault.lock().unwrap().before()?;
        let conn = self.pool.get().await.map_err(|e| match e {
            PoolError::Timeout(_) => Error::Busy("every database connection is in use"),
            other => Error::Pool(other.to_string()),
        })?;
        let answer = conn.interact(f).await.map_err(|e| Error::Pool(e.to_string()))?;
        #[cfg(test)]
        self.fault.lock().unwrap().after()?;
        answer
    }
}

/// A public id, which `SQLite` keeps as text.
fn uuid_at(column: usize, text: &str) -> rusqlite::Result<Uuid> {
    Uuid::parse_str(text)
        .map_err(|e| rusqlite::Error::FromSqlConversionFailure(column, rusqlite::types::Type::Text, Box::new(e)))
}

/// Ids as the one JSON list `json_each` reads, so a page is one statement however long it is.
fn id_list(ids: &[String]) -> Result<String> {
    Ok(serde_json::to_string(ids)?)
}

/// Reads `EXPLAIN QUERY PLAN` for `sql` (tests use it to prove each query uses its index).
#[cfg(test)]
fn query_plan(conn: &Connection, sql: &str) -> Vec<String> {
    let mut stmt = conn.prepare(&format!("EXPLAIN QUERY PLAN {sql}")).unwrap();
    let count = stmt.parameter_count();
    let params: Vec<rusqlite::types::Value> = (0..count).map(|_| rusqlite::types::Value::Null).collect();
    stmt.query_map(rusqlite::params_from_iter(params), |r| r.get::<_, String>(3)).unwrap().map(Result::unwrap).collect()
}

/// A plain connection with the schema, for query-plan tests.
#[cfg(test)]
fn connection() -> Connection {
    let mut conn = Connection::open_in_memory().unwrap();
    migrations::migrate(&mut conn).unwrap();
    conn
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
        let db = Db::open(&path).await.unwrap();
        assert_eq!(modes(), [0o600; 3], "a new database");
        for file in &files {
            std::fs::set_permissions(file, std::fs::Permissions::from_mode(0o644)).unwrap();
        }
        let _again = Db::open(&path).await.unwrap();
        assert_eq!(modes(), [0o600; 3], "a database from before");
        drop(db);
    }
}
