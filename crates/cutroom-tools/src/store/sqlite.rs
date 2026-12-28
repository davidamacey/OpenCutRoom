//! `tool_keys` and `tool_requests` in their own small `SQLite` file (`<data>/tool_keys.sqlite`).
//!
//! Pool: `deadpool-sqlite` (<https://docs.rs/deadpool-sqlite/0.15.0>); migrations: `rusqlite_migration`
//! (<https://docs.rs/rusqlite_migration/2.9.0>).

use std::path::Path;
use std::time::Duration;

use cutroom_core::paths::private_database;
use deadpool_sqlite::{Pool, PoolError, Runtime};
use rusqlite::{Connection, OptionalExtension, Row, params};
use rusqlite_migration::{M, Migrations};

use super::{Kept, KeyRow, Match};
use crate::error::ToolError;

/// How long a request waits for a connection.
const POOL_WAIT: Duration = Duration::from_secs(5);

const MIGRATIONS: &[M<'static>] = &[
    M::up(
        "CREATE TABLE tool_keys (
         id           INTEGER PRIMARY KEY,
         public_id    TEXT    NOT NULL UNIQUE,
         name         TEXT    NOT NULL,
         scope        TEXT    NOT NULL CHECK (scope IN ('read', 'read+run')),
         key_hash     BLOB    NOT NULL UNIQUE,
         hint         TEXT    NOT NULL,
         created_at   INTEGER NOT NULL,
         last_used_at INTEGER
     ) STRICT;",
    ),
    M::up(
        "CREATE TABLE tool_requests (
             id         INTEGER PRIMARY KEY,
             key_id     INTEGER NOT NULL,
             request_id TEXT    NOT NULL,
             args_hash  BLOB    NOT NULL,
             answer     TEXT    NOT NULL,
             created_at INTEGER NOT NULL,
             UNIQUE (key_id, request_id)
         ) STRICT;
         CREATE INDEX tool_requests_age ON tool_requests (created_at);",
    ),
    // Without AUTOINCREMENT, SQLite gives the id of the newest key, once it is deleted, to the next one
    // (<https://www.sqlite.org/autoinc.html>). The copy keeps every id and counts on from the highest.
    M::up(
        "DELETE FROM tool_requests WHERE key_id NOT IN (SELECT id FROM tool_keys);
         CREATE TABLE tool_keys_new (
             id           INTEGER PRIMARY KEY AUTOINCREMENT,
             public_id    TEXT    NOT NULL UNIQUE,
             name         TEXT    NOT NULL,
             scope        TEXT    NOT NULL CHECK (scope IN ('read', 'read+run')),
             key_hash     BLOB    NOT NULL UNIQUE,
             hint         TEXT    NOT NULL,
             created_at   INTEGER NOT NULL,
             last_used_at INTEGER
         ) STRICT;
         INSERT INTO tool_keys_new (id, public_id, name, scope, key_hash, hint, created_at, last_used_at)
             SELECT id, public_id, name, scope, key_hash, hint, created_at, last_used_at FROM tool_keys;
         DROP TABLE tool_keys;
         ALTER TABLE tool_keys_new RENAME TO tool_keys;",
    ),
];

// Each query names the index its plan test checks.
/// Unique index on `key_hash`.
const FIND: &str = "SELECT id, scope, last_used_at FROM tool_keys WHERE key_hash = ?1";
/// Integer primary key.
const TOUCH: &str = "UPDATE tool_keys SET last_used_at = ?2 WHERE id = ?1";
/// Unique index on `public_id`.
const KEY_OF: &str = "SELECT id FROM tool_keys WHERE public_id = ?1";
/// Integer primary key, newest first (keyset).
const PAGE: &str = "SELECT public_id, name, scope, hint, created_at, last_used_at FROM tool_keys \
                    WHERE id < ?1 ORDER BY id DESC LIMIT ?2";
/// Unique index on `public_id`.
const DELETE: &str = "DELETE FROM tool_keys WHERE public_id = ?1 RETURNING id";
/// Unique index on `(key_id, request_id)`, by its first column.
const DELETE_ANSWERS: &str = "DELETE FROM tool_requests WHERE key_id = ?1";
/// Reads the whole table, which this statement itself keeps at or under `?7` rows.
const INSERT: &str = "INSERT INTO tool_keys (public_id, name, scope, key_hash, hint, created_at) \
                      SELECT ?1, ?2, ?3, ?4, ?5, ?6 WHERE (SELECT COUNT(*) FROM tool_keys) < ?7";

/// Unique index on `(key_id, request_id)`.
const RECALL: &str = "SELECT args_hash, answer FROM tool_requests WHERE key_id = ?1 AND request_id = ?2";
/// Unique index on `(key_id, request_id)`, and the key's integer primary key.
const REMEMBER: &str = "INSERT OR REPLACE INTO tool_requests (key_id, request_id, args_hash, answer, created_at) \
                        SELECT id, ?2, ?3, ?4, ?5 FROM tool_keys WHERE id = ?1";
/// Index `tool_requests_age`.
const FORGET: &str = "DELETE FROM tool_requests WHERE created_at < ?1";

/// Brings the schema up to date.
pub(super) fn upgrade(conn: &mut Connection) -> cutroom_core::Result<()> {
    Ok(Migrations::from_slice(MIGRATIONS).to_latest(conn)?)
}

#[derive(Clone)]
pub(super) struct Db {
    pool: Pool,
}

impl Db {
    pub(super) async fn open(path: &Path) -> Result<Self, ToolError> {
        private_database(path).await.map_err(|e| ToolError::store(&e))?;
        let Ok(builder) = deadpool_sqlite::Config::new(path).builder(Runtime::Tokio1);
        let pool = builder.max_size(2).wait_timeout(Some(POOL_WAIT)).build().map_err(|e| ToolError::store(&e))?;
        let db = Self { pool };
        db.run(|c| {
            c.execute_batch("PRAGMA journal_mode = WAL; PRAGMA busy_timeout = 5000;")?;
            upgrade(c).map_err(|e| ToolError::store(&e))
        })
        .await?;
        Ok(db)
    }

    async fn run<T, F>(&self, f: F) -> Result<T, ToolError>
    where
        T: Send + 'static,
        F: FnOnce(&mut Connection) -> Result<T, ToolError> + Send + 'static,
    {
        let conn = self.pool.get().await.map_err(|e| match e {
            PoolError::Timeout(_) => ToolError::Busy,
            other => ToolError::store(&other),
        })?;
        conn.interact(f).await.map_err(|e| ToolError::store(&e))?
    }

    pub(super) async fn insert(&self, row: KeyRow, hash: [u8; 32], max: i64) -> Result<bool, ToolError> {
        self.run(move |c| {
            let KeyRow { public_id, name, scope, hint, created_at, .. } = row;
            let n = c.execute(INSERT, params![public_id, name, scope, hash, hint, created_at, max])?;
            Ok(n == 1)
        })
        .await
    }

    pub(super) async fn find(&self, hash: [u8; 32]) -> Result<Option<Match>, ToolError> {
        self.run(move |c| {
            let row = c
                .prepare_cached(FIND)?
                .query_row([hash], |r| Ok(Match { id: r.get(0)?, scope: r.get(1)?, last_used_at: r.get(2)? }));
            Ok(row.optional()?)
        })
        .await
    }

    pub(super) async fn touch(&self, id: i64, at: i64) -> Result<(), ToolError> {
        self.run(move |c| {
            c.execute(TOUCH, params![id, at])?;
            Ok(())
        })
        .await
    }

    pub(super) async fn page(&self, after: Option<String>, limit: i64) -> Result<Option<Vec<KeyRow>>, ToolError> {
        self.run(move |c| {
            let before = match after {
                None => i64::MAX,
                Some(public_id) => match c.query_row(KEY_OF, [public_id], |r| r.get(0)).optional()? {
                    Some(id) => id,
                    None => return Ok(None),
                },
            };
            let mut stmt = c.prepare_cached(PAGE)?;
            let rows = stmt.query_map(params![before, limit], key_row)?.collect::<Result<Vec<_>, _>>()?;
            Ok(Some(rows))
        })
        .await
    }

    pub(super) async fn recall(&self, key: i64, request: String) -> Result<Option<Kept>, ToolError> {
        self.run(move |c| {
            let row = c.prepare_cached(RECALL)?.query_row(params![key, request], |r| Ok((r.get(0)?, r.get(1)?)));
            Ok(row.optional()?)
        })
        .await
    }

    pub(super) async fn remember(
        &self,
        key: i64,
        request: String,
        (args, answer): Kept,
        at: i64,
        forget_before: i64,
    ) -> Result<(), ToolError> {
        self.run(move |c| {
            c.execute(FORGET, [forget_before])?;
            c.execute(REMEMBER, params![key, request, args, answer, at])?;
            Ok(())
        })
        .await
    }

    pub(super) async fn delete(&self, public_id: String) -> Result<bool, ToolError> {
        self.run(move |c| {
            let tx = c.transaction()?;
            let id: Option<i64> = tx.query_row(DELETE, [public_id], |r| r.get(0)).optional()?;
            if let Some(id) = id {
                tx.execute(DELETE_ANSWERS, [id])?;
            }
            tx.commit()?;
            Ok(id.is_some())
        })
        .await
    }

    #[cfg(test)]
    pub(super) async fn refuse_changes(&self) {
        let refuse = "CREATE TRIGGER full BEFORE UPDATE ON tool_keys BEGIN SELECT RAISE(FAIL, 'disk full'); END";
        self.run(move |c| Ok(c.execute_batch(refuse)?)).await.unwrap();
    }

    #[cfg(test)]
    pub(super) async fn answers(&self) -> i64 {
        self.run(|c| Ok(c.query_row("SELECT count(*) FROM tool_requests", [], |r| r.get(0))?)).await.unwrap()
    }
}

fn key_row(r: &Row<'_>) -> rusqlite::Result<KeyRow> {
    Ok(KeyRow {
        public_id: r.get(0)?,
        name: r.get(1)?,
        scope: r.get(2)?,
        hint: r.get(3)?,
        created_at: r.get(4)?,
        last_used_at: r.get(5)?,
    })
}

/// Every column but the keys', with whether it may be empty, to compare with the other database.
#[cfg(all(test, feature = "postgres-tests"))]
pub(super) fn columns() -> Result<Vec<(String, bool)>, ToolError> {
    let mut conn = Connection::open_in_memory()?;
    Migrations::from_slice(MIGRATIONS).to_latest(&mut conn).map_err(|e| ToolError::store(&e))?;
    let columns = "SELECT m.name || '.' || c.name, NOT c.\"notnull\" FROM sqlite_master m, pragma_table_info(m.name) c \
                   WHERE m.type = 'table' AND m.name NOT LIKE 'sqlite_%' AND c.name <> 'id' ORDER BY 1";
    let mut statement = conn.prepare(columns)?;
    let found = statement.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<Result<_, _>>()?;
    Ok(found)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plan(sql: &str) -> String {
        let mut conn = Connection::open_in_memory().unwrap();
        Migrations::from_slice(MIGRATIONS).to_latest(&mut conn).unwrap();
        let mut stmt = conn.prepare(&format!("EXPLAIN QUERY PLAN {sql}")).unwrap();
        let nulls = vec![rusqlite::types::Value::Null; stmt.parameter_count()];
        let lines = stmt.query_map(rusqlite::params_from_iter(nulls), |r| r.get::<_, String>(3)).unwrap();
        lines.map(Result::unwrap).collect::<Vec<_>>().join("; ")
    }

    #[test]
    fn every_lookup_uses_an_index() {
        for (sql, index) in [
            (FIND, "sqlite_autoindex_tool_keys_2"),
            (TOUCH, "INTEGER PRIMARY KEY"),
            (KEY_OF, "sqlite_autoindex_tool_keys_1"),
            (PAGE, "INTEGER PRIMARY KEY"),
            (DELETE, "sqlite_autoindex_tool_keys_1"),
            (DELETE_ANSWERS, "sqlite_autoindex_tool_requests_1"),
            (REMEMBER, "INTEGER PRIMARY KEY"),
            (RECALL, "sqlite_autoindex_tool_requests_1"),
            (FORGET, "tool_requests_age"),
        ] {
            let plan = plan(sql);
            assert!(plan.contains(index), "{sql}: {plan}");
            assert!(!plan.contains("TEMP B-TREE"), "{sql} sorts: {plan}");
        }
        // The insert counts the keys it bounds: from an index, never the rows themselves.
        let plan = plan(INSERT);
        assert!(plan.contains("SCAN tool_keys USING COVERING INDEX"), "{plan}");
    }
    #[tokio::test]
    async fn a_key_is_not_in_the_database_files() {
        let dir = tempfile::tempdir().unwrap();
        let keys = crate::keys::KeyStore::open(&dir.path().join("keys.sqlite")).await.unwrap();
        let made = keys.create("a", crate::keys::Scope::Read).await.unwrap();
        let secret = &made.key.as_bytes()[made.key.len() - 64..];
        let files: Vec<_> =
            std::fs::read_dir(dir.path()).unwrap().map(|e| std::fs::read(e.unwrap().path()).unwrap()).collect();
        let holds = |text: &[u8]| files.iter().any(|f| f.windows(text.len()).any(|w| w == text));
        assert!(holds(made.item.id.as_bytes()), "the row was not found, so this looked in the wrong place");
        assert!(!holds(secret), "the key is in the database files");
    }

    /// Keys made before ids stopped being reused keep working, and answers of keys long deleted go.
    #[test]
    fn the_upgrade_keeps_keys_and_counts_on_from_the_highest_id() {
        let mut conn = Connection::open_in_memory().unwrap();
        let migrations = Migrations::from_slice(MIGRATIONS);
        migrations.to_version(&mut conn, 2).unwrap();
        conn.execute_batch(
            "INSERT INTO tool_keys (id, public_id, name, scope, key_hash, hint, created_at, last_used_at)
                 VALUES (3, 'a', 'one', 'read', x'01', 'h', 5, 6), (7, 'b', 'two', 'read+run', x'02', 'i', 8, NULL);
             INSERT INTO tool_requests (key_id, request_id, args_hash, answer, created_at)
                 VALUES (7, 'r', x'03', 'kept', 1), (8, 'r', x'03', 'of a deleted key', 1);",
        )
        .unwrap();
        migrations.to_latest(&mut conn).unwrap();
        let text = |sql: &str| conn.query_row(sql, [], |r| r.get::<_, String>(0)).unwrap();
        let keys = "SELECT group_concat(concat_ws(' ', id, public_id, name, scope, hex(key_hash), hint, created_at, \
                    last_used_at), '; ' ORDER BY id) FROM tool_keys";
        assert_eq!(text(keys), "3 a one read 01 h 5 6; 7 b two read+run 02 i 8");
        assert_eq!(text("SELECT group_concat(answer) FROM tool_requests"), "kept");
        conn.execute("DELETE FROM tool_keys WHERE id = 7", []).unwrap();
        conn.execute(INSERT, params!["c", "three", "read", [4_u8; 32], "j", 9, 50]).unwrap();
        assert_eq!(text("SELECT CAST(max(id) AS TEXT) FROM tool_keys"), "8");
    }
}

#[cfg(all(test, unix))]
mod file_tests {
    use std::os::unix::fs::PermissionsExt;

    use super::*;

    /// Other people on this computer cannot read the keys, those of an install from before this rule included.
    #[tokio::test]
    async fn the_key_database_is_the_owners_alone() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("keys.sqlite");
        let mode = |file: &Path| std::fs::metadata(file).unwrap().permissions().mode() & 0o777;
        let _db = Db::open(&file).await.unwrap();
        assert_eq!(mode(&file), 0o600);
        std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o644)).unwrap();
        let _again = Db::open(&file).await.unwrap();
        assert_eq!(mode(&file), 0o600);
    }
}
