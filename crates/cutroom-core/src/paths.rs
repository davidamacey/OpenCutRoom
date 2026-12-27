//! Path checks shared by the export jobs and the engine proxy: compare folders with their links resolved, so a link
//! cannot carry a path into or out of a media folder. And who may read a database that holds keys.

use std::ffi::OsString;
use std::path::{Path, PathBuf};

/// The path with links resolved: the deepest part that exists is canonicalised and the rest joined back on, so a
/// folder or file that does not exist yet is still compared where it will be. A path none of whose parts exist is
/// returned as given.
pub async fn resolved(path: &Path) -> PathBuf {
    let mut existing = path;
    let mut rest: Vec<OsString> = Vec::new();
    loop {
        if let Ok(real) = tokio::fs::canonicalize(existing).await {
            return rest.iter().rev().fold(real, |done, part| done.join(part));
        }
        match (existing.parent(), existing.file_name()) {
            (Some(parent), Some(name)) => {
                rest.push(name.to_owned());
                existing = parent;
            }
            _ => return path.to_path_buf(),
        }
    }
}

/// Each of `roots`, [`resolved`].
pub async fn resolved_all(roots: &[PathBuf]) -> Vec<PathBuf> {
    let mut out = Vec::with_capacity(roots.len());
    for root in roots {
        out.push(resolved(root).await);
    }
    out
}

/// Prepares the `SQLite` file at `path` for opening: makes its folder when there is none, and leaves the database, its
/// write-ahead log and its shared memory to their owner alone (mode 0600), those of an earlier install too. `SQLite`
/// gives files it makes later the database's mode. A disk that has no modes is logged and used as it is.
///
/// On Windows there is no mode: the per-user data folder's ACL already gives only the owner access.
///
/// # Errors
/// When the folder or the file cannot be made.
pub async fn private_database(path: &Path) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        tokio::fs::create_dir_all(dir).await?;
    }
    #[cfg(unix)]
    {
        let path = path.to_path_buf();
        tokio::task::spawn_blocking(move || owner_only(&path)).await.map_err(std::io::Error::other)??;
    }
    Ok(())
}

#[cfg(unix)]
fn owner_only(database: &Path) -> std::io::Result<()> {
    use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
    // An empty file is a new database to SQLite.
    std::fs::OpenOptions::new().create(true).append(true).mode(0o600).open(database)?;
    for suffix in ["", "-wal", "-shm"] {
        let mut file = database.as_os_str().to_owned();
        file.push(suffix);
        let Ok(found) = std::fs::metadata(&file) else { continue };
        if found.permissions().mode() & 0o077 != 0
            && let Err(error) = std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o600))
        {
            let file = file.to_string_lossy();
            tracing::warn!(%file, %error, "other users of this computer may be able to read this database");
        }
    }
    Ok(())
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    #[tokio::test]
    async fn links_are_followed_and_missing_parts_kept() {
        let dir = tempfile::tempdir().unwrap();
        let real = dir.path().join("real");
        std::fs::create_dir_all(&real).unwrap();
        std::os::unix::fs::symlink(&real, dir.path().join("link")).unwrap();
        let canonical = std::fs::canonicalize(&real).unwrap();
        assert_eq!(resolved(&dir.path().join("link/new/film.mp4")).await, canonical.join("new/film.mp4"));
        assert_eq!(resolved(Path::new("relative/x")).await, PathBuf::from("relative/x"));
    }
}
