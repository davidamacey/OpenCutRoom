//! Reading an `SQLite` file that nobody else may use meanwhile.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};

use rusqlite::{Connection, ErrorCode, OpenFlags, OptionalExtension};

use super::value::{Contents, Digested, Value};
use super::{Kind, Part, Table, TransferError};
use crate::Error;

/// Most rows read at once.
const PAGE_ROWS: i64 = 1000;
/// A page ends early once its rows hold this much.
const PAGE_BYTES: usize = 8 * 1024 * 1024;

type Result<T> = std::result::Result<T, TransferError>;

/// One `SQLite` file. It is locked for this program alone until this is dropped, also against readers.
#[derive(Debug)]
pub struct Source {
    pub(super) part: Part,
    file: Option<File>,
}

#[derive(Debug)]
struct File {
    path: PathBuf,
    conn: Arc<Mutex<Connection>>,
}

/// Rows in the order of their keys.
#[derive(Debug, Default)]
pub(super) struct Page {
    pub(super) rows: Vec<Vec<Value>>,
    /// The key of the last row.
    last: i64,
    /// The keys of rows that lost a zero character.
    cleaned: Vec<i64>,
}

impl Source {
    /// Opens the file at `path`, locks it, checks it and brings its schema up to date. Its write-ahead log is written back
    /// into it, so that the one file holds everything. Without a path the tables of `part` count as empty.
    ///
    /// # Errors
    /// [`TransferError::InUse`], [`TransferError::Damaged`] or [`TransferError::File`].
    pub async fn open(part: Part, path: Option<PathBuf>) -> Result<Self> {
        let Some(path) = path else { return Ok(Self { part, file: None }) };
        let opening = path.clone();
        let conn = blocking(&path, move || open(&opening, part)).await?;
        Ok(Self { part, file: Some(File { path, conn: Arc::new(Mutex::new(conn)) }) })
    }

    /// Runs `f` on the blocking pool; `absent` when there is no file.
    async fn run<T, F>(&self, absent: T, f: F) -> Result<T>
    where
        T: Send + 'static,
        F: FnOnce(&Connection) -> Result<T> + Send + 'static,
    {
        let Some(File { path, conn }) = &self.file else { return Ok(absent) };
        let conn = Arc::clone(conn);
        blocking(path, move || f(&conn.lock().unwrap_or_else(PoisonError::into_inner))).await
    }

    async fn page(&self, table: &'static Table, after: i64) -> Result<Page> {
        self.run(Page::default(), move |conn| page(conn, table, after)).await
    }

    /// Rows of a table, counted by the database itself.
    async fn count(&self, table: &'static Table) -> Result<u64> {
        let count = format!("SELECT count(*) FROM {}", table.name);
        let counted =
            self.run(0_i64, move |conn| conn.query_row(&count, [], |row| row.get(0)).map_err(|e| refused(table, e)));
        Ok(counted.await?.unsigned_abs())
    }

    /// The highest key `SQLite` ever gave out in a table that remembers it: the tool keys, whose ids are never reused.
    async fn highest_given(&self, table: &'static Table) -> Result<i64> {
        self.run(0, move |conn| {
            // The table is there once a table with AUTOINCREMENT is (<https://www.sqlite.org/autoinc.html>).
            let remembers = "SELECT 1 FROM sqlite_schema WHERE name = 'sqlite_sequence'";
            let found = || -> rusqlite::Result<Option<i64>> {
                if !conn.prepare(remembers)?.exists([])? {
                    return Ok(None);
                }
                conn.query_row("SELECT seq FROM sqlite_sequence WHERE name = ?1", [table.name], |r| r.get(0)).optional()
            };
            Ok(found().map_err(|e| refused(table, e))?.unwrap_or(0))
        })
        .await
    }
}

/// One table on its way, a page at a time.
pub(super) struct Reader<'a> {
    source: &'a Source,
    table: &'static Table,
    after: i64,
    digested: Digested,
    cleaned: Vec<i64>,
}

/// What a [`Reader`] read.
#[derive(Debug)]
pub(super) struct Read {
    pub(super) contents: Contents,
    /// The keys of rows that lost a zero character.
    pub(super) cleaned: Vec<i64>,
    /// The highest key given out.
    pub(super) highest: i64,
}

impl<'a> Reader<'a> {
    pub(super) fn new(source: &'a Source, table: &'static Table) -> Self {
        Self { source, table, after: i64::MIN, digested: Digested::default(), cleaned: Vec::new() }
    }

    /// The next rows; none at the end.
    pub(super) async fn next(&mut self) -> Result<Vec<Vec<Value>>> {
        let page = self.source.page(self.table, self.after).await?;
        if !page.rows.is_empty() {
            self.after = page.last;
        }
        for row in &page.rows {
            self.digested.add(row);
        }
        self.cleaned.extend(page.cleaned);
        Ok(page.rows)
    }

    /// Reads what is left, and checks that no row of the table was passed over.
    pub(super) async fn finish(mut self) -> Result<Read> {
        while !self.next().await?.is_empty() {}
        let contents = self.digested.finish();
        let counted = self.source.count(self.table).await?;
        if counted != contents.rows {
            return Err(TransferError::Differs { table: self.table.name, read: counted, held: contents.rows });
        }
        let highest = self.source.highest_given(self.table).await?.max(self.after);
        Ok(Read { contents, cleaned: self.cleaned, highest })
    }
}

async fn blocking<T: Send + 'static>(path: &Path, f: impl FnOnce() -> Result<T> + Send + 'static) -> Result<T> {
    tokio::task::spawn_blocking(f).await.unwrap_or_else(|stopped| {
        Err(TransferError::File { path: path.to_path_buf(), source: Error::Pool(stopped.to_string()) })
    })
}

fn refused(table: &'static Table, error: rusqlite::Error) -> TransferError {
    TransferError::Table { table: table.name, source: error.into() }
}

fn open(path: &Path, part: Part) -> Result<Connection> {
    let failed = |error: rusqlite::Error| match error.sqlite_error_code() {
        Some(ErrorCode::DatabaseBusy | ErrorCode::DatabaseLocked) => TransferError::InUse(path.to_path_buf()),
        Some(ErrorCode::NotADatabase | ErrorCode::DatabaseCorrupt) => damaged(path, error.to_string()),
        _ => TransferError::File { path: path.to_path_buf(), source: error.into() },
    };
    // Never makes a file.
    let mut conn = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_WRITE).map_err(failed)?;
    lock(&conn).map_err(failed)?;
    let found: String = conn.query_row("PRAGMA integrity_check(1)", [], |r| r.get(0)).map_err(failed)?;
    if found != "ok" {
        return Err(damaged(path, found));
    }
    (part.upgrade)(&mut conn).map_err(|source| TransferError::File { path: path.to_path_buf(), source })?;
    let orphan = conn
        .query_row("PRAGMA foreign_key_check", [], |r| Ok((r.get::<_, String>(0)?, r.get::<_, Option<i64>>(1)?)))
        .optional()
        .map_err(failed)?;
    if let Some((table, id)) = orphan {
        let id = id.unwrap_or_default();
        return Err(damaged(path, format!("row {id} of the table {table} refers to a row that is not there")));
    }
    Ok(conn)
}

fn damaged(path: &Path, detail: String) -> TransferError {
    TransferError::Damaged { path: path.to_path_buf(), detail }
}

/// Takes the file for this connection until it closes (<https://www.sqlite.org/pragma.html#pragma_locking_mode>). Leaving
/// WAL writes the log back and removes it, and fails while another program has the file open.
fn lock(conn: &Connection) -> rusqlite::Result<()> {
    conn.pragma_update_and_check(None, "locking_mode", "EXCLUSIVE", |_| Ok(()))?;
    let mode: String = conn.pragma_update_and_check(None, "journal_mode", "DELETE", |r| r.get(0))?;
    if mode != "delete" {
        return Err(rusqlite::Error::SqliteFailure(rusqlite::ffi::Error::new(rusqlite::ffi::SQLITE_BUSY), None));
    }
    conn.execute_batch("PRAGMA foreign_keys = ON; BEGIN EXCLUSIVE; COMMIT;")
}

/// By the primary key, from the row after `after`.
fn page(conn: &Connection, table: &'static Table, after: i64) -> Result<Page> {
    let sql = format!("SELECT {} FROM {} WHERE id > ?1 ORDER BY id LIMIT {PAGE_ROWS}", table.names(), table.name);
    let mut statement = conn.prepare_cached(&sql).map_err(|e| refused(table, e))?;
    let mut found = statement.query([after]).map_err(|e| refused(table, e))?;
    let mut page = Page::default();
    let mut size = 0;
    while size < PAGE_BYTES {
        let Some(row) = found.next().map_err(|e| refused(table, e))? else { break };
        let id = row.get(0).map_err(|e| refused(table, e))?;
        let mut cleaned = false;
        let mut values = Vec::with_capacity(table.columns.len() + 1);
        values.push(Value::Integer(Some(id)));
        for (at, &(column, kind)) in table.columns.iter().enumerate() {
            let value = row.get_ref(at + 1).map_err(|e| refused(table, e))?;
            let value = Value::of_sqlite(kind, value, &mut cleaned).map_err(|detail| TransferError::Row {
                table: table.name,
                id,
                column,
                detail,
            })?;
            values.push(value);
        }
        if cleaned {
            page.cleaned.push(id);
        }
        size += values.iter().map(Value::size).sum::<usize>();
        page.last = id;
        page.rows.push(values);
    }
    Ok(page)
}

impl Table {
    /// Every column, the key first, as a statement names them. The names are constants of this program.
    pub(super) fn names(&self) -> String {
        std::iter::once("id").chain(self.columns.iter().map(|(name, _)| *name)).collect::<Vec<_>>().join(", ")
    }

    pub(super) fn kinds(&self) -> impl Iterator<Item = Kind> {
        std::iter::once(Kind::Integer).chain(self.columns.iter().map(|(_, kind)| *kind))
    }
}

impl Part {
    /// Every column but the keys', as `table.column`, sorted.
    #[must_use]
    pub fn columns(&self) -> Vec<String> {
        let of = |table: &'static Table| table.columns.iter().map(move |(name, _)| format!("{}.{name}", table.name));
        let mut columns: Vec<_> = self.tables.iter().flat_map(of).collect();
        columns.sort_unstable();
        columns
    }

    /// The columns an `SQLite` database has, in the form of [`Part::columns`], to compare with them.
    ///
    /// # Errors
    /// When the schema cannot be read.
    pub fn columns_of(conn: &Connection) -> rusqlite::Result<Vec<String>> {
        let columns = "SELECT m.name || '.' || c.name FROM sqlite_schema m, pragma_table_info(m.name) c \
                       WHERE m.type = 'table' AND m.name NOT LIKE 'sqlite_%' AND c.name <> 'id' ORDER BY 1";
        conn.prepare(columns)?.query_map([], |r| r.get(0))?.collect()
    }
}
