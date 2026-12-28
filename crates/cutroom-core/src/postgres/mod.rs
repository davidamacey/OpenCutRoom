//! Reaching a `PostgreSQL` database: sessions with their limits, the pool, migrations, and which failures mean "try
//! again". The SQL is in the repository modules: `store::postgres` here, and the key store of `cutroom-tools`.
//!
//! - Driver `tokio-postgres` (<https://docs.rs/tokio-postgres/0.7.19>), pool `deadpool-postgres`
//!   (<https://docs.rs/deadpool-postgres/0.15.0>), migrations `refinery` (<https://docs.rs/refinery/0.10.0>).
//! - Every session works in the schema `cutroom` and starts with time limits. `PostgreSQL` advises to set them per
//!   session, not for the server (<https://www.postgresql.org/docs/18/runtime-config-client.html>).

mod instance;
#[cfg(feature = "postgres-tests")]
pub mod testing;
#[cfg(test)]
mod tests;

use std::io::ErrorKind;
use std::time::Duration;

use deadpool_postgres::{Manager, ManagerConfig, Pool, PoolError, RecyclingMethod, Runtime};
use tokio_postgres::NoTls;
use tokio_postgres::config::SslMode;
use tokio_postgres::error::SqlState;
use tokio_util::task::AbortOnDropHandle;

pub use deadpool_postgres::{Client, GenericClient};
pub use tokio_postgres::types::ToSql;
pub use tokio_postgres::{Error as DriverError, Row};

pub(crate) use instance::{claim_for_move, hold as hold_instance_lock};

use crate::config::DatabaseConfig;
use crate::{Error, Result};

/// The values of a statement, in the order of its `$1`, `$2`.
pub type Params<'a> = &'a [&'a (dyn ToSql + Sync)];

// The advisory locks. They are local to one database
// (<https://www.postgresql.org/docs/18/explicit-locking.html#ADVISORY-LOCKS>), so the numbers need only differ.
/// Held by the one server that uses the database.
const INSTANCE_LOCK: i64 = 0x6375_7472_6f6f_6d01;
/// Held while a schema is brought up to date.
const MIGRATION_LOCK: i64 = 0x6375_7472_6f6f_6d02;
/// Held while a tool key is added.
pub const TOOL_KEYS_LOCK: i64 = 0x6375_7472_6f6f_6d03;

/// How long to wait for a connection, and for one to be made.
const WAIT: Duration = Duration::from_secs(5);
/// When a silent connection is asked whether it is alive, how often, and how many times.
const KEEPALIVE: (Duration, Duration, u32) = (Duration::from_secs(10), Duration::from_secs(5), 3);
/// How long sent data may stay unacknowledged before the connection counts as lost.
const UNANSWERED: Duration = Duration::from_secs(30);
const UNREACHABLE: &str = "the database cannot be reached";

/// How long the server lets a session's work take. Zero is no limit.
#[derive(Clone, Copy, Debug)]
struct Limits {
    statement: Duration,
    lock: Duration,
}

/// For a request.
const REQUEST: Limits = Limits { statement: Duration::from_secs(15), lock: Duration::from_secs(5) };
/// For a migration, which can rewrite a table and waits for another one to finish.
const MIGRATION: Limits = Limits { statement: Duration::from_secs(600), lock: Duration::from_secs(600) };

/// The driver's settings for one session. Built here and not through `deadpool_postgres::Config`, whose `Debug` prints
/// the password.
fn session(database: &DatabaseConfig, limits: Limits) -> tokio_postgres::Config {
    let (idle, interval, retries) = KEEPALIVE;
    let options = [
        ("search_path", "cutroom".to_owned()),
        ("statement_timeout", limits.statement.as_millis().to_string()),
        ("lock_timeout", limits.lock.as_millis().to_string()),
        ("idle_in_transaction_session_timeout", "30000".to_owned()),
        // Sessions wait in the pool, however long the server lets others.
        ("idle_session_timeout", "0".to_owned()),
        // The server also notices a client that is gone, and lets go of its locks.
        ("tcp_keepalives_idle", idle.as_secs().to_string()),
        ("tcp_keepalives_interval", interval.as_secs().to_string()),
        ("tcp_keepalives_count", retries.to_string()),
        ("client_min_messages", "warning".to_owned()),
    ];
    let mut config = tokio_postgres::Config::new();
    config
        .host(&database.host)
        .port(database.port)
        .dbname(&database.name)
        .user(&database.user)
        .password(database.password.expose())
        .application_name("opencutroom")
        .ssl_mode(SslMode::Disable)
        .connect_timeout(WAIT)
        .keepalives_idle(idle)
        .keepalives_interval(interval)
        .keepalives_retries(retries)
        .tcp_user_timeout(UNANSWERED)
        .options(options.map(|(name, value)| format!("-c {name}={value}")).join(" "));
    config
}

/// A bounded pool of sessions in one database. Cheap to clone.
#[derive(Clone)]
pub struct Database {
    pool: Pool,
}

impl std::fmt::Debug for Database {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Database").field("status", &self.pool.status()).finish()
    }
}

impl Database {
    /// A pool of at most `size` sessions. It connects when the first one is asked for.
    ///
    /// # Errors
    /// [`Error::Pool`] when it cannot be built.
    pub fn new(database: &DatabaseConfig, size: usize) -> Result<Self> {
        // Fast: a closed connection is seen without asking the server.
        let manager = ManagerConfig { recycling_method: RecyclingMethod::Fast };
        let pool = Pool::builder(Manager::from_config(session(database, REQUEST), NoTls, manager))
            .max_size(size)
            .wait_timeout(Some(WAIT))
            .create_timeout(Some(WAIT))
            .runtime(Runtime::Tokio1)
            .build()
            .map_err(|e| Error::Pool(e.to_string()))?;
        Ok(Self { pool })
    }

    /// A session, for several statements or a transaction. It goes back to the pool when dropped.
    ///
    /// # Errors
    /// [`Error::Busy`] when none frees up in time or the database cannot be reached.
    pub async fn client(&self) -> Result<Client> {
        self.pool.get().await.map_err(|error| match error {
            PoolError::Timeout(deadpool_postgres::TimeoutType::Wait) => {
                Error::Busy("every database connection is in use")
            }
            PoolError::Timeout(_) => Error::Busy(UNREACHABLE),
            PoolError::Backend(error) => error.into(),
            other => Error::Pool(other.to_string()),
        })
    }

    /// [`rows`] in a session of its own.
    ///
    /// # Errors
    /// As [`rows`] and [`Database::client`].
    pub async fn rows(&self, sql: &str, values: Params<'_>) -> Result<Vec<Row>> {
        rows(&self.client().await?, sql, values).await
    }

    /// [`row`] in a session of its own.
    ///
    /// # Errors
    /// As [`row`] and [`Database::client`].
    pub async fn row(&self, sql: &str, values: Params<'_>) -> Result<Option<Row>> {
        row(&self.client().await?, sql, values).await
    }

    /// [`execute`] in a session of its own.
    ///
    /// # Errors
    /// As [`execute`] and [`Database::client`].
    pub async fn execute(&self, sql: &str, values: Params<'_>) -> Result<u64> {
        execute(&self.client().await?, sql, values).await
    }
}

/// Every row a statement answers. The statement is prepared once per session.
///
/// # Errors
/// [`Error::Busy`] when the connection is lost, [`Error::Postgres`] when the statement fails.
pub async fn rows(on: &impl GenericClient, sql: &str, values: Params<'_>) -> Result<Vec<Row>> {
    let statement = on.prepare_cached(sql).await?;
    Ok(on.query(&statement, values).await?)
}

/// The one row a statement answers, if any.
///
/// # Errors
/// As [`rows`], and when there is more than one.
pub async fn row(on: &impl GenericClient, sql: &str, values: Params<'_>) -> Result<Option<Row>> {
    let statement = on.prepare_cached(sql).await?;
    Ok(on.query_opt(&statement, values).await?)
}

/// Runs a statement and answers how many rows it touched.
///
/// # Errors
/// As [`rows`].
pub async fn execute(on: &impl GenericClient, sql: &str, values: Params<'_>) -> Result<u64> {
    let statement = on.prepare_cached(sql).await?;
    Ok(on.execute(&statement, values).await?)
}

/// One session outside the pool, with the task that drives its connection.
pub(crate) struct Session {
    pub(crate) client: tokio_postgres::Client,
    connection: AbortOnDropHandle<()>,
}

impl std::fmt::Debug for Session {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Session").finish_non_exhaustive()
    }
}

impl Session {
    async fn open(database: &DatabaseConfig, limits: Limits) -> Result<Self> {
        let opening = session(database, limits);
        let (client, connection) =
            tokio::time::timeout(WAIT, opening.connect(NoTls)).await.map_err(|_| Error::Busy(UNREACHABLE))??;
        let connection = tokio::spawn(async move {
            if let Err(error) = connection.await {
                tracing::warn!(error = %describe(&error), "a database connection ended");
            }
        });
        Ok(Self { client, connection: AbortOnDropHandle::new(connection) })
    }

    /// Says goodbye, so that the server lets go of the session's locks before this returns.
    pub(crate) async fn close(self) {
        drop(self.client);
        tokio::time::timeout(WAIT, self.connection).await.ok();
    }
}

/// Brings the tables of `runner` up to date and keeps their history in `history`. `refinery` does not guard against two
/// runs at once, so each holds one advisory lock. All of it is in the schema `cutroom`, which a restore replaces whole.
///
/// # Errors
/// [`Error::Busy`] when the database cannot be reached, [`Error::PostgresMigration`] when a migration fails or a released
/// one was changed. What the failed migration did is rolled back.
pub async fn migrate(database: &DatabaseConfig, mut runner: refinery::Runner, history: &str) -> Result<()> {
    let mut session = Session::open(database, MIGRATION).await?;
    session.client.execute("SELECT pg_advisory_lock($1)", &[&MIGRATION_LOCK]).await?;
    // `CREATE SCHEMA IF NOT EXISTS` asks for the right to create one even when it is there.
    let missing = session.client.query_one("SELECT to_regnamespace('cutroom') IS NULL", &[]).await?;
    if missing.try_get(0)? {
        session.client.batch_execute("CREATE SCHEMA cutroom").await?;
    }
    runner.set_migration_table_name(history);
    runner.run_async(&mut session.client).await.map_err(Error::PostgresMigration)?;
    session.close().await;
    Ok(())
}

/// An error with its causes. The driver's own text is only "db error".
pub(crate) fn describe(error: &(dyn std::error::Error + 'static)) -> String {
    let causes = std::iter::successors(Some(error), |error| error.source());
    causes.map(ToString::to_string).collect::<Vec<_>>().join(": ")
}

/// Whether the database is away for a moment: a refused or lost connection, a server that starts, stops or is full.
fn is_unreachable(error: &tokio_postgres::Error) -> bool {
    if error.is_closed() {
        return true;
    }
    if let Some(code) = error.code() {
        // Class 08 is "connection exception" (<https://www.postgresql.org/docs/18/errcodes-appendix.html>).
        return code.code().starts_with("08")
            || [
                SqlState::ADMIN_SHUTDOWN,
                SqlState::CRASH_SHUTDOWN,
                SqlState::CANNOT_CONNECT_NOW,
                SqlState::TOO_MANY_CONNECTIONS,
            ]
            .contains(code);
    }
    // The driver does not name the kind of an error, but one of the socket holds the socket's own. So does one of a
    // message it could not read or write, with these two kinds.
    let cause = std::error::Error::source(error).and_then(|cause| cause.downcast_ref::<std::io::Error>());
    cause.is_some_and(|io| !matches!(io.kind(), ErrorKind::InvalidData | ErrorKind::InvalidInput))
}

impl From<tokio_postgres::Error> for Error {
    fn from(error: tokio_postgres::Error) -> Self {
        if is_unreachable(&error) {
            tracing::warn!(error = %describe(&error), "the database cannot be reached");
            Self::Busy(UNREACHABLE)
        } else {
            Self::Postgres(error)
        }
    }
}
