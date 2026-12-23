//! Private files: the provider settings and Scarlet's `agent.json` hold keys, so both are written owner-only (0600)
//! in an owner-only folder (0700), whole or not at all (a temporary file renamed over the old one), as one regular
//! file with one link, which is what Scarlet's agent host checks before it reads `agent.json` (`apps/agent/src/
//! config.ts`, `savedConfig`).

use std::fs;
use std::io::{ErrorKind, Write};
use std::path::Path;

use super::ProviderError;

/// Largest file read here; both files are a few kilobytes.
const MAX_FILE: u64 = 1024 * 1024;

fn io(path: &Path) -> impl FnOnce(std::io::Error) -> ProviderError + '_ {
    move |source| ProviderError::Io { path: path.to_path_buf(), source }
}

/// The file's bytes, or `None` when there is no file.
pub(crate) fn read(path: &Path) -> Result<Option<Vec<u8>>, ProviderError> {
    let meta = match fs::symlink_metadata(path) {
        Ok(meta) => meta,
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(io(path)(e)),
    };
    if !meta.is_file() || meta.len() > MAX_FILE {
        return Err(ProviderError::Io {
            path: path.to_path_buf(),
            source: std::io::Error::new(ErrorKind::InvalidData, "not a regular file of a sensible size"),
        });
    }
    restrict(path, 0o600)?;
    fs::read(path).map(Some).map_err(io(path))
}

/// Writes `bytes` to `path`, owner-only, replacing the old file in one step.
pub(crate) fn write(path: &Path, bytes: &[u8]) -> Result<(), ProviderError> {
    let dir = path.parent().ok_or_else(|| ProviderError::Io {
        path: path.to_path_buf(),
        source: std::io::Error::new(ErrorKind::InvalidInput, "no parent folder"),
    })?;
    fs::create_dir_all(dir).map_err(io(dir))?;
    restrict(dir, 0o700)?;
    let mut name = path.file_name().unwrap_or_default().to_os_string();
    name.push(".new");
    let tmp = dir.join(name);
    match fs::remove_file(&tmp) {
        Ok(()) => {}
        Err(e) if e.kind() == ErrorKind::NotFound => {}
        Err(e) => return Err(io(&tmp)(e)),
    }
    let mut options = fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    let mut file = options.open(&tmp).map_err(io(&tmp))?;
    file.write_all(bytes).and_then(|()| file.sync_all()).map_err(io(&tmp))?;
    drop(file);
    fs::rename(&tmp, path).map_err(io(path))
}

#[cfg(unix)]
fn restrict(path: &Path, mode: u32) -> Result<(), ProviderError> {
    use std::os::unix::fs::PermissionsExt;
    let current = fs::metadata(path).map_err(io(path))?.permissions().mode() & 0o777;
    if current == mode {
        return Ok(());
    }
    fs::set_permissions(path, fs::Permissions::from_mode(mode)).map_err(io(path))
}

#[cfg(not(unix))]
#[expect(clippy::unnecessary_wraps, reason = "the same signature as the unix version")]
fn restrict(_path: &Path, _mode: u32) -> Result<(), ProviderError> {
    Ok(())
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    #[test]
    fn writes_owner_only_and_replaces_whole() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("ai").join("providers.json");
        write(&path, b"one").unwrap();
        write(&path, b"two").unwrap();
        assert_eq!(read(&path).unwrap().unwrap(), b"two");
        assert_eq!(fs::metadata(&path).unwrap().permissions().mode() & 0o777, 0o600);
        assert_eq!(fs::metadata(path.parent().unwrap()).unwrap().permissions().mode() & 0o777, 0o700);
        assert!(!dir.path().join("ai").join("providers.json.new").exists());
    }

    #[test]
    fn tightens_a_file_others_could_read() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("agent.json");
        fs::write(&path, b"{}").unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o644)).unwrap();
        read(&path).unwrap();
        assert_eq!(fs::metadata(&path).unwrap().permissions().mode() & 0o777, 0o600);
    }

    #[test]
    fn missing_is_none() {
        let dir = tempfile::tempdir().unwrap();
        assert!(read(&dir.path().join("nothing")).unwrap().is_none());
    }
}
