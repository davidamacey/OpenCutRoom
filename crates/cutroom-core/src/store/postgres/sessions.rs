//! `sessions` in `PostgreSQL`.

use super::{Db, count};
use crate::Result;

const INSERT: &str = "INSERT INTO sessions (token_hash, created_at, expires_at) VALUES ($1, $2, $3)";
const FIND: &str = "SELECT expires_at FROM sessions WHERE token_hash = $1";
const DELETE: &str = "DELETE FROM sessions WHERE token_hash = $1";
/// The oldest hundred: a bounded piece is read from the index, however many the planner expects to have expired.
const PURGE: &str = "DELETE FROM sessions WHERE id = ANY(ARRAY( \
         SELECT id FROM sessions WHERE expires_at < $1 ORDER BY expires_at LIMIT 100))";

impl Db {
    pub(in crate::store) async fn insert_session(&self, token_hash: Vec<u8>, now: i64, expires_at: i64) -> Result<()> {
        self.execute(INSERT, &[&token_hash, &now, &expires_at]).await?;
        Ok(())
    }

    /// When the session with this token hash ends.
    pub(in crate::store) async fn session_expiry(&self, token_hash: Vec<u8>) -> Result<Option<i64>> {
        let found = self.row(FIND, &[&token_hash]).await?;
        found.map(|row| Ok(row.try_get(0)?)).transpose()
    }

    pub(in crate::store) async fn delete_session(&self, token_hash: Vec<u8>) -> Result<()> {
        self.execute(DELETE, &[&token_hash]).await?;
        Ok(())
    }

    pub(in crate::store) async fn purge_sessions(&self, before: i64) -> Result<usize> {
        let mut removed = 0;
        loop {
            let some = self.execute(PURGE, &[&before]).await?;
            if some == 0 {
                return Ok(count(removed));
            }
            removed += some;
        }
    }
}

#[cfg(all(test, feature = "postgres-tests"))]
mod tests {
    use super::*;
    use crate::store::postgres::tests::plan;

    #[tokio::test]
    async fn session_queries_use_their_index() {
        for sql in [FIND, DELETE] {
            plan(sql).await.uses(&["sessions_token_hash_key"]);
        }
        plan(PURGE).await.uses_unsorted(&["sessions_expires", "sessions_pkey"]);
    }
}
