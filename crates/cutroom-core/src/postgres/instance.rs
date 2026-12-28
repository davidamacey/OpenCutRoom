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

/// Takes the lock, waiting up to `wait` for another server to let go of it, and keeps it until the task is dropped. When
/// the connection is lost it takes the lock again; the token is cancelled if another server has it by then.
///
/// # Errors
/// [`Error::Conflict`] when another server keeps the lock, [`Error::Busy`] when the database cannot be reached.
pub(crate) async fn hold(
    database: &DatabaseConfig,
    wait: Duration,
) -> Result<(CancellationToken, AbortOnDropHandle<()>)> {
    let session = lock(database, wait).await?.ok_or_else(|| Error::Conflict(TAKEN.into()))?;
    let lost = CancellationToken::new();
    let keeper = tokio::spawn(keep(database.clone(), session, wait, lost.clone()));
    Ok((lost, AbortOnDropHandle::new(keeper)))
}

async fn keep(database: DatabaseConfig, mut session: Session, wait: Duration, lost: CancellationToken) {
    loop {
        (&mut session.connection).await.ok();
        tracing::warn!("the connection that holds this server's database lock was lost; taking the lock again");
        session = loop {
            match lock(&database, wait).await {
                Ok(Some(session)) => break session,
                Ok(None) => {
                    tracing::error!("{TAKEN}");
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

/// Takes the lock for a move of the data. It goes with the session, so what is written in the session is written while no
/// server uses the database.
///
/// # Errors
/// As [`hold`].
pub(crate) async fn claim_for_move(database: &DatabaseConfig, wait: Duration) -> Result<Session> {
    lock(database, wait).await?.ok_or_else(|| Error::Conflict(TAKEN.into()))
}

/// A session that holds the lock, or `None` when another one still has it after `wait`.
async fn lock(database: &DatabaseConfig, wait: Duration) -> Result<Option<Session>> {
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
