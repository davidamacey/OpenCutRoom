//! The one error type of the core crate. Each variant says what failed; the server maps them to HTTP statuses.

use std::path::PathBuf;

/// Result with [`Error`].
pub type Result<T, E = Error> = std::result::Result<T, E>;

/// What can go wrong in configuration, the store or the job runner.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// A `CUTROOM_*` variable is missing or wrong.
    #[error("configuration: {0}")]
    Config(String),
    /// An `SQLite` statement failed.
    #[error("database: {0}")]
    Db(#[from] rusqlite::Error),
    /// The schema could not be brought up to date.
    #[error("database migration: {0}")]
    Migration(#[from] rusqlite_migration::Error),
    /// A `PostgreSQL` statement failed. A database that cannot be reached is [`Error::Busy`] instead.
    #[cfg(feature = "postgres")]
    #[error("database: {}", crate::postgres::describe(.0))]
    Postgres(tokio_postgres::Error),
    /// The `PostgreSQL` schema could not be brought up to date.
    #[cfg(feature = "postgres")]
    #[error("database migration: {}", crate::postgres::describe(.0))]
    PostgresMigration(refinery::Error),
    /// The connection pool could not be built or a connection was lost.
    #[error("database pool: {0}")]
    Pool(String),
    /// Every connection or job slot is in use; the caller should retry later (HTTP 503 with `Retry-After`).
    #[error("busy: {0}")]
    Busy(&'static str),
    /// The named thing does not exist.
    #[error("{0} not found")]
    NotFound(&'static str),
    /// The request is well-formed but its values are not acceptable.
    #[error("{0}")]
    Invalid(String),
    /// The request conflicts with the current state (for example cancelling a finished job).
    #[error("{0}")]
    Conflict(String),
    /// A file or folder could not be read or written.
    #[error("{path}: {source}")]
    Io {
        /// The file or folder.
        path: PathBuf,
        /// The underlying error.
        source: std::io::Error,
    },
    /// A stored JSON value did not parse.
    #[error("stored JSON: {0}")]
    Json(#[from] serde_json::Error),
    /// A job was submitted with a kind nobody registered.
    #[error("unknown job kind {0}")]
    UnknownJobKind(String),
}

impl Error {
    /// An [`Error::Io`] for `path`.
    pub fn io(path: impl Into<PathBuf>, source: std::io::Error) -> Self {
        Self::Io { path: path.into(), source }
    }
}
