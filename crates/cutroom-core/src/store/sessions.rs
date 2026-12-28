//! The `sessions` table: login sessions survive a restart. Only a digest made from each session token is stored (the
//! server mixes the password into it), never the token.

use super::Store;
use crate::{Result, now_ms};

impl Store {
    /// Stores a new session by the hash of its token.
    ///
    /// # Errors
    /// [`crate::Error::Db`].
    pub async fn insert_session(&self, token_hash: Vec<u8>, expires_at: i64) -> Result<()> {
        on_backend!(self, db => db.insert_session(token_hash, now_ms(), expires_at))
    }

    /// Whether a session with this token hash exists and has not expired.
    ///
    /// # Errors
    /// [`crate::Error::Db`].
    pub async fn session_valid(&self, token_hash: Vec<u8>) -> Result<bool> {
        let expires = on_backend!(self, db => db.session_expiry(token_hash))?;
        Ok(expires.is_some_and(|e| e > now_ms()))
    }

    /// Ends a session (logout).
    ///
    /// # Errors
    /// [`crate::Error::Db`].
    pub async fn delete_session(&self, token_hash: Vec<u8>) -> Result<()> {
        on_backend!(self, db => db.delete_session(token_hash))
    }

    /// Removes expired sessions; returns how many.
    ///
    /// # Errors
    /// [`crate::Error::Db`].
    pub async fn purge_expired_sessions(&self) -> Result<usize> {
        on_backend!(self, db => db.purge_sessions(now_ms()))
    }
}
