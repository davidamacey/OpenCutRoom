//! `OpenCutRoom`'s own store. Every SQL statement of it lives in this module tree, except `cutroom-tools`' own (its tool
//! keys; plan §5).
//!
//! - [`Store`] is the one public type. The modules here hold what every database shares: the types, their JSON, the
//!   clock, paging and what text may hold. The SQL of a database is in a module of its own: `sqlite`, and `postgres`
//!   behind the feature of that name (`docs/design/15_postgresql_plan.md`).
//! - Integer keys inside; public UUIDs outside; keyset paging; one index per query, each with a query-plan test.
//!   Engine data (projects, timelines, media) is never copied here: rows refer to the engine's own ids.
//! - What a method answers is tested once for every database, in `contract`.

/// Awaits one call on the database a store is in.
macro_rules! on_backend {
    ($store:expr, $db:ident => $call:expr) => {
        match &$store.backend {
            $crate::store::Backend::Sqlite($db) => $call.await,
            #[cfg(feature = "postgres")]
            $crate::store::Backend::Postgres($db) => $call.await,
        }
    };
}

#[cfg(test)]
mod contract;
pub mod jobs;
pub mod media_facts;
#[cfg(feature = "postgres")]
mod postgres;
pub mod sessions;
pub mod settings;
pub mod sound_facts;
mod sqlite;
pub mod suite_links;
pub mod takes;
mod text;
pub mod transcribe_links;
#[cfg(feature = "postgres")]
pub mod transfer;

use std::path::Path;

use crate::{Config, DatabaseConfig, Error, Result};

/// The database a store is in.
#[derive(Clone, Debug)]
enum Backend {
    Sqlite(sqlite::Db),
    #[cfg(feature = "postgres")]
    Postgres(postgres::Db),
}

/// The `PostgreSQL` database this install keeps its data in, or `None` for the `SQLite` files of its data folder.
///
/// # Errors
/// [`Error::Config`] when a host is set but this build has no `PostgreSQL` store, or the data folder still holds data
/// that was not moved. Each names what to do.
pub async fn postgres_database(config: &Config) -> Result<Option<&DatabaseConfig>> {
    chosen_database(config, cfg!(feature = "postgres")).await
}

async fn chosen_database(config: &Config, in_this_build: bool) -> Result<Option<&DatabaseConfig>> {
    let Some(database) = &config.database else {
        refuse_moved_data(config).await?;
        return Ok(None);
    };
    if !in_this_build {
        return Err(not_in_this_build());
    }
    for file in [config.database_path(), config.tool_keys_path()] {
        match tokio::fs::metadata(&file).await {
            // The container's entrypoint makes an empty one; it holds nothing.
            Ok(found) if found.len() == 0 => {}
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => return Err(Error::io(file, error)),
            Ok(_) => {
                return Err(Error::Config(format!(
                    "CUTROOM_DB_HOST is set, but {} holds data that is not in that database; move it with \
                     ./opencutroom.sh database move, or unset CUTROOM_DB_HOST",
                    file.display()
                )));
            }
        }
    }
    Ok(Some(database))
}

/// Refuses to open an empty `SQLite` store over data that was moved to a database: the app would start with nothing in
/// it, and nothing would say why.
async fn refuse_moved_data(config: &Config) -> Result<()> {
    let file = config.database_path();
    let mut moved = file.clone().into_os_string();
    moved.push(".moved");
    let held = tokio::fs::metadata(&file).await.is_ok_and(|found| found.len() > 0);
    if held || !tokio::fs::try_exists(&moved).await.map_err(|error| Error::io(&moved, error))? {
        return Ok(());
    }
    Err(Error::Config(
        "this install's data was moved to PostgreSQL, but CUTROOM_DB_HOST is not set; add docker-compose.postgres.yml \
         to COMPOSE_FILE in .env, or go back with ./opencutroom.sh database undo-move"
            .into(),
    ))
}

/// The refusal of a build without the feature `postgres`.
#[must_use]
pub fn not_in_this_build() -> Error {
    Error::Config(
        "CUTROOM_DB_HOST is set, but this build keeps its data in SQLite only; unset it, or build with \
         cargo build -p cutroom-server --features postgres"
            .into(),
    )
}

/// Handle to the database. Cheap to clone.
#[derive(Clone, Debug)]
pub struct Store {
    backend: Backend,
}

impl Store {
    /// Opens the database `config` names and brings its schema up to date.
    ///
    /// # Errors
    /// What [`postgres_database`] refuses; [`Error::Busy`] when the database cannot be reached; as [`Store::open`].
    pub async fn connect(config: &Config) -> Result<Self> {
        match postgres_database(config).await? {
            None => Self::open(&config.database_path()).await,
            #[cfg(feature = "postgres")]
            Some(database) => Ok(Self { backend: Backend::Postgres(postgres::Db::open(database).await?) }),
            #[cfg(not(feature = "postgres"))]
            Some(_) => Err(not_in_this_build()),
        }
    }

    /// Opens (or creates) the `SQLite` database at `path` and brings its schema up to date.
    ///
    /// # Errors
    /// [`Error::Io`] when the folder or file cannot be made, [`Error::Pool`] or [`Error::Migration`] when the file cannot
    /// be opened or migrated.
    pub async fn open(path: &Path) -> Result<Self> {
        Ok(Self { backend: Backend::Sqlite(sqlite::Db::open(path).await?) })
    }
}

#[cfg(test)]
pub(crate) mod test_support {
    use super::*;

    /// How the database of a test fails: as one that cannot be reached, with [`Error::Busy`].
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub enum Fault {
        #[default]
        None,
        /// Nothing is done.
        Down,
        /// The next piece of work is done, but its answer is lost, and then the database is down.
        AnswerLost,
    }

    impl Fault {
        const BUSY: Error = Error::Busy("the test's database is away");

        pub fn before(&mut self) -> Result<()> {
            if *self == Self::Down { Err(Self::BUSY) } else { Ok(()) }
        }

        pub fn after(&mut self) -> Result<()> {
            if *self == Self::None {
                return Ok(());
            }
            *self = Self::Down;
            Err(Self::BUSY)
        }
    }

    /// A store in a fresh temp folder; keep the folder alive as long as the store.
    pub async fn store() -> (Store, tempfile::TempDir) {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(&dir.path().join("t.sqlite")).await.unwrap();
        (store, dir)
    }

    /// A store in a `PostgreSQL` database of its own.
    #[cfg(feature = "postgres-tests")]
    pub async fn postgres_store() -> Store {
        Store::connect(&crate::postgres::testing::config().await.unwrap()).await.unwrap()
    }

    impl Store {
        /// Makes the database of a [`store`] fail from now on, or work again.
        pub(crate) fn fail_with(&self, fault: Fault) {
            match &self.backend {
                Backend::Sqlite(db) => *db.fault.lock().unwrap() = fault,
                #[cfg(feature = "postgres")]
                Backend::Postgres(_) => unimplemented!("faults are made in SQLite only"),
            }
        }

        /// Runs statements as they are, for a state no method can make.
        pub(crate) async fn execute(&self, sql: &str) -> Result<()> {
            let sql = sql.to_owned();
            match &self.backend {
                Backend::Sqlite(db) => db.run(move |c| Ok(c.execute_batch(&sql)?)).await,
                #[cfg(feature = "postgres")]
                Backend::Postgres(db) => Ok(db.client().await?.batch_execute(&sql).await?),
            }
        }

        /// Makes the database itself refuse links to one remote item.
        pub(crate) async fn refuse_links_to(&self, remote_id: &str) {
            let trigger = match &self.backend {
                Backend::Sqlite(_) => format!(
                    "CREATE TRIGGER refuse BEFORE INSERT ON suite_links WHEN NEW.remote_id = '{remote_id}' \
                     BEGIN SELECT RAISE(ABORT, 'refused'); END"
                ),
                #[cfg(feature = "postgres")]
                Backend::Postgres(_) => format!(
                    "CREATE FUNCTION refuse() RETURNS trigger LANGUAGE plpgsql \
                         AS $$ BEGIN RAISE EXCEPTION 'refused'; END $$; \
                     CREATE TRIGGER refuse BEFORE INSERT ON suite_links FOR EACH ROW \
                         WHEN (NEW.remote_id = '{remote_id}') EXECUTE FUNCTION refuse()"
                ),
            };
            self.execute(&trigger).await.unwrap();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A configuration with a database host, on a data folder with an empty `cutroom.sqlite` as the entrypoint makes it.
    fn with_host(dir: &Path) -> Config {
        let password = dir.join("db_password");
        std::fs::write(&password, "a password").unwrap();
        std::fs::write(dir.join("cutroom.sqlite"), "").unwrap();
        Config::from_lookup(|key| match key {
            "CUTROOM_ACCESS_TOKEN" => Some("t".into()),
            "CUTROOM_DATA" => Some(dir.display().to_string()),
            "CUTROOM_DB_HOST" => Some("postgres".into()),
            "CUTROOM_DB_PASSWORD_FILE" => Some(password.display().to_string()),
            _ => None,
        })
        .unwrap()
    }

    #[tokio::test]
    async fn a_build_without_postgres_refuses_a_host_and_says_what_to_do() {
        let dir = tempfile::tempdir().unwrap();
        let config = with_host(dir.path());
        let refused = chosen_database(&config, false).await.unwrap_err().to_string();
        assert!(refused.contains("--features postgres"), "{refused}");
        assert!(chosen_database(&config, true).await.unwrap().is_some());
        assert!(chosen_database(&Config { database: None, ..config }, false).await.unwrap().is_none());
    }

    #[tokio::test]
    async fn data_that_was_not_moved_refuses_the_start_and_names_the_command() {
        for file in ["cutroom.sqlite", "tool_keys.sqlite"] {
            let dir = tempfile::tempdir().unwrap();
            let config = with_host(dir.path());
            std::fs::write(dir.path().join(file), "rows").unwrap();
            let refused = chosen_database(&config, true).await.unwrap_err().to_string();
            assert!(refused.contains(file) && refused.contains("./opencutroom.sh database move"), "{refused}");
        }
    }

    #[tokio::test]
    async fn moved_data_and_no_host_refuses_the_start_instead_of_opening_an_empty_store() {
        for empty_file_made in [false, true] {
            let dir = tempfile::tempdir().unwrap();
            let config = Config { database: None, ..with_host(dir.path()) };
            if !empty_file_made {
                std::fs::remove_file(config.database_path()).unwrap();
            }
            std::fs::write(dir.path().join("cutroom.sqlite.moved"), "rows").unwrap();

            let refused = Store::connect(&config).await.unwrap_err().to_string();
            assert!(refused.contains("./opencutroom.sh database undo-move"), "{refused}");
        }
    }

    #[tokio::test]
    async fn a_store_with_data_beside_an_old_moved_file_still_opens() {
        let dir = tempfile::tempdir().unwrap();
        let config = Config { database: None, ..with_host(dir.path()) };
        Store::connect(&config).await.unwrap();
        std::fs::write(dir.path().join("cutroom.sqlite.moved"), "rows").unwrap();
        Store::connect(&config).await.unwrap();
    }

    #[tokio::test]
    async fn without_a_host_the_store_is_the_file_in_the_data_folder() {
        let dir = tempfile::tempdir().unwrap();
        let config = Config { database: None, ..with_host(dir.path()) };
        Store::connect(&config).await.unwrap();
        assert!(std::fs::metadata(config.database_path()).unwrap().len() > 0);
    }
}
