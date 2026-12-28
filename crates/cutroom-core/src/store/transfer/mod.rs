//! Moving the data of an install from its `SQLite` files to its `PostgreSQL` database, once
//! (`docs/design/15_postgresql_plan.md` §7).
//!
//! - A [`Source`] is one `SQLite` file, held for itself alone, checked and brought to the latest schema. It is only read
//!   from then on, a page of bounded size at a time.
//! - A [`Target`] is the database, claimed as a server claims it. [`Target::receive`] copies every table in one transaction
//!   with the driver's binary `COPY`, reads each back and commits only when both sides hold the same.
//! - A [`Part`] says which tables a file has. Each crate lists its own: [`PART`] here, another in `cutroom-tools`.

mod source;
mod tables;
mod target;
mod value;

use std::path::PathBuf;

use rusqlite::Connection;

pub use source::Source;
pub use tables::PART;
pub use target::{Copied, Received, Target};
pub use value::Kind;

use crate::Error;

/// A table to move. Its integer key `id` is moved too, before the columns named here.
#[derive(Debug)]
pub struct Table {
    /// Its name, in both databases.
    pub name: &'static str,
    /// Every column but `id`.
    pub columns: &'static [(&'static str, Kind)],
}

/// The tables one `SQLite` file holds, and how both sides get their latest schema.
#[derive(Clone, Copy, Debug)]
pub struct Part {
    /// In an order in which a row comes after the one it refers to.
    pub tables: &'static [Table],
    /// Brings the `SQLite` file up to date.
    pub upgrade: fn(&mut Connection) -> Result<(), Error>,
    /// The migrations of the same tables in `PostgreSQL`.
    pub migrations: fn() -> refinery::Runner,
    /// The table that holds the history of those migrations.
    pub history: &'static str,
}

/// Why nothing was moved. Unless it says otherwise, the database holds what it held before, and the files all their rows.
#[derive(Debug, thiserror::Error)]
pub enum TransferError {
    /// Another program has the file open.
    #[error("{} is in use by another program; stop OpenCutRoom first", .0.display())]
    InUse(PathBuf),
    /// The file is not a whole database.
    #[error("{} is damaged ({detail}); restore it from a backup first", path.display())]
    Damaged {
        /// The file.
        path: PathBuf,
        /// What the check said first.
        detail: String,
    },
    /// The file could not be opened, read or brought up to date.
    #[error("{}: {source}", path.display())]
    File {
        /// The file.
        path: PathBuf,
        /// Why.
        source: Error,
    },
    /// A value the database cannot hold.
    #[error("row {id} of the table {table} cannot be moved: {column} {detail}")]
    Row {
        /// The table.
        table: &'static str,
        /// The row's key.
        id: i64,
        /// The column.
        column: &'static str,
        /// What is wrong with it.
        detail: &'static str,
    },
    /// The database refused a table.
    #[error("the table {table}: {source}")]
    Table {
        /// The table.
        table: &'static str,
        /// What it said.
        source: Error,
    },
    /// The database holds something else already.
    #[error(
        "the database is not empty: its table {0} holds rows that are not the ones to be moved. Name an empty database, \
         or save what is in this one and run DROP SCHEMA cutroom CASCADE in it"
    )]
    NotEmpty(&'static str),
    /// What the database holds after the copy is not what was read.
    #[error("the table {table} came out different: {read} rows were read, {held} arrived, or their contents differ")]
    Differs {
        /// The table.
        table: &'static str,
        /// Rows in the file.
        read: u64,
        /// Rows in the database.
        held: u64,
    },
    /// The connection was lost at the very end.
    #[error("the database did not say whether it kept the data ({0})")]
    Unconfirmed(Error),
    /// Claiming the database or migrating it failed.
    #[error(transparent)]
    Database(#[from] Error),
}
