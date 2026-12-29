//! Writing to the `PostgreSQL` database, and reading it back.

use std::pin::pin;
use std::time::Duration;

use futures_util::TryStreamExt;
use tokio_postgres::Transaction;
use tokio_postgres::binary_copy::{BinaryCopyInWriter, BinaryCopyOutStream};
use tokio_postgres::types::Type;

use super::source::{Read, Reader};
use super::value::{Contents, Digested, Value};
use super::{Part, Source, Table, TransferError};
use crate::config::DatabaseConfig;
use crate::postgres::{Session, claim, migrate};

type Result<T> = std::result::Result<T, TransferError>;

/// The limits of a move. One statement copies a whole table, and the files are read while the transaction waits.
const LIMITS: &str = "SET statement_timeout = '60min'; SET lock_timeout = '30s'; \
                      SET idle_in_transaction_session_timeout = '10min'";

/// The database, claimed as a server claims it. The session that writes holds the claim, so it cannot lose the one and
/// go on with the other.
#[derive(Debug)]
pub struct Target {
    session: Session,
}

/// What [`Target::receive`] found or did.
#[derive(Debug)]
pub struct Received {
    /// `false` when the database held the same rows already: an earlier move was cut off after its commit.
    pub copied: bool,
    /// Every table, in the order given.
    pub tables: Vec<Copied>,
}

/// One table that is in the database now.
#[derive(Debug, PartialEq, Eq)]
pub struct Copied {
    /// Its name.
    pub table: &'static str,
    /// How many rows it has.
    pub rows: u64,
    /// The keys of rows that lost a zero character, which `PostgreSQL` cannot hold.
    pub cleaned: Vec<i64>,
}

impl Target {
    /// Claims the database, waiting up to `wait` for a server to let go of it, and brings the tables of `parts` up to
    /// date.
    ///
    /// # Errors
    /// [`crate::Error::Conflict`] when a server uses the database, [`crate::Error::Busy`] when it cannot be reached.
    pub async fn claim(database: &DatabaseConfig, parts: &[Part], wait: Duration) -> crate::Result<Self> {
        let schema = async {
            for part in parts {
                migrate(database, (part.migrations)(), part.history).await?;
            }
            Ok(())
        };
        let (session, _) = claim(database, wait, schema).await?;
        session.client.batch_execute(LIMITS).await?;
        Ok(Self { session })
    }

    /// Copies every table of `sources` in one transaction and commits once each reads back the same. A database that
    /// holds the same rows already is left as it is.
    ///
    /// # Errors
    /// [`TransferError::NotEmpty`] when it holds others; [`TransferError::Differs`], [`TransferError::Row`] or
    /// [`TransferError::Table`] when a table could not be moved whole. In all of these nothing was changed. After
    /// [`TransferError::Unconfirmed`] only another run can tell.
    pub async fn receive(&mut self, sources: &[Source]) -> Result<Received> {
        let transaction = self.session.client.transaction().await.map_err(crate::Error::from)?;
        // The files are set aside after the commit, so it must be on disk, whatever the server's own setting is.
        transaction.batch_execute("SET LOCAL synchronous_commit = on").await.map_err(crate::Error::from)?;
        let tables = || sources.iter().flat_map(|source| source.part.tables.iter().map(move |table| (source, table)));
        let mut occupied = false;
        for (_, table) in tables() {
            occupied |= has_rows(&transaction, table).await?;
        }
        let mut received = Received { copied: !occupied, tables: Vec::new() };
        for (source, table) in tables() {
            let read = if occupied {
                Reader::new(source, table).finish().await?
            } else {
                copy(&transaction, source, table).await?
            };
            let held = read_back(&transaction, table).await?;
            if held != read.contents {
                return Err(if occupied {
                    TransferError::NotEmpty(table.name)
                } else {
                    TransferError::Differs { table: table.name, read: read.contents.rows, held: held.rows }
                });
            }
            received.tables.push(Copied { table: table.name, rows: held.rows, cleaned: read.cleaned });
        }
        transaction.commit().await.map_err(|e| TransferError::Unconfirmed(e.into()))?;
        Ok(received)
    }

    /// Lets go of the database.
    pub async fn release(self) {
        self.session.close().await;
    }
}

fn refused(table: &'static Table) -> impl Fn(tokio_postgres::Error) -> TransferError {
    |error| TransferError::Table { table: table.name, source: error.into() }
}

async fn has_rows(transaction: &Transaction<'_>, table: &'static Table) -> Result<bool> {
    let any = format!("SELECT EXISTS (SELECT FROM {})", table.name);
    let found = transaction.query_one(&any, &[]).await.map_err(refused(table))?;
    found.try_get(0).map_err(refused(table))
}

fn types(table: &Table) -> Vec<Type> {
    table.kinds().map(super::Kind::sql_type).collect()
}

/// Copies a table with its keys (`COPY` takes them also where the column is `GENERATED ALWAYS`,
/// <https://www.postgresql.org/docs/18/sql-copy.html>) and has the next key follow the highest one.
async fn copy(transaction: &Transaction<'_>, source: &Source, table: &'static Table) -> Result<Read> {
    let refused = refused(table);
    let into = format!("COPY {} ({}) FROM STDIN (FORMAT binary)", table.name, table.names());
    let sink = transaction.copy_in(&into).await.map_err(&refused)?;
    let mut writer = pin!(BinaryCopyInWriter::new(sink, &types(table)));
    let mut reader = Reader::new(source, table);
    loop {
        let rows = reader.next().await?;
        if rows.is_empty() {
            break;
        }
        for row in &rows {
            writer.as_mut().write_raw(row.iter().map(Value::to_sql)).await.map_err(&refused)?;
        }
    }
    writer.finish().await.map_err(&refused)?;
    let read = reader.finish().await?;
    // Not `setval`, which a rollback would not undo. The statement takes no `$1`.
    let next = read.highest.max(0).saturating_add(1);
    let restart = format!("ALTER TABLE {} ALTER COLUMN id RESTART WITH {next}", table.name);
    transaction.batch_execute(&restart).await.map_err(&refused)?;
    Ok(read)
}

/// Reads a whole table, as the comparison needs, in the order of its keys and without holding it.
async fn read_back(transaction: &Transaction<'_>, table: &'static Table) -> Result<Contents> {
    let refused = refused(table);
    let out = format!("COPY (SELECT {} FROM {} ORDER BY id) TO STDOUT (FORMAT binary)", table.names(), table.name);
    let stream = transaction.copy_out(&out).await.map_err(&refused)?;
    let mut stream = pin!(BinaryCopyOutStream::new(stream, &types(table)));
    let mut digested = Digested::default();
    while let Some(row) = stream.try_next().await.map_err(&refused)? {
        let values = table.kinds().enumerate().map(|(at, kind)| Value::of_postgres(kind, &row, at));
        digested.add(&values.collect::<std::result::Result<Vec<_>, _>>().map_err(&refused)?);
    }
    Ok(digested.finish())
}
