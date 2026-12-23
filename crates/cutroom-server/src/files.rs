//! Browsing the media roots (read-only) so the page can import footage by path.
//!
//! A folder is resolved with `realpath` and must sit inside one of the (resolved) media roots, so `..` and symbolic
//! links cannot leave them. Dotfiles are hidden. Entries are listed folders first, then by name (case-insensitive),
//! paged by the last entry's sort key.

use std::path::{Path, PathBuf};

use cutroom_core::PageRequest;
use serde::Serialize;

/// Most entries read from one folder.
pub const FOLDER_MAX: usize = 50_000;

/// One entry of a folder.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, utoipa::ToSchema)]
pub struct FileEntry {
    /// File name.
    pub name: String,
    /// Absolute path on the server, as the engine's import takes it.
    pub path: String,
    /// `dir` or `file`.
    pub kind: FileKind,
    /// Size in bytes (files only).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub size: Option<u64>,
}

/// Folder or file.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, utoipa::ToSchema)]
#[serde(rename_all = "lowercase")]
pub enum FileKind {
    /// A folder.
    Dir,
    /// A regular file.
    File,
}

/// One page of a folder.
#[derive(Debug, Serialize, utoipa::ToSchema)]
pub struct FileList {
    /// The entries.
    pub items: Vec<FileEntry>,
    /// Pass back as `cursor` for the next page.
    pub next_cursor: Option<String>,
}

/// Why a folder cannot be listed.
#[derive(Debug, thiserror::Error)]
pub enum FilesError {
    /// No media roots are configured.
    #[error("No media folders are set up.")]
    NoRoots,
    /// The path is outside every media root.
    #[error("That folder is outside the media folders.")]
    Outside,
    /// The path does not exist or is not a folder.
    #[error("No such folder.")]
    NotFound,
    /// Too many entries, or a bad cursor.
    #[error("{0}")]
    Invalid(String),
}

fn sort_key(kind: FileKind, name: &str) -> (FileKind, String, String) {
    (kind, name.to_lowercase(), name.to_owned())
}

fn cursor_of(entry: &FileEntry) -> String {
    let tag = match entry.kind {
        FileKind::Dir => 'd',
        FileKind::File => 'f',
    };
    format!("{tag}:{}", entry.name)
}

fn parse_cursor(cursor: &str) -> Result<(FileKind, String, String), FilesError> {
    let (tag, name) = cursor.split_once(':').ok_or_else(|| FilesError::Invalid("bad cursor".into()))?;
    let kind = match tag {
        "d" => FileKind::Dir,
        "f" => FileKind::File,
        _ => return Err(FilesError::Invalid("bad cursor".into())),
    };
    Ok(sort_key(kind, name))
}

/// Resolves `dir` (default: the first root) inside the roots, which are already resolved.
fn resolve(roots: &[PathBuf], dir: Option<&str>) -> Result<PathBuf, FilesError> {
    let first = roots.first().ok_or(FilesError::NoRoots)?;
    let wanted = match dir.filter(|d| !d.is_empty()) {
        Some(d) => std::fs::canonicalize(d).map_err(|_| FilesError::NotFound)?,
        None => first.clone(),
    };
    if !roots.iter().any(|root| wanted.starts_with(root)) {
        return Err(FilesError::Outside);
    }
    if !wanted.is_dir() {
        return Err(FilesError::NotFound);
    }
    Ok(wanted)
}

/// Whether a link leads somewhere inside the (resolved) roots; a link out is not offered (review D2), as importing it
/// would hand the engine a file outside the media folders.
fn link_stays_inside(path: &Path, roots: &[PathBuf]) -> bool {
    std::fs::canonicalize(path).is_ok_and(|target| roots.iter().any(|root| target.starts_with(root)))
}

fn read_folder(dir: &Path, roots: &[PathBuf]) -> Result<Vec<FileEntry>, FilesError> {
    let mut out = Vec::new();
    for entry in std::fs::read_dir(dir).map_err(|_| FilesError::NotFound)? {
        let Ok(entry) = entry else { continue };
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.starts_with('.') {
            continue;
        }
        let is_link = entry.file_type().is_ok_and(|t| t.is_symlink());
        if is_link && !link_stays_inside(&entry.path(), roots) {
            continue;
        }
        // Follows links, so a link to a folder lists as a folder.
        let Ok(meta) = std::fs::metadata(entry.path()) else { continue };
        let (kind, size) = if meta.is_dir() {
            (FileKind::Dir, None)
        } else if meta.is_file() {
            (FileKind::File, Some(meta.len()))
        } else {
            continue;
        };
        if out.len() == FOLDER_MAX {
            return Err(FilesError::Invalid(format!("That folder has more than {FOLDER_MAX} entries.")));
        }
        out.push(FileEntry { path: entry.path().display().to_string(), name, kind, size });
    }
    Ok(out)
}

/// Lists one page of a folder. Blocking: call from a blocking task.
///
/// # Errors
/// [`FilesError`] as described there.
pub fn list(roots: &[PathBuf], dir: Option<&str>, page: &PageRequest) -> Result<FileList, FilesError> {
    let roots: Vec<PathBuf> = roots.iter().filter_map(|r| std::fs::canonicalize(r).ok()).collect();
    let dir = resolve(&roots, dir)?;
    let mut entries = read_folder(&dir, &roots)?;
    entries.sort_by_cached_key(|e| sort_key(e.kind, &e.name));
    let after = page.cursor.as_deref().map(parse_cursor).transpose()?;
    let start = after.map_or(0, |key| entries.partition_point(|e| sort_key(e.kind, &e.name) <= key));
    let limit = usize::try_from(page.limit).unwrap_or(usize::MAX);
    let items: Vec<FileEntry> = entries.into_iter().skip(start).take(limit + 1).collect();
    let page = cutroom_core::Page::from_rows(items, page, cursor_of);
    Ok(FileList { items: page.items, next_cursor: page.next_cursor })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tree() -> (tempfile::TempDir, PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("media");
        std::fs::create_dir_all(root.join("Beach")).unwrap();
        std::fs::create_dir_all(root.join("alps")).unwrap();
        std::fs::write(root.join("b.mov"), b"12345").unwrap();
        std::fs::write(root.join("A.mp4"), b"1").unwrap();
        std::fs::write(root.join(".hidden"), b"").unwrap();
        std::fs::create_dir_all(dir.path().join("outside")).unwrap();
        std::fs::write(dir.path().join("outside/secret.sqlite"), b"x").unwrap();
        std::os::unix::fs::symlink(dir.path().join("outside"), root.join("escape")).unwrap();
        std::os::unix::fs::symlink(dir.path().join("outside/secret.sqlite"), root.join("db.mov")).unwrap();
        std::os::unix::fs::symlink(root.join("b.mov"), root.join("same.mov")).unwrap();
        (dir, root)
    }

    #[test]
    fn lists_folders_first_by_name_without_dotfiles() {
        let (_dir, root) = tree();
        let page = list(std::slice::from_ref(&root), None, &PageRequest::first()).unwrap();
        let names: Vec<&str> = page.items.iter().map(|e| e.name.as_str()).collect();
        // Links that lead out of the media folders are not offered (review D2); one inside them is.
        assert_eq!(names, ["alps", "Beach", "A.mp4", "b.mov", "same.mov"]);
        assert_eq!(page.items[4].size, Some(5));
        assert_eq!(page.items[0].kind, FileKind::Dir);
        assert!(page.next_cursor.is_none());
    }

    #[test]
    fn pages_by_cursor() {
        let (_dir, root) = tree();
        let roots = [root];
        let first = list(&roots, None, &PageRequest::new(None, Some(2)).unwrap()).unwrap();
        assert_eq!(first.items.len(), 2);
        let second = list(&roots, None, &PageRequest::new(first.next_cursor, Some(2)).unwrap()).unwrap();
        assert_eq!(second.items.iter().map(|e| e.name.as_str()).collect::<Vec<_>>(), ["A.mp4", "b.mov"]);
        let third = list(&roots, None, &PageRequest::new(second.next_cursor, Some(2)).unwrap()).unwrap();
        assert_eq!(third.items.len(), 1);
        assert!(third.next_cursor.is_none());
    }

    #[test]
    fn refuses_paths_outside_the_roots() {
        let (dir, root) = tree();
        let roots = [root.clone()];
        let escape = root.join("escape").display().to_string();
        assert!(matches!(list(&roots, Some(&escape), &PageRequest::first()), Err(FilesError::Outside)));
        let dotdot = root.join("../outside").display().to_string();
        assert!(matches!(list(&roots, Some(&dotdot), &PageRequest::first()), Err(FilesError::Outside)));
        let inside = root.join("alps").display().to_string();
        assert_eq!(list(&roots, Some(&inside), &PageRequest::first()).unwrap().items, Vec::new());
        let missing = dir.path().join("nope").display().to_string();
        assert!(matches!(list(&roots, Some(&missing), &PageRequest::first()), Err(FilesError::NotFound)));
        assert!(matches!(list(&[], None, &PageRequest::first()), Err(FilesError::NoRoots)));
    }
}
