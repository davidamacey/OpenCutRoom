//! Path checks shared by the export jobs and the engine proxy: compare folders with their links resolved, so a link
//! cannot carry a path into or out of a media folder.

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
