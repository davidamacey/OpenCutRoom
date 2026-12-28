//! The move into a real database: what arrives, what is refused, and what a run that failed or was cut off leaves.

use std::path::PathBuf;

use cutroom_core::postgres::{Database, testing};
use cutroom_core::{Instance, PageRequest, Store};
use cutroom_tools::{KeyStore, Scope};
use rusqlite::Connection;
use rusqlite::types::ValueRef;
use serde_json::{Value, json};
use tempfile::TempDir;

use super::*;

const SOON: Duration = Duration::from_millis(300);
const TABLES: [&str; 11] = [
    "settings",
    "jobs",
    "sessions",
    "takes",
    "suite_links",
    "transcribe_links",
    "media_facts",
    "sound_analyses",
    "sound_moments",
    "tool_keys",
    "tool_requests",
];

/// Every column filled in one row and as empty as it may be in another; keys that are not 1, 2, 3; more rows than one
/// page has. No number loses digits on its way through JSON.
const ROWS: &str = "
    INSERT INTO settings (id, key, value, updated_at) VALUES (4, 'k', '{\"a\":\"\u{fc}\u{1f3ac}\"}', 10);
    INSERT INTO jobs (id, public_id, kind, project, state, progress, message, input, result, error, created_at, updated_at)
        VALUES (7, '0b9f7f2e-6f3c-4c55-9b0e-3c1f0d7c1a01', 'film', 'p', 'succeeded', 0.25, 'm', 'null', '{}', 'e', 10, 11),
               (9, '0b9f7f2e-6f3c-4c55-9b0e-3c1f0d7c1a02', '', NULL, 'failed', 0.5, NULL, '1', NULL, NULL, -5, 0);
    INSERT INTO sessions (id, token_hash, created_at, expires_at) VALUES (2, x'00ff01', 1, 9223372036854775807);
    INSERT INTO takes (id, public_id, project, clip, media_id, job_id, provider, model, prompt, used_at, created_at)
        VALUES (3, '0b9f7f2e-6f3c-4c55-9b0e-3c1f0d7c1a03', 'p', 'c', 'm', 7, 'hearth', 'ltx', 'a boat', 12, 10),
               (5, '0b9f7f2e-6f3c-4c55-9b0e-3c1f0d7c1a04', 'p', NULL, 'm', NULL, 'hearth', NULL, '', NULL, 10);
    INSERT INTO suite_links (id, project, media_id, service, remote_id, created_at, op_project, file_name, caption, people,
                             place, taken_local, favourite, stack_id, analysis, read_at)
        VALUES (1, 'p', 'm', 's', 'r1', 1, 'family', 'f.mp4', 'cap', '[]', 'Bergen', '2024', 1, 'st', '{}', 5);
    INSERT INTO suite_links (id, project, media_id, service, remote_id, created_at) VALUES (8, 'p', 'm', 's', 'r2', 1);
    INSERT INTO transcribe_links (id, project, media_id, file_uuid, created_at) VALUES (6, 'p', 'm', 'f', 1);
    INSERT INTO media_facts (id, project, media_id, rating, keywords, measured) VALUES (1, 'p', 'm', 5, '[\"a\"]', '{}');
    INSERT INTO media_facts (id, project, media_id) VALUES (2, 'p', 'n');
    INSERT INTO sound_analyses (id, project, media_id, file_key, engine_key, facts, created_at)
        VALUES (11, 'p', 'm', 'f', 'e', '{}', 1);
    WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n WHERE i < 2500)
    INSERT INTO sound_moments (id, public_id, analysis_id, project, media_id, kind, label, start_s, end_s, score)
        SELECT i * 2, printf('0b9f7f2e-6f3c-4c55-9b0e-%012x', i), 11, 'p', 'm', 'k', 'l' || i, i + 0.25, i + 0.75,
               (i % 1023 + 0.5) / 1024 FROM n;";
const KEYS: &str = "
    INSERT INTO tool_requests (key_id, request_id, args_hash, answer, created_at)
        SELECT id, 'r', x'0102', 'kept', 1 FROM tool_keys;";

/// An install with data, its own empty database, and a tool key that was revoked after the one that is left.
struct Install {
    dir: TempDir,
    config: Config,
    revoked: i64,
}

impl Install {
    async fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let mut config = testing::config().await.unwrap();
        config.data_dir = dir.path().into();
        drop(Store::open(&config.database_path()).await.unwrap());
        let keys = KeyStore::open(&config.tool_keys_path()).await.unwrap();
        keys.create("kept", Scope::ReadRun).await.unwrap();
        let revoked = keys.create("revoked", Scope::Read).await.unwrap();
        keys.revoke(&revoked.item.id).await.unwrap();
        drop(keys);
        let install = Self { dir, config, revoked: 2 };
        install.sqlite("cutroom.sqlite", ROWS);
        install.sqlite("tool_keys.sqlite", KEYS);
        install
    }

    fn path(&self, name: &str) -> PathBuf {
        self.dir.path().join(name)
    }

    fn sqlite(&self, file: &str, sql: &str) {
        Connection::open(self.path(file)).unwrap().execute_batch(sql).unwrap();
    }

    async fn run(&self) -> Result<Moved, MoveError> {
        move_data(&self.config, SOON).await
    }

    /// Runs the move and answers what it received.
    async fn moves(&self) -> Received {
        let moved = self.run().await.unwrap();
        assert!(matches!(moved, Moved::Now { .. }), "{moved:?}");
        let Moved::Now { received, .. } = moved else { unreachable!() };
        received
    }

    /// Runs a move that must fail, and checks that it changed neither side.
    async fn refuses(&self) -> MoveError {
        let before = self.of_sqlite("");
        let held = self.of_postgres().await;
        let error = self.run().await.unwrap_err();
        assert_eq!(self.names(), ["cutroom.sqlite", "tool_keys.sqlite"]);
        assert_eq!(self.of_sqlite(""), before);
        assert_eq!(self.of_postgres().await, held);
        assert!(error.advice().contains("Nothing was moved"));
        error
    }

    fn names(&self) -> Vec<String> {
        let mut names: Vec<_> = std::fs::read_dir(self.dir.path())
            .unwrap()
            .map(|entry| entry.unwrap().file_name().into_string().unwrap())
            .filter(|name| !name.ends_with("-wal") && !name.ends_with("-shm"))
            .collect();
        names.sort_unstable();
        names
    }

    /// Every row of both files, whose names end in `suffix`.
    fn of_sqlite(&self, suffix: &str) -> Vec<(&'static str, Vec<Value>)> {
        let of = |table: &'static str| {
            let file = if table.starts_with("tool_") { "tool_keys.sqlite" } else { "cutroom.sqlite" };
            (table, sqlite_rows(&Connection::open(self.path(&format!("{file}{suffix}"))).unwrap(), table))
        };
        TABLES.map(of).to_vec()
    }

    fn database(&self) -> Database {
        Database::new(self.config.database.as_ref().unwrap(), 1).unwrap()
    }

    async fn of_postgres(&self) -> Vec<(&'static str, Vec<Value>)> {
        let database = self.database();
        let mut all = Vec::new();
        for table in TABLES {
            let there = database.row("SELECT to_regclass($1::text) IS NOT NULL", &[&table]).await.unwrap().unwrap();
            let rows = if there.try_get(0).unwrap() {
                database.rows(&format!("SELECT to_jsonb(t)::text FROM {table} t ORDER BY id"), &[]).await.unwrap()
            } else {
                Vec::new()
            };
            let parse = |row: &cutroom_core::postgres::Row| {
                serde_json::from_str(row.try_get::<_, String>(0).unwrap().as_str()).unwrap()
            };
            all.push((table, rows.iter().map(parse).collect()));
        }
        all
    }

    /// Makes the tables, as an earlier run would, and runs `sql` on them.
    async fn prepare(&self, sql: &[&str]) {
        let empty = tempfile::tempdir().unwrap();
        let elsewhere = Config { data_dir: empty.path().into(), ..self.config.clone() };
        Store::connect(&elsewhere).await.unwrap();
        KeyStore::connect(&elsewhere).await.unwrap();
        testing::fill(self.config.database.as_ref().unwrap(), sql).await.unwrap();
    }

    fn rename(&self, from: &str, to: &str) {
        std::fs::rename(self.path(from), self.path(to)).unwrap();
    }
}

/// The rows of a table as PostgreSQL's `to_jsonb` writes them. Written apart from the code under test.
fn sqlite_rows(conn: &Connection, table: &str) -> Vec<Value> {
    let mut statement = conn.prepare(&format!("SELECT * FROM {table} ORDER BY id")).unwrap();
    let names: Vec<String> = statement.column_names().map(ToOwned::to_owned).collect();
    let row = |row: &rusqlite::Row<'_>| {
        let value = |(at, name): (usize, &String)| {
            let value = match row.get_ref(at).unwrap() {
                ValueRef::Null => Value::Null,
                ValueRef::Integer(n) if name == "favourite" => json!(n == 1),
                ValueRef::Integer(n) => json!(n),
                ValueRef::Real(x) => json!(x),
                ValueRef::Text(text) => json!(std::str::from_utf8(text).unwrap()),
                ValueRef::Blob(bytes) => {
                    json!(bytes.iter().fold(String::from("\\x"), |hex, byte| format!("{hex}{byte:02x}")))
                }
            };
            (name.clone(), value)
        };
        Ok(Value::Object(names.iter().enumerate().map(value).collect()))
    };
    statement.query_map([], row).unwrap().map(Result::unwrap).collect()
}

const MOVED: [&str; 2] = ["cutroom.sqlite.moved", "tool_keys.sqlite.moved"];

#[tokio::test]
async fn every_row_arrives_and_the_files_are_kept() {
    let install = Install::new().await;
    let before = install.of_sqlite("");
    assert!(before.iter().all(|(_, rows)| !rows.is_empty()));
    let report = install.run().await.unwrap();
    assert_eq!(install.of_postgres().await, before);
    assert_eq!(install.names(), MOVED);
    assert_eq!(install.of_sqlite(".moved"), before);
    let text = report.to_string();
    assert!(text.contains("sound_moments: 2500 rows") && text.contains("tool_keys.sqlite.moved"), "{text}");
    assert!(matches!(install.run().await.unwrap(), Moved::Before));
}

/// The app starts on the database, and what it adds gets keys that were never used, a revoked tool key's included.
#[tokio::test]
async fn the_app_goes_on_in_the_database() {
    let install = Install::new().await;
    install.moves().await;
    let store = Store::connect(&install.config).await.unwrap();
    assert_eq!(store.settings_rows().await.unwrap()["k"], json!({"a": "\u{fc}\u{1f3ac}"}));
    let (key, _) = store.insert_job(uuid::Uuid::new_v4(), "film".into(), None, Value::Null).await.unwrap();
    assert_eq!(key, 10);
    let takes = store.list_takes("p".into(), Some("c".into()), PageRequest::first()).await.unwrap();
    assert_eq!(takes.items.len(), 1);
    let keys = KeyStore::connect(&install.config).await.unwrap();
    keys.create("new", Scope::Read).await.unwrap();
    let newest = install.database().row("SELECT max(id) FROM tool_keys", &[]).await.unwrap().unwrap();
    assert_eq!(newest.try_get::<_, i64>(0).unwrap(), install.revoked + 1);
}

#[tokio::test]
async fn an_install_from_before_the_last_schema_is_brought_up_to_date() {
    let install = Install::new().await;
    std::fs::remove_file(install.path("tool_keys.sqlite")).unwrap();
    // Schema 1 of the keys, with an answer whose key is gone.
    install.sqlite(
        "tool_keys.sqlite",
        "CREATE TABLE tool_keys (id INTEGER PRIMARY KEY, public_id TEXT NOT NULL UNIQUE, name TEXT NOT NULL,
             scope TEXT NOT NULL CHECK (scope IN ('read', 'read+run')), key_hash BLOB NOT NULL UNIQUE,
             hint TEXT NOT NULL, created_at INTEGER NOT NULL, last_used_at INTEGER) STRICT;
         INSERT INTO tool_keys VALUES (3, '0b9f7f2e-6f3c-4c55-9b0e-3c1f0d7c1a09', 'a', 'read', x'01', 'h', 1, NULL);
         PRAGMA user_version = 1;",
    );
    install.moves().await;
    assert_eq!(install.of_postgres().await, install.of_sqlite(".moved"));
}

#[tokio::test]
async fn an_install_that_never_had_tool_keys_moves() {
    let install = Install::new().await;
    std::fs::remove_file(install.path("tool_keys.sqlite")).unwrap();
    install.moves().await;
    assert_eq!(install.names(), ["cutroom.sqlite.moved"]);
}

/// Rows still in the write-ahead log are moved, and the file set aside holds them without it.
#[tokio::test]
async fn rows_in_the_write_ahead_log_are_not_lost() {
    let install = Install::new().await;
    let crashed = tempfile::tempdir().unwrap();
    let conn = Connection::open(install.path("cutroom.sqlite")).unwrap();
    conn.execute_batch(
        "PRAGMA journal_mode = WAL; INSERT INTO settings (key, value, updated_at) VALUES ('wal', '1', 1)",
    )
    .unwrap();
    // As a server that was killed leaves them.
    for file in ["cutroom.sqlite", "cutroom.sqlite-wal"] {
        std::fs::copy(install.path(file), crashed.path().join(file)).unwrap();
    }
    drop(conn);
    for file in ["cutroom.sqlite", "cutroom.sqlite-wal"] {
        std::fs::copy(crashed.path().join(file), install.path(file)).unwrap();
    }
    install.moves().await;
    assert!(!install.path("cutroom.sqlite-wal").exists());
    let kept = install.of_sqlite(".moved");
    assert!(kept[0].1.iter().any(|row| row["key"] == "wal"));
    assert_eq!(install.of_postgres().await, kept);
}

#[tokio::test]
async fn zero_characters_are_left_out_and_their_rows_named() {
    let install = Install::new().await;
    install.sqlite("cutroom.sqlite", "UPDATE jobs SET message = 'a' || char(0) || 'b' WHERE id = 9");
    let report = install.run().await.unwrap().to_string();
    assert!(report.contains("left out of the rows with id 9"), "{report}");
    assert_eq!(install.of_postgres().await[1].1[1]["message"], "ab");
}

/// Cut off after the commit, before either file or the second one was renamed.
#[tokio::test]
async fn a_run_that_was_cut_off_is_finished_by_the_next() {
    for back in [&["cutroom.sqlite", "tool_keys.sqlite"][..], &["cutroom.sqlite"], &["tool_keys.sqlite"]] {
        let install = Install::new().await;
        assert!(install.moves().await.copied);
        let held = install.of_postgres().await;
        for file in back {
            install.rename(&format!("{file}.moved"), file);
        }
        assert!(!install.moves().await.copied, "{back:?}");
        assert_eq!(install.names(), MOVED);
        assert_eq!(install.of_postgres().await, held);
    }
}

#[tokio::test]
async fn a_database_with_other_rows_is_refused() {
    for other in [
        "INSERT INTO settings (key, value, updated_at) VALUES ('theirs', '1', 1)",
        "INSERT INTO tool_keys (public_id, name, scope, key_hash, hint, created_at) \
         VALUES (gen_random_uuid(), 'theirs', 'read', '\\x01', 'h', 1)",
    ] {
        let install = Install::new().await;
        install.prepare(&[other]).await;
        let error = install.refuses().await;
        assert!(matches!(error, MoveError::Transfer(TransferError::NotEmpty(_))), "{error}");
        assert!(error.to_string().contains("A move needs an empty database"), "{error}");
        // How ./opencutroom.sh empties the suite's works.
        testing::fill(install.config.database.as_ref().unwrap(), &["DROP SCHEMA cutroom CASCADE"]).await.unwrap();
        assert!(install.moves().await.copied);
    }
}

/// The app went on in the database, and an old file came back: neither may win silently.
#[tokio::test]
async fn a_database_that_was_used_since_is_refused() {
    let install = Install::new().await;
    install.moves().await;
    let fill = ["UPDATE settings SET value = '2'"];
    testing::fill(install.config.database.as_ref().unwrap(), &fill).await.unwrap();
    for file in ["cutroom.sqlite", "tool_keys.sqlite"] {
        install.rename(&format!("{file}.moved"), file);
    }
    let error = install.refuses().await;
    assert!(matches!(error, MoveError::Transfer(TransferError::NotEmpty("settings"))), "{error}");
}

const MANGLED: &str = "CREATE FUNCTION mangle() RETURNS trigger LANGUAGE plpgsql AS $$ BEGIN ";

/// Whatever goes wrong on the way, also at the last table, the database is as empty as before, and a later run works.
#[tokio::test]
async fn a_copy_that_is_not_whole_is_rolled_back() {
    for (table, body) in [
        ("tool_requests", "RAISE EXCEPTION 'disk full'; END $$"),
        ("sound_moments", "IF NEW.id = 4000 THEN RETURN NULL; END IF; RETURN NEW; END $$"),
        ("sound_moments", "IF NEW.id = 4000 THEN NEW.start_s = 0; END IF; RETURN NEW; END $$"),
    ] {
        let install = Install::new().await;
        let trigger = format!("CREATE TRIGGER mangle BEFORE INSERT ON {table} FOR EACH ROW EXECUTE FUNCTION mangle()");
        install.prepare(&[&format!("{MANGLED}{body}"), &trigger]).await;
        let error = install.refuses().await;
        assert!(error.to_string().contains(table), "{error}");
        let differs = matches!(error, MoveError::Transfer(TransferError::Differs { .. }));
        assert_eq!(differs, table == "sound_moments", "{error}");
        testing::fill(install.config.database.as_ref().unwrap(), &["DROP FUNCTION mangle CASCADE"]).await.unwrap();
        assert!(install.moves().await.copied);
        assert_eq!(install.of_postgres().await, install.of_sqlite(".moved"));
    }
}

#[tokio::test]
async fn a_value_the_database_cannot_hold_is_named_and_nothing_moves() {
    let install = Install::new().await;
    install.sqlite("cutroom.sqlite", "UPDATE sound_moments SET public_id = 'x' WHERE id = 5000");
    let error = install.refuses().await.to_string();
    assert!(error.contains("row 5000 of the table sound_moments") && error.contains("public_id"), "{error}");
}

#[tokio::test]
async fn a_damaged_file_is_refused() {
    let install = Install::new().await;
    install.sqlite("cutroom.sqlite", "PRAGMA foreign_keys = OFF; UPDATE takes SET job_id = 99 WHERE id = 3");
    let error = install.refuses().await;
    assert!(matches!(error, MoveError::Transfer(TransferError::Damaged { .. })), "{error}");
    let whole = std::fs::read(install.path("cutroom.sqlite")).unwrap();
    std::fs::write(install.path("cutroom.sqlite"), "not a database, but long enough to be looked at".repeat(200))
        .unwrap();
    let error = install.run().await.unwrap_err();
    assert!(matches!(error, MoveError::Transfer(TransferError::Damaged { .. })), "{error}");
    // An index that does not match its table.
    std::fs::write(install.path("cutroom.sqlite"), whole).unwrap();
    install.sqlite(
        "cutroom.sqlite",
        "UPDATE takes SET job_id = 7 WHERE id = 3; PRAGMA writable_schema = ON;
         UPDATE sqlite_schema SET sql = 'CREATE INDEX jobs_kind_id ON jobs (project, id)' WHERE name = 'jobs_kind_id'",
    );
    let error = install.run().await.unwrap_err();
    assert!(matches!(error, MoveError::Transfer(TransferError::Damaged { .. })), "{error}");
    assert_eq!(install.names(), ["cutroom.sqlite", "tool_keys.sqlite"]);
}

#[tokio::test]
async fn an_app_that_still_runs_on_the_files_is_not_moved_away_from() {
    let install = Install::new().await;
    let running = Store::open(&install.config.database_path()).await.unwrap();
    running.settings_rows().await.unwrap();
    let error = install.run().await.unwrap_err();
    assert!(matches!(error, MoveError::Transfer(TransferError::InUse(_))), "{error}");
    running.write_settings(vec![("after".into(), json!(1))]).await.unwrap();
    assert_eq!(install.names(), ["cutroom.sqlite", "tool_keys.sqlite"]);
}

#[tokio::test]
async fn a_database_a_server_uses_is_refused() {
    let install = Install::new().await;
    let empty = tempfile::tempdir().unwrap();
    let other = Config { data_dir: empty.path().into(), ..install.config.clone() };
    let server = Instance::claim(&other).await.unwrap();
    let error = install.refuses().await;
    assert!(matches!(error, MoveError::Transfer(TransferError::Database(Error::Conflict(_)))), "{error}");
    drop(server);
}

/// A server whose connection dropped before the move compares this number and stops, however late it comes back.
#[tokio::test]
async fn a_move_counts_as_a_claim_of_the_database() {
    let install = Install::new().await;
    let empty = tempfile::tempdir().unwrap();
    drop(Instance::claim(&Config { data_dir: empty.path().into(), ..install.config.clone() }).await.unwrap());
    install.moves().await;
    let claims = install.database().row("SELECT claims FROM instance", &[]).await.unwrap().unwrap();
    assert_eq!(claims.try_get::<_, i64>(0).unwrap(), 2);
}

/// `./opencutroom.sh database undo-move` gives the files their names back.
#[tokio::test]
async fn the_kept_files_run_the_app_again() {
    let install = Install::new().await;
    install.moves().await;
    for file in ["cutroom.sqlite", "tool_keys.sqlite"] {
        install.rename(&format!("{file}.moved"), file);
    }
    let config = Config { database: None, ..install.config.clone() };
    let store = Store::connect(&config).await.unwrap();
    assert_eq!(store.settings_rows().await.unwrap().len(), 1);
    let keys = KeyStore::connect(&config).await.unwrap().list(None, None).await.unwrap();
    assert_eq!(keys.items.len(), 1);
}
