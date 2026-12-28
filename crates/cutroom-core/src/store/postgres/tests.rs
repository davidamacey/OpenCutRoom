//! Tests of the `PostgreSQL` database itself: its migrations and, on filled tables, its plans. What the queries answer is
//! tested for every database in `store::contract`; each query's plan beside its SQL.

/// A released migration is never edited: databases out there hold its checksum and would refuse to start.
#[test]
fn released_migrations_are_unchanged() {
    let runner = super::embedded::migrations::runner();
    let known: Vec<_> = runner.get_migrations().iter().map(|m| (m.version(), m.checksum())).collect();
    assert_eq!(known, [(1, 14_139_435_227_663_912_230)], "add a new file instead");
}

#[cfg(feature = "postgres-tests")]
pub(super) use with_server::plan;

#[cfg(feature = "postgres-tests")]
mod with_server {
    use tokio::sync::OnceCell;

    use crate::config::DatabaseConfig;
    use crate::postgres::Database;
    use crate::postgres::testing::{Plan, columns, database, fill};
    use crate::store::postgres::Db;
    use crate::store::sqlite;

    /// 60,000 rows a table, spread over projects and kinds as a used install has them, in no order an index could owe to
    /// the filling. A fresh table numbers its rows from 1, which the foreign keys below rely on.
    const FILL: &[&str] = &[
        "INSERT INTO jobs (public_id, kind, project, state, progress, input, result, created_at, updated_at) \
         SELECT gen_random_uuid(), 'k' || ((hashint4(n) >> 9) & 63), 'p' || (hashint4(n) & 511), \
             CASE WHEN n % 50 = 0 THEN 'running' WHEN n % 7 = 0 THEN 'failed' ELSE 'succeeded' END, \
             0.5, '{}', repeat('x', 500), n, n FROM generate_series(1, 60000) n",
        "INSERT INTO sessions (token_hash, created_at, expires_at) \
         SELECT sha256(n::text::bytea), n, n FROM generate_series(1, 60000) n",
        "INSERT INTO takes (public_id, project, clip, media_id, job_id, provider, prompt, used_at, created_at) \
         SELECT gen_random_uuid(), 'p' || (hashint4(n) & 511), \
             CASE WHEN n % 10 > 0 THEN 'c' || ((hashint4(n) >> 9) & 63) END, 'm' || n, \
             CASE WHEN n % 2 = 0 THEN n END, 'hearth', repeat('x', 200), CASE WHEN n % 3 = 0 THEN n END, n \
         FROM generate_series(1, 60000) n",
        "INSERT INTO suite_links (project, media_id, service, remote_id, caption, created_at) \
         SELECT 'p' || ((n / 5 + (n % 5) * 101) % 512), 'm' || n, 'openprocessor', 'r' || (n / 5), \
             repeat('x', 200), n FROM generate_series(1, 60000) n",
        "INSERT INTO transcribe_links (project, media_id, file_uuid, created_at) \
         SELECT 'p' || (hashint4(n) & 511), 'm' || n, 'f' || n, n FROM generate_series(1, 60000) n",
        "INSERT INTO media_facts (project, media_id, rating, measured) \
         SELECT 'p' || (hashint4(n) & 511), 'm' || n, n % 6, repeat('x', 200) FROM generate_series(1, 60000) n",
        "INSERT INTO sound_analyses (project, media_id, file_key, engine_key, facts, created_at) \
         SELECT 'p' || (hashint4(n) & 511), 'm' || n, 'f' || n, 'e' || n % 3, repeat('x', 200), n \
         FROM generate_series(1, 60000) n",
        "INSERT INTO sound_moments (public_id, analysis_id, project, media_id, kind, label, start_s, end_s, score) \
         SELECT gen_random_uuid(), a.id, a.project, a.media_id, 'k' || n % 5, 'laughter', n, n + 1, \
             ((hashint4(a.id::int4 + n) & 1023) / 1023.0) \
         FROM sound_analyses a, generate_series(1, 3) n",
        "VACUUM ANALYZE",
    ];

    static FILLED: OnceCell<DatabaseConfig> = OnceCell::const_new();

    /// The plan of a statement on the filled tables, which all plan tests share. Only the login is shared: a connection
    /// belongs to the runtime of the test that made it.
    pub(in crate::store::postgres) async fn plan(sql: &str) -> Plan {
        let make = async || {
            let config = database().await.unwrap();
            Db::open(&config).await.unwrap();
            fill(&config, FILL).await.unwrap();
            config
        };
        let config = FILLED.get_or_init(make).await;
        Plan::of(&Database::new(config, 1).unwrap(), sql).await.unwrap()
    }

    async fn migrations_done(db: &Db) -> i64 {
        db.row("SELECT count(*) FROM cutroom_schema_history", &[]).await.unwrap().unwrap().try_get(0).unwrap()
    }

    #[tokio::test]
    async fn an_empty_database_gets_the_schema_once() {
        let config = database().await.unwrap();
        let first = Db::open(&config).await.unwrap();
        let done = migrations_done(&first).await;
        first.write_settings(vec![("k".into(), "1".into())], 1).await.unwrap();
        let again = Db::open(&config).await.unwrap();
        assert_eq!(migrations_done(&again).await, done);
        assert_eq!(again.settings_rows().await.unwrap(), [("k".to_owned(), "1".to_owned())]);
    }

    #[tokio::test]
    async fn two_starts_at_once_migrate_once() {
        let config = database().await.unwrap();
        let (one, two) = tokio::join!(Db::open(&config), Db::open(&config));
        two.unwrap();
        let expected = crate::store::postgres::embedded::migrations::runner().get_migrations().len();
        assert_eq!(migrations_done(&one.unwrap()).await, i64::try_from(expected).unwrap());
    }

    /// A schema change is a file for each database, in one commit.
    #[tokio::test]
    async fn both_databases_have_the_same_columns() {
        let dir = tempfile::tempdir().unwrap();
        let sqlite = sqlite::Db::open(&dir.path().join("t.sqlite")).await.unwrap();
        let of_sqlite: Vec<(String, bool)> = sqlite
            .run(|c| {
                let columns = "SELECT m.name || '.' || c.name, NOT c.\"notnull\" \
                               FROM sqlite_master m, pragma_table_info(m.name) c \
                               WHERE m.type = 'table' AND m.name NOT LIKE 'sqlite_%' AND c.name <> 'id' ORDER BY 1";
                let mut statement = c.prepare(columns)?;
                let found = statement.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<Result<_, _>>()?;
                Ok(found)
            })
            .await
            .unwrap();
        let postgres = Db::open(&database().await.unwrap()).await.unwrap();
        assert_eq!(columns(&postgres).await.unwrap(), of_sqlite);
    }
}
