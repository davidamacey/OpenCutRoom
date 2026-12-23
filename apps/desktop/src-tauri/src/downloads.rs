//! Where a file saved from the page goes: the Downloads folder, under a name that replaces nothing.

use std::ffi::OsStr;
use std::path::{Path, PathBuf};

/// A path in `folder` for `name` that `taken` does not claim: `clip.srt`, then `clip (2).srt`, and so on.
#[must_use]
pub fn free_path(folder: &Path, name: Option<&OsStr>, taken: impl Fn(&Path) -> bool) -> PathBuf {
    let name = Path::new(name.filter(|n| !n.is_empty()).unwrap_or_else(|| OsStr::new("download")));
    let first = folder.join(name);
    if !taken(&first) {
        return first;
    }
    let stem = name.file_stem().unwrap_or(name.as_os_str());
    let numbered = |n: u32| {
        let mut file = stem.to_os_string();
        file.push(format!(" ({n})"));
        if let Some(extension) = name.extension() {
            file.push(".");
            file.push(extension);
        }
        folder.join(file)
    };
    (2..10_000).map(numbered).find(|path| !taken(path)).unwrap_or_else(|| numbered(10_000))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_taken_name_gets_a_number() {
        let folder = Path::new("/d");
        let taken = |p: &Path| p == Path::new("/d/clip.srt") || p == Path::new("/d/clip (2).srt");
        assert_eq!(free_path(folder, Some("clip.srt".as_ref()), taken), Path::new("/d/clip (3).srt"));
        assert_eq!(free_path(folder, Some("other.vtt".as_ref()), taken), Path::new("/d/other.vtt"));
        assert_eq!(
            free_path(folder, Some("README".as_ref()), |p| p == Path::new("/d/README")),
            Path::new("/d/README (2)")
        );
        assert_eq!(free_path(folder, None, |_| false), Path::new("/d/download"));
    }
}
