//! `sessions` in `SQLite`.

use rusqlite::{OptionalExtension, params};

use super::Db;
use crate::Result;

const FIND: &str = "SELECT expires_at FROM sessions WHERE token_hash = ?1";
const DELETE: &str = "DELETE FROM sessions WHERE token_hash = ?1";
const PURGE: &str = "DELETE FROM sessions WHERE expires_at < ?1";

impl Db {
    pub(in crate::store) async fn insert_session(&self, token_hash: Vec<u8>, now: i64, expires_at: i64) -> Result<()> {
        self.run(move |c| {
            c.execute(
                "INSERT INTO sessions (token_hash, created_at, expires_at) VALUES (?1, ?2, ?3)",
                params![token_hash, now, expires_at],
            )?;
            Ok(())
        })
        .await
    }

    /// When the session with this token hash ends.
    pub(in crate::store) async fn session_expiry(&self, token_hash: Vec<u8>) -> Result<Option<i64>> {
        self.run(move |c| Ok(c.prepare_cached(FIND)?.query_row([token_hash], |r| r.get(0)).optional()?)).await
    }

    pub(in crate::store) async fn delete_session(&self, token_hash: Vec<u8>) -> Result<()> {
        self.run(move |c| {
            c.execute(DELETE, [token_hash])?;
            Ok(())
        })
        .await
    }

    pub(in crate::store) async fn purge_sessions(&self, before: i64) -> Result<usize> {
        self.run(move |c| Ok(c.execute(PURGE, [before])?)).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::sqlite::{connection, query_plan};

    #[test]
    fn session_queries_use_their_index() {
        let conn = connection();
        for (sql, index) in [
            (FIND, "sqlite_autoindex_sessions_1"),
            (DELETE, "sqlite_autoindex_sessions_1"),
            (PURGE, "sessions_expires"),
        ] {
            let plan = query_plan(&conn, sql);
            assert!(plan.iter().any(|l| l.contains(index)), "{sql}: {plan:?}");
        }
    }
}
