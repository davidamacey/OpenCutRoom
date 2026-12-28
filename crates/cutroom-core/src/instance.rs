//! The right to be the one server of an install. Unfinished jobs are marked failed at a start, which would end the
//! running jobs of another server on the same database.

#[cfg(feature = "postgres")]
use std::time::Duration;

use tokio_util::sync::CancellationToken;
use tokio_util::task::AbortOnDropHandle;

use crate::store::postgres_database;
use crate::{Config, Result};

/// How long a start waits for the server before it to stop.
#[cfg(feature = "postgres")]
const WAIT: Duration = Duration::from_secs(30);

/// Held by a running server for as long as it lives. A `PostgreSQL` database can be reached by several servers, so it
/// holds a lock there; `SQLite` files belong to one data folder, and nothing is held.
#[derive(Debug)]
pub struct Instance {
    lost: CancellationToken,
    _keeper: Option<AbortOnDropHandle<()>>,
}

impl Instance {
    /// Claims the install, before anything in its database is changed, and brings the schema up to date.
    ///
    /// # Errors
    /// [`crate::Error::Conflict`] when another server keeps it for 30 seconds; what [`postgres_database`] refuses;
    /// [`crate::Error::Busy`] when the database cannot be reached; as [`crate::Store::connect`].
    pub async fn claim(config: &Config) -> Result<Self> {
        match postgres_database(config).await? {
            None => Ok(Self { lost: CancellationToken::new(), _keeper: None }),
            #[cfg(feature = "postgres")]
            Some(database) => {
                // The claim is counted in a table, so the schema comes first; the server's own start then finds it done.
                let schema = async { crate::Store::connect(config).await.map(drop) };
                let (lost, keeper) = crate::postgres::hold_instance_lock(database, WAIT, schema).await?;
                Ok(Self { lost, _keeper: Some(keeper) })
            }
            #[cfg(not(feature = "postgres"))]
            Some(_) => Err(crate::store::not_in_this_build()),
        }
    }

    /// Cancelled when another server has taken the install after this one lost its connection, though it may have let
    /// go of it since. This one must stop then.
    #[must_use]
    pub fn lost(&self) -> CancellationToken {
        self.lost.clone()
    }
}
