//! Removes what a run that was killed left half done in the data folder. A job tidies up after itself when it ends or
//! is stopped; after a SIGKILL, a full memory or a power cut nothing does, and one voice job's copy of a recording can
//! be tens of gigabytes.

use std::path::{Path, PathBuf};

/// Where a voice job keeps its files while it runs, under the data folder. Nothing in it outlives the job.
const SCRATCH: [&str; 2] = ["voice", "work"];
/// Folders under the data folder with one folder per project, into which files are downloaded as `*.part`.
const DOWNLOADS: [&str; 2] = ["imports", "generated"];

/// Removes the leftovers of an earlier run under `data` and says how many. Call it before any job can start: it would
/// take a running job's files. A symbolic link is never followed, and what cannot be removed is logged and left.
pub async fn sweep(data: &Path) -> usize {
    let data = data.to_owned();
    let removed = tokio::task::spawn_blocking(move || sweep_now(&data)).await.unwrap_or_else(|error| {
        tracing::warn!(%error, "the leftovers of the previous run were not removed");
        0
    });
    if removed > 0 {
        tracing::info!(removed, "removed files the previous run left half done");
    }
    removed
}

fn sweep_now(data: &Path) -> usize {
    let scratch = SCRATCH.iter().try_fold(data.to_owned(), |folder, name| real_folder(folder.join(name)));
    let scratch = scratch.map(|folder| entries(&folder)).unwrap_or_default();
    let parts = DOWNLOADS
        .iter()
        .filter_map(|name| real_folder(data.join(name)))
        .flat_map(|folder| entries(&folder))
        .filter_map(real_folder)
        .flat_map(|project| entries(&project))
        .filter(|path| path.extension().is_some_and(|e| e == "part") && !path.is_dir() && !path.is_symlink());
    scratch.into_iter().chain(parts).filter(|path| remove(path)).count()
}

/// `path` when it is a folder and not a link to one.
fn real_folder(path: PathBuf) -> Option<PathBuf> {
    std::fs::symlink_metadata(&path).is_ok_and(|found| found.is_dir()).then_some(path)
}

fn entries(folder: &Path) -> Vec<PathBuf> {
    match std::fs::read_dir(folder) {
        Ok(found) => found.flatten().map(|entry| entry.path()).collect(),
        Err(error) => {
            tracing::warn!(%error, folder = %folder.display(), "could not look for leftovers");
            Vec::new()
        }
    }
}

/// Removes a file, a link itself, or a folder with all in it (`remove_dir_all` follows no link inside).
fn remove(path: &Path) -> bool {
    let removed =
        if real_folder(path.to_owned()).is_some() { std::fs::remove_dir_all(path) } else { std::fs::remove_file(path) };
    if let Err(error) = &removed {
        tracing::warn!(%error, path = %path.display(), "could not remove a leftover");
    }
    removed.is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn put(root: &Path, file: &str) -> PathBuf {
        let path = root.join(file);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, b"x").unwrap();
        path
    }

    #[tokio::test]
    async fn only_unfinished_files_are_removed() {
        let dir = tempfile::tempdir().unwrap();
        let data = dir.path();
        let gone = ["voice/work/.tmpA/source", "voice/work/loose", "imports/p1/a.mp4.part", "generated/p1/0a.part"]
            .map(|file| put(data, file));
        let kept = [
            "voice/previews/a.wav",
            "imports/p1/a.mp4",
            "generated/p1/0a.mp4",
            "films/holiday.part",
            "imports/loose.part",
        ]
        .map(|file| put(data, file));
        assert_eq!(sweep(data).await, 4);
        assert!(gone.iter().all(|path| !path.exists()), "{gone:?}");
        assert!(kept.iter().all(|path| path.exists()), "{kept:?}");
        assert!(data.join("voice/work").is_dir());
        assert_eq!(sweep(data).await, 0);
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn links_are_not_followed() {
        use std::os::unix::fs::symlink;

        let dir = tempfile::tempdir().unwrap();
        let (data, outside) = (dir.path().join("data"), dir.path().join("footage"));
        let footage = ["a.part", "p/b.part", "work/c"].map(|file| put(&outside, file));
        std::fs::create_dir_all(data.join("voice/work")).unwrap();
        std::fs::create_dir_all(data.join("imports/p2")).unwrap();
        symlink(&outside, data.join("voice/work/link")).unwrap();
        symlink(&outside, data.join("imports/p1")).unwrap();
        symlink(outside.join("a.part"), data.join("imports/p2/a.part")).unwrap();
        symlink(&outside, data.join("generated")).unwrap();
        // The link in the scratch folder goes, and nothing behind any of them.
        assert_eq!(sweep(&data).await, 1);
        assert!(!data.join("voice/work/link").is_symlink());
        std::fs::remove_dir_all(data.join("voice")).unwrap();
        symlink(&outside, data.join("voice")).unwrap();
        assert_eq!(sweep(&data).await, 0);
        assert!(footage.iter().all(|path| path.exists()), "{footage:?}");
    }

    #[tokio::test]
    async fn a_new_data_folder_has_nothing_to_remove() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(sweep(&dir.path().join("data")).await, 0);
    }
}
