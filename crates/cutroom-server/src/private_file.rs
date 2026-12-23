//! Writing small owner-only files (mode 0600) atomically: write a sibling, then rename over the target.
//!
//! On Windows there is no mode: the files live in the per-user data folder (`%APPDATA%`), whose ACL already gives
//! only the owner (and administrators) access.

use std::io::Write;
use std::path::{Path, PathBuf};

/// Writes `bytes` to `path` with mode 0600, creating the folder. Blocking: call from a blocking task.
///
/// # Errors
/// Any I/O error.
pub fn write(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let mut staging: PathBuf = path.to_path_buf();
    staging.as_mut_os_string().push(".new");
    let _ = std::fs::remove_file(&staging);
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    let mut file = options.open(&staging)?;
    file.write_all(bytes)?;
    file.sync_all()?;
    std::fs::rename(&staging, path)
}

/// [`write`] on the blocking pool, logging a failure (the caller goes on without the file).
pub async fn write_logged(path: PathBuf, bytes: Vec<u8>, what: &'static str) -> bool {
    let shown = path.display().to_string();
    match tokio::task::spawn_blocking(move || write(&path, &bytes)).await {
        Ok(Ok(())) => true,
        Ok(Err(e)) => {
            tracing::error!(path = %shown, error = %e, "could not write the {what}");
            false
        }
        Err(e) => {
            tracing::error!(error = %e, "could not write the {what}");
            false
        }
    }
}

#[cfg(all(test, unix))]
mod tests {
    use std::os::unix::fs::PermissionsExt;

    use super::*;

    #[test]
    fn writes_owner_only_and_replaces() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("sub/secret.json");
        write(&path, b"one").unwrap();
        write(&path, b"two").unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "two");
        assert_eq!(std::fs::metadata(&path).unwrap().permissions().mode() & 0o777, 0o600);
    }
}
