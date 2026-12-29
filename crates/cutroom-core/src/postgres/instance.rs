//! One server per database: the advisory lock a running server holds, on a session of its own.

use std::time::Duration;

use tokio_postgres::error::SqlState;
use tokio_util::sync::CancellationToken;
use tokio_util::task::AbortOnDropHandle;

use super::{INSTANCE_LOCK, Limits, Session, describe};
use crate::config::DatabaseConfig;
use crate::{Error, Result};

/// The pause between two tries to reach a database that went away.
const RETRY: Duration = Duration::from_secs(1);

const TAKEN: &str = "another OpenCutRoom server uses this database; stop it first, or give this one its own";

/// Counts a claim and answers its number. Both statements are on a table of one row, by its key.
const CLAIM: &str = "INSERT INTO instance (id, claims) VALUES (1, 1) \
     ON CONFLICT (id) DO UPDATE SET claims = instance.claims + 1 RETURNING claims";
const NEWEST_CLAIM: &str = "SELECT claims FROM instance WHERE id = 1";

/// Takes the lock, waiting up to `wait` for another server to let go of it, and keeps it until the task is dropped. When
/// the connection is lost it takes the lock again. The token is cancelled if another server has it by then, or had it in
/// between: each claim gets the next number, so a newer one shows.
///
/// `schema` brings the tables up to date; it runs once the lock is held.
///
/// # Errors
/// [`Error::Conflict`] when another server keeps the lock, [`Error::Busy`] when the database cannot be reached; what
/// `schema` fails with.
pub(crate) async fn hold(
    database: &DatabaseConfig,
    wait: Duration,
    schema: impl Future<Output = Result<()>>,
) -> Result<(CancellationToken, AbortOnDropHandle<()>)> {
    let (session, claim) = claim(database, wait, schema).await?;
    let lost = CancellationToken::new();
    let keeper = tokio::spawn(keep(database.clone(), session, claim, wait, lost.clone()));
    Ok((lost, AbortOnDropHandle::new(keeper)))
}

/// Takes the lock and counts the claim, as [`hold`] does, for as long as the session lives. What is written in the session
/// is written while no server uses the database, and a server that had it before does not go on afterwards.
///
/// # Errors
/// As [`hold`].
pub(crate) async fn claim(
    database: &DatabaseConfig,
    wait: Duration,
    schema: impl Future<Output = Result<()>>,
) -> Result<(Session, i64)> {
    let session = lock(database, wait).await?.ok_or_else(|| Error::Conflict(TAKEN.into()))?;
    schema.await?;
    // In the session that holds the lock: had it been lost since, this would fail.
    let claim = session.client.query_one(CLAIM, &[]).await?.try_get(0)?;
    Ok((session, claim))
}

async fn keep(database: DatabaseConfig, mut session: Session, claim: i64, wait: Duration, lost: CancellationToken) {
    loop {
        (&mut session.connection).await.ok();
        tracing::warn!("the connection that holds this server's database lock was lost; taking the lock again");
        session = loop {
            match lock_again(&database, claim, wait).await {
                Ok(Some(session)) => break session,
                Ok(None) => {
                    tracing::error!("another OpenCutRoom server took this database; this one stops");
                    lost.cancel();
                    return;
                }
                Err(error) => {
                    tracing::warn!(%error, "could not take the database lock again; trying on");
                    tokio::time::sleep(RETRY).await;
                }
            }
        };
        tracing::info!("this server holds its database lock again");
    }
}

/// A session that holds the lock, or `None` when another server has it or had it since `claim`.
async fn lock_again(database: &DatabaseConfig, claim: i64, wait: Duration) -> Result<Option<Session>> {
    let Some(session) = lock(database, wait).await? else { return Ok(None) };
    let newest = session.client.query_opt(NEWEST_CLAIM, &[]).await?.map(|row| row.try_get(0)).transpose()?;
    Ok((newest == Some(claim)).then_some(session))
}

/// A session that holds the lock, or `None` when another one still has it after `wait`.
pub(super) async fn lock(database: &DatabaseConfig, wait: Duration) -> Result<Option<Session>> {
    let session = Session::open(database, Limits { statement: Duration::ZERO, lock: wait }).await?;
    match session.client.execute("SELECT pg_advisory_lock($1)", &[&INSTANCE_LOCK]).await {
        Ok(_) => Ok(Some(session)),
        Err(error) if error.code() == Some(&SqlState::LOCK_NOT_AVAILABLE) => {
            tracing::debug!(error = %describe(&error), "the database lock is taken");
            Ok(None)
        }
        Err(error) => Err(error.into()),
    }
}
