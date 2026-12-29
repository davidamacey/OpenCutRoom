//! The store in a `PostgreSQL` database, in its schema `cutroom`.
//!
//! - Many writers at once: a statement or a transaction is correct beside others through constraints and row locks, never
//!   because only one runs. A batch takes its rows in a fixed order, so two of them cannot wait for each other.
//! - Migrations with `refinery`: forward-only SQL files in `migrations/postgres`, each with its history row in one
//!   transaction. A change to the schema is a file there and an entry in the `SQLite` list, in one commit.
//! - One index per query, each with a query-plan test on filled tables.

mod jobs;
mod media_facts;
mod sessions;
mod settings;
mod sound_facts;
mod suite_links;
mod takes;
#[cfg(test)]
mod tests;
mod transcribe_links;

use std::ops::Deref;

use crate::Result;
use crate::config::DatabaseConfig;
use crate::postgres::{Database, migrate};

const POOL_SIZE: usize = 8;
pub(super) const HISTORY: &str = "cutroom_schema_history";

mod embedded {
    refinery::embed_migrations!("migrations/postgres");
}

/// The migrations, for a run.
pub(super) fn migrations_to_run() -> refinery::Runner {
    embedded::migrations::runner()
}

/// The pool of one database.
#[derive(Clone, Debug)]
pub(super) struct Db {
    database: Database,
}

impl Db {
    /// Brings the schema up to date and makes the pool.
    pub(super) async fn open(config: &DatabaseConfig) -> Result<Self> {
        migrate(config, migrations_to_run(), HISTORY).await?;
        Ok(Self { database: Database::new(config, POOL_SIZE)? })
    }
}

impl Deref for Db {
    type Target = Database;

    fn deref(&self) -> &Database {
        &self.database
    }
}

/// A row count as the store answers it.
fn count(rows: u64) -> usize {
    usize::try_from(rows).unwrap_or(usize::MAX)
}
