//! `OpenCutRoom`'s own store. Every SQL statement of it lives in this module tree, except `cutroom-tools`' own
//! (its separate key database; plan §5).
//!
//! - [`Store`] is the one public type. The modules here hold what every database shares: the types, their JSON, the
//!   clock, paging and what text may hold. The SQL of a database is in a module of its own, now only `sqlite`;
//!   `PostgreSQL` gets the second one (`docs/design/15_postgresql_plan.md`).
//! - Integer keys inside; public UUIDs outside; keyset paging; one index per query, each with a query-plan test.
//!   Engine data (projects, timelines, media) is never copied here: rows refer to the engine's own ids.
//! - What a method answers is tested once for every database, in `contract`.

/// Awaits one call on the database a store is in.
macro_rules! on_backend {
    ($store:expr, $db:ident => $call:expr) => {
        match &$store.backend {
            $crate::store::Backend::Sqlite($db) => $call.await,
        }
    };
}

#[cfg(test)]
mod contract;
pub mod jobs;
pub mod media_facts;
pub mod sessions;
pub mod settings;
pub mod sound_facts;
mod sqlite;
pub mod suite_links;
pub mod takes;
mod text;
pub mod transcribe_links;

use std::path::Path;

use crate::Result;

/// The database a store is in.
#[derive(Clone, Debug)]
enum Backend {
    Sqlite(sqlite::Db),
}

/// Handle to the database. Cheap to clone.
#[derive(Clone, Debug)]
pub struct Store {
    backend: Backend,
}

impl Store {
    /// Opens (or creates) the `SQLite` database at `path` and brings its schema up to date.
    ///
    /// # Errors
    /// [`crate::Error::Io`] when the folder or file cannot be made, [`crate::Error::Pool`] or
    /// [`crate::Error::Migration`] when the file cannot be opened or migrated.
    pub async fn open(path: &Path) -> Result<Self> {
        Ok(Self { backend: Backend::Sqlite(sqlite::Db::open(path).await?) })
    }
}

#[cfg(test)]
pub(crate) mod test_support {
    use super::*;

    /// A store in a fresh temp folder; keep the folder alive as long as the store.
    pub async fn store() -> (Store, tempfile::TempDir) {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(&dir.path().join("t.sqlite")).await.unwrap();
        (store, dir)
    }

    impl Store {
        /// Runs statements as they are, for a state no method can make.
        pub(crate) async fn execute(&self, sql: &str) -> Result<()> {
            let sql = sql.to_owned();
            match &self.backend {
                Backend::Sqlite(db) => db.run(move |c| Ok(c.execute_batch(&sql)?)).await,
            }
        }

        /// Makes the database itself refuse links to one remote item.
        pub(crate) async fn refuse_links_to(&self, remote_id: &str) {
            let trigger = match &self.backend {
                Backend::Sqlite(_) => format!(
                    "CREATE TRIGGER refuse BEFORE INSERT ON suite_links WHEN NEW.remote_id = '{remote_id}' \
                     BEGIN SELECT RAISE(ABORT, 'refused'); END"
                ),
            };
            self.execute(&trigger).await.unwrap();
        }
    }
}
