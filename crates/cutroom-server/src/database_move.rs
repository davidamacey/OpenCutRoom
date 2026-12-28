//! `cutroom database move`: the data of an install from its `SQLite` files to its `PostgreSQL` database, once
//! (`docs/design/15_postgresql_plan.md` §7). `./opencutroom.sh database move` runs it with the app stopped.
//!
//! - Which files there are says how far an earlier run came: a file that was moved is called `<name>.moved`. It is never
//!   deleted, and never written over.
//! - The files get their new names only after the database has committed everything and read back the same. Cut off at any
//!   point, the command is run again: it moves what is not moved yet, or finds that the database has it and only renames.

#[cfg(test)]
mod tests;

use std::fmt;
use std::path::{Path, PathBuf};
use std::time::Duration;

use cutroom_core::store::transfer::{self, Copied, Part, Received, Source, Target, TransferError};
use cutroom_core::{Config, Error};

/// How long to wait for a server that is still stopping.
const WAIT: Duration = Duration::from_secs(30);

/// Why the move did not finish.
#[derive(Debug, thiserror::Error)]
pub enum MoveError {
    /// There is nowhere to move to.
    #[error("CUTROOM_DB_HOST is not set, so there is no database to move to")]
    NoDatabase,
    /// A file and one that was moved before are both there.
    #[error(
        "{} and {} both hold data. Keep the one you want under the first name and put the other one elsewhere",
        file.display(), moved.display()
    )]
    BothThere {
        /// The file in use.
        file: PathBuf,
        /// The one set aside by an earlier move.
        moved: PathBuf,
    },
    /// Reading the files or writing the database failed.
    #[error(transparent)]
    Transfer(#[from] TransferError),
    /// The database has everything, but a file could not be set aside.
    #[error("the database has all the data now, but {} could not be renamed: {source}", path.display())]
    Rename {
        /// The file.
        path: PathBuf,
        /// Why.
        source: std::io::Error,
    },
}

impl From<Error> for MoveError {
    fn from(error: Error) -> Self {
        Self::Transfer(error.into())
    }
}

impl MoveError {
    /// What the command exits with: 1 when nothing was moved, 3 when the database has the data or may have it, so that
    /// the app must not go on with the files.
    #[must_use]
    pub fn exit_code(&self) -> u8 {
        match self {
            Self::Transfer(TransferError::Unconfirmed(_)) | Self::Rename { .. } => 3,
            _ => 1,
        }
    }

    /// Where the data is after this error, and what to do.
    #[must_use]
    pub fn advice(&self) -> &'static str {
        match self {
            Self::Transfer(TransferError::Unconfirmed(_)) => {
                "The SQLite files are unchanged and nothing was lost. Do not start OpenCutRoom before you have run this \
                 command again: it finds out whether the data arrived, and finishes."
            }
            Self::Rename { .. } => {
                "Nothing was lost. Do not start OpenCutRoom before you have solved this and run the command again: it \
                 finds the data in the database and finishes."
            }
            _ => {
                "Nothing was moved: the SQLite files hold all the data, and OpenCutRoom runs on them as before without \
                 CUTROOM_DB_HOST. Solve this and run the command again."
            }
        }
    }
}

/// How the move ended.
#[derive(Debug)]
pub enum Moved {
    /// The data folder held nothing to move.
    Nothing,
    /// An earlier run did all of it.
    Before,
    /// The database has everything, and the files are set aside.
    Now {
        /// What the database holds.
        received: Received,
        /// The new names of the files.
        files: Vec<PathBuf>,
    },
}

impl fmt::Display for Moved {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Self::Now { received, files } = self else {
            return f.write_str(match self {
                Self::Before => "The data was moved to the database before. Nothing to do.\n",
                _ => "There is no data in SQLite files to move. Nothing to do.\n",
            });
        };
        writeln!(
            f,
            "{}",
            if received.copied {
                "Moved to the database, and read back the same:"
            } else {
                "An earlier run had moved the data; the database holds the same:"
            }
        )?;
        for Copied { table, rows, cleaned } in &received.tables {
            writeln!(f, "  {table}: {rows} rows")?;
            if !cleaned.is_empty() {
                let ids = cleaned.iter().map(ToString::to_string).collect::<Vec<_>>().join(", ");
                writeln!(
                    f,
                    "    zero characters, which PostgreSQL cannot hold, were left out of the rows with id {ids}"
                )?;
            }
        }
        writeln!(f, "The SQLite files are kept as:")?;
        files.iter().try_for_each(|file| writeln!(f, "  {}", file.display()))
    }
}

/// One of the two files, as it is and as it is called once moved.
#[derive(Debug)]
struct DataFile {
    path: PathBuf,
    moved: PathBuf,
    /// It holds data. An empty file does not: the container's entrypoint makes one.
    here: bool,
    moved_here: bool,
    part: Part,
}

impl DataFile {
    async fn find(path: PathBuf, part: Part) -> Result<Self, MoveError> {
        let mut moved = path.clone().into_os_string();
        moved.push(".moved");
        let moved = PathBuf::from(moved);
        let (here, moved_here) = (holds_data(&path).await?, holds_data(&moved).await?);
        if here && moved_here {
            return Err(MoveError::BothThere { file: path, moved });
        }
        Ok(Self { path, moved, here, moved_here, part })
    }

    /// Where its rows are, also after a run that was cut off between the two files.
    fn data(&self) -> Option<PathBuf> {
        if self.here { Some(self.path.clone()) } else { self.moved_here.then(|| self.moved.clone()) }
    }
}

async fn holds_data(path: &Path) -> Result<bool, Error> {
    match tokio::fs::metadata(path).await {
        Ok(found) => Ok(found.len() > 0),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(error) => Err(Error::io(path, error)),
    }
}

/// Moves the data of the install `config` describes.
///
/// # Errors
/// [`MoveError`], whose [`MoveError::advice`] says where the data is then.
pub async fn run(config: &Config) -> Result<Moved, MoveError> {
    move_data(config, WAIT).await
}

async fn move_data(config: &Config, wait: Duration) -> Result<Moved, MoveError> {
    let database = config.database.as_ref().ok_or(MoveError::NoDatabase)?;
    // A folder that is not there is a wrong setting, not an install without data.
    let _there = tokio::fs::read_dir(&config.data_dir).await.map_err(|e| Error::io(&config.data_dir, e))?;
    // The store last: while its file has its own name, an install that was cut off here does not look like a new one.
    let files = [
        DataFile::find(config.tool_keys_path(), cutroom_tools::PART).await?,
        DataFile::find(config.database_path(), transfer::PART).await?,
    ];
    if !files.iter().any(|file| file.here) {
        return Ok(if files.iter().any(|file| file.moved_here) { Moved::Before } else { Moved::Nothing });
    }
    let mut target = Target::claim(database, &files.each_ref().map(|file| file.part), wait).await?;
    let mut sources = Vec::with_capacity(files.len());
    for file in &files {
        sources.push(Source::open(file.part, file.data()).await?);
    }
    let received = target.receive(&sources).await?;
    // Until they have their new names, nobody else opens the files or uses the database.
    set_aside(&files).await?;
    drop(sources);
    target.release().await;
    let files = files.into_iter().filter(|file| file.here || file.moved_here).map(|file| file.moved).collect();
    Ok(Moved::Now { received, files })
}

/// Renames the files, all or none.
async fn set_aside(files: &[DataFile]) -> Result<(), MoveError> {
    let waiting: Vec<_> = files.iter().filter(|file| file.here).collect();
    for (done, file) in waiting.iter().enumerate() {
        let Err(source) = tokio::fs::rename(&file.path, &file.moved).await else { continue };
        for file in &waiting[..done] {
            if let Err(error) = tokio::fs::rename(&file.moved, &file.path).await {
                tracing::warn!(file = %file.moved.display(), %error, "could not give a moved file its old name back");
            }
        }
        return Err(MoveError::Rename { path: file.path.clone(), source });
    }
    Ok(())
}
