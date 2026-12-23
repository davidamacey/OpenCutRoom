//! The `sessions` table: login sessions survive a restart. Only a digest made from each session token is stored (the
//! server mixes the password into it), never the token.

use rusqlite::{OptionalExtension, params};

use super::Store;
use crate::{Result, now_ms};

pub(crate) const FIND: &str = "SELECT expires_at FROM sessions WHERE token_hash = ?1";
pub(crate) const DELETE: &str = "DELETE FROM sessions WHERE token_hash = ?1";
pub(crate) const PURGE: &str = "DELETE FROM sessions WHERE expires_at < ?1";

impl Store {
    /// Stores a new session by the hash of its token.
    ///
    /// # Errors
    /// [`crate::Error::Db`].
    pub async fn insert_session(&self, token_hash: Vec<u8>, expires_at: i64) -> Result<()> {
        self.run(move |c| {
            c.execute(
                "INSERT INTO sessions (token_hash, created_at, expires_at) VALUES (?1, ?2, ?3)",
                params![token_hash, now_ms(), expires_at],
            )?;
            Ok(())
        })
        .await
    }

    /// Whether a session with this token hash exists and has not expired.
    ///
    /// # Errors
    /// [`crate::Error::Db`].
    pub async fn session_valid(&self, token_hash: Vec<u8>) -> Result<bool> {
        self.run(move |c| {
            let expires: Option<i64> = c.prepare_cached(FIND)?.query_row([token_hash], |r| r.get(0)).optional()?;
            Ok(expires.is_some_and(|e| e > now_ms()))
        })
        .await
    }

    /// Ends a session (logout).
    ///
    /// # Errors
    /// [`crate::Error::Db`].
    pub async fn delete_session(&self, token_hash: Vec<u8>) -> Result<()> {
        self.run(move |c| {
            c.execute(DELETE, [token_hash])?;
            Ok(())
        })
        .await
    }

    /// Removes expired sessions; returns how many.
    ///
    /// # Errors
    /// [`crate::Error::Db`].
    pub async fn purge_expired_sessions(&self) -> Result<usize> {
        self.run(|c| Ok(c.execute(PURGE, [now_ms()])?)).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::{query_plan, test_support};

    #[test]
    fn session_queries_use_their_index() {
        let conn = test_support::connection();
        for (sql, index) in [
            (FIND, "sqlite_autoindex_sessions_1"),
            (DELETE, "sqlite_autoindex_sessions_1"),
            (PURGE, "sessions_expires"),
        ] {
            let plan = query_plan(&conn, sql);
            assert!(plan.iter().any(|l| l.contains(index)), "{sql}: {plan:?}");
        }
    }

    #[tokio::test]
    async fn sessions_expire_and_end() {
        let (store, _dir) = test_support::store().await;
        store.insert_session(vec![1], now_ms() + 60_000).await.unwrap();
        store.insert_session(vec![2], now_ms() - 1).await.unwrap();
        assert!(store.session_valid(vec![1]).await.unwrap());
        assert!(!store.session_valid(vec![2]).await.unwrap());
        assert!(!store.session_valid(vec![3]).await.unwrap());
        assert_eq!(store.purge_expired_sessions().await.unwrap(), 1);
        store.delete_session(vec![1]).await.unwrap();
        assert!(!store.session_valid(vec![1]).await.unwrap());
    }
}
