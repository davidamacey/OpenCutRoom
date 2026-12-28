//! `tool_keys` and `tool_requests` in the `PostgreSQL` database of the app's own store, with a small pool of their own.

use cutroom_core::DatabaseConfig;
use cutroom_core::postgres::{Database, Row, TOOL_KEYS_LOCK, execute, migrate};
use uuid::Uuid;

use super::{Kept, KeyRow, Match};
use crate::error::ToolError;

const POOL_SIZE: usize = 2;
pub(super) const HISTORY: &str = "tools_schema_history";

mod embedded {
    refinery::embed_migrations!("migrations/postgres");
}

const FIND: &str = "SELECT id, scope, last_used_at FROM tool_keys WHERE key_hash = $1";
const TOUCH: &str = "UPDATE tool_keys SET last_used_at = $2 WHERE id = $1";
const KEY_OF: &str = "SELECT id FROM tool_keys WHERE public_id = $1";
const PAGE: &str = "SELECT public_id, name, scope, hint, created_at, last_used_at FROM tool_keys \
                    WHERE id < $1 ORDER BY id DESC LIMIT $2";
/// The answers kept for the key go with it, by the foreign key.
const DELETE: &str = "DELETE FROM tool_keys WHERE public_id = $1";
/// One key is added at a time, until its transaction ends: two that count at once would both find room.
const ONE_AT_A_TIME: &str = "SELECT pg_advisory_xact_lock($1)";
/// Counts the whole table, which this statement itself keeps at or under `$7` rows.
const INSERT: &str = "INSERT INTO tool_keys (public_id, name, scope, key_hash, hint, created_at) \
                      SELECT $1::uuid, $2::text, $3::text, $4::bytea, $5::text, $6::bigint \
                      WHERE (SELECT count(*) FROM tool_keys) < $7";
const RECALL: &str = "SELECT args_hash, answer FROM tool_requests WHERE key_id = $1 AND request_id = $2";
/// Writes nothing when the key is gone. A key being removed is waited for, so its answers go with it.
const REMEMBER: &str = "INSERT INTO tool_requests (key_id, request_id, args_hash, answer, created_at) \
                        SELECT id, $2::text, $3::bytea, $4::text, $5::bigint FROM tool_keys WHERE id = $1 \
                        FOR KEY SHARE \
                        ON CONFLICT (key_id, request_id) DO UPDATE SET args_hash = excluded.args_hash, \
                        answer = excluded.answer, created_at = excluded.created_at";
/// The oldest hundred, which one answer kept each time keeps up with. A bounded piece is read from the index, however
/// many the planner expects to be old.
const FORGET: &str = "DELETE FROM tool_requests WHERE id = ANY(ARRAY( \
                      SELECT id FROM tool_requests WHERE created_at < $1 ORDER BY created_at LIMIT 100 \
                      FOR UPDATE SKIP LOCKED))";

/// The migrations, for a run.
pub(super) fn migrations_to_run() -> refinery::Runner {
    embedded::migrations::runner()
}

#[derive(Clone)]
pub(super) struct Db {
    database: Database,
}

impl Db {
    /// Brings the two tables up to date and makes the pool.
    pub(super) async fn open(config: &DatabaseConfig) -> Result<Self, ToolError> {
        migrate(config, migrations_to_run(), HISTORY).await?;
        Ok(Self { database: Database::new(config, POOL_SIZE)? })
    }

    pub(super) async fn insert(&self, row: KeyRow, hash: [u8; 32], max: i64) -> Result<bool, ToolError> {
        let KeyRow { public_id, name, scope, hint, created_at, .. } = row;
        let id = Uuid::parse_str(&public_id).map_err(|e| ToolError::store(&e))?;
        let mut client = self.database.client().await?;
        let tx = client.transaction().await?;
        execute(&tx, ONE_AT_A_TIME, &[&TOOL_KEYS_LOCK]).await?;
        let added = execute(&tx, INSERT, &[&id, &name, &scope, &hash.as_slice(), &hint, &created_at, &max]).await?;
        tx.commit().await?;
        Ok(added == 1)
    }

    pub(super) async fn find(&self, hash: [u8; 32]) -> Result<Option<Match>, ToolError> {
        let found = self.database.row(FIND, &[&hash.as_slice()]).await?;
        found
            .map(|row| Ok(Match { id: row.try_get(0)?, scope: row.try_get(1)?, last_used_at: row.try_get(2)? }))
            .transpose()
    }

    pub(super) async fn touch(&self, id: i64, at: i64) -> Result<(), ToolError> {
        self.database.execute(TOUCH, &[&id, &at]).await?;
        Ok(())
    }

    pub(super) async fn page(&self, after: Option<String>, limit: i64) -> Result<Option<Vec<KeyRow>>, ToolError> {
        let before: i64 = match after {
            None => i64::MAX,
            Some(public_id) => {
                // An id that is no UUID names no key.
                let Ok(id) = Uuid::parse_str(&public_id) else { return Ok(None) };
                match self.database.row(KEY_OF, &[&id]).await? {
                    Some(found) => found.try_get(0)?,
                    None => return Ok(None),
                }
            }
        };
        let rows = self.database.rows(PAGE, &[&before, &limit]).await?;
        rows.iter().map(key_row).collect::<Result<_, _>>().map(Some)
    }

    pub(super) async fn recall(&self, key: i64, request: String) -> Result<Option<Kept>, ToolError> {
        let Some(row) = self.database.row(RECALL, &[&key, &request]).await? else { return Ok(None) };
        let args: Vec<u8> = row.try_get(0)?;
        let args = <[u8; 32]>::try_from(args).map_err(|_| ToolError::store(&"a kept hash has the wrong length"))?;
        Ok(Some((args, row.try_get(1)?)))
    }

    pub(super) async fn remember(
        &self,
        key: i64,
        request: String,
        (args, answer): Kept,
        at: i64,
        forget_before: i64,
    ) -> Result<(), ToolError> {
        let client = self.database.client().await?;
        execute(&client, FORGET, &[&forget_before]).await?;
        execute(&client, REMEMBER, &[&key, &request, &args.as_slice(), &answer, &at]).await?;
        Ok(())
    }

    pub(super) async fn delete(&self, public_id: String) -> Result<bool, ToolError> {
        let Ok(id) = Uuid::parse_str(&public_id) else { return Ok(false) };
        Ok(self.database.execute(DELETE, &[&id]).await? > 0)
    }

    #[cfg(test)]
    pub(super) async fn refuse_changes(&self) {
        let refuse = "CREATE FUNCTION refuse() RETURNS trigger LANGUAGE plpgsql \
                          AS $$ BEGIN RAISE EXCEPTION 'disk full'; END $$; \
                      CREATE TRIGGER refuse BEFORE UPDATE ON tool_keys FOR EACH ROW EXECUTE FUNCTION refuse()";
        self.database.client().await.unwrap().batch_execute(refuse).await.unwrap();
    }

    #[cfg(test)]
    pub(super) async fn answers(&self) -> i64 {
        self.database.row("SELECT count(*) FROM tool_requests", &[]).await.unwrap().unwrap().try_get(0).unwrap()
    }
}

fn key_row(row: &Row) -> Result<KeyRow, ToolError> {
    Ok(KeyRow {
        public_id: row.try_get::<_, Uuid>(0)?.to_string(),
        name: row.try_get(1)?,
        scope: row.try_get(2)?,
        hint: row.try_get(3)?,
        created_at: row.try_get(4)?,
        last_used_at: row.try_get(5)?,
    })
}

#[cfg(test)]
mod tests {
    /// A released migration is never edited: databases out there hold its checksum and would refuse to start.
    #[test]
    fn released_migrations_are_unchanged() {
        let runner = super::embedded::migrations::runner();
        let known: Vec<_> = runner.get_migrations().iter().map(|m| (m.version(), m.checksum())).collect();
        assert_eq!(known, [(1, 3_341_170_039_384_196_966)], "add a new file instead");
    }
}

#[cfg(all(test, feature = "postgres-tests"))]
mod server_tests {
    use cutroom_core::postgres::testing::{Plan, columns, database, fill};

    use super::*;

    #[tokio::test]
    async fn every_lookup_uses_an_index() {
        let config = database().await.unwrap();
        let db = Db::open(&config).await.unwrap();
        let rows = [
            "INSERT INTO tool_keys (public_id, name, scope, key_hash, hint, created_at) \
             SELECT gen_random_uuid(), 'a name', 'read', sha256(n::text::bytea), 'abcd', n \
             FROM generate_series(1, 60000) n",
            "INSERT INTO tool_requests (key_id, request_id, args_hash, answer, created_at) \
             SELECT 1 + (hashint4(n) & 32767), 'r' || n, sha256(n::text::bytea), repeat('x', 200), n \
             FROM generate_series(1, 60000) n",
            "VACUUM ANALYZE",
        ];
        fill(&config, &rows).await.unwrap();
        // INSERT is left out: it counts a table it keeps at 50 rows.
        for (sql, index) in [
            (FIND, "tool_keys_key_hash_key"),
            (TOUCH, "tool_keys_pkey"),
            (KEY_OF, "tool_keys_public_id_key"),
            (PAGE, "tool_keys_pkey"),
            (DELETE, "tool_keys_public_id_key"),
            (RECALL, "tool_requests_key_id_request_id_key"),
            (REMEMBER, "tool_keys_pkey"),
            (FORGET, "tool_requests_age"),
        ] {
            Plan::of(&db.database, sql).await.unwrap().uses_unsorted(&[index]);
        }
        Plan::of(&db.database, REMEMBER).await.unwrap().conflicts_on("tool_requests_key_id_request_id_key");
    }

    /// A schema change is a file for each database, in one commit.
    #[tokio::test]
    async fn both_databases_have_the_same_columns() {
        let db = Db::open(&database().await.unwrap()).await.unwrap();
        assert_eq!(columns(&db.database).await.unwrap(), crate::store::sqlite::columns().unwrap());
    }
}
