//! Export names: safe, dated, and never an existing file or folder.

use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use tokio::fs;

use super::ExportError;

/// Leaves room under the usual 255-byte file name limit for the date, a number and an extension.
const MAX_NAME_BYTES: usize = 180;
const MAX_COPIES: u32 = 999;

/// A project name as one file name: no separators, control or reserved characters, never hidden.
fn safe_name(name: &str) -> String {
    let spaced: String = name
        .chars()
        .map(|c| match c {
            '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|' => ' ',
            c if c.is_control() => ' ',
            c => c,
        })
        .collect();
    let mut out = String::new();
    for word in spaced.split_whitespace() {
        if !out.is_empty() {
            out.push(' ');
        }
        out.push_str(word);
    }
    while out.len() > MAX_NAME_BYTES {
        out.pop();
    }
    let trimmed = out.trim_matches(|c: char| c == '.' || c == ' ');
    if trimmed.is_empty() { "Untitled".to_owned() } else { trimmed.to_owned() }
}

/// `<project name> <YYYY-MM-DD>`.
pub(super) fn dated_stem(project_name: &str, date: &str) -> String {
    format!("{} {date}", safe_name(project_name))
}

/// Today's date where the server runs.
pub(super) fn today() -> String {
    jiff::ZonedDateTime::now().date().to_string()
}

fn numbered(stem: &str, n: u32) -> String {
    if n == 1 { stem.to_owned() } else { format!("{stem} {n}") }
}

/// Claims a name by creating it; false when something is already there.
async fn claim(path: &Path) -> Result<bool, ExportError> {
    match fs::OpenOptions::new().write(true).create_new(true).open(path).await {
        Ok(_) => Ok(true),
        Err(e) if e.kind() == ErrorKind::AlreadyExists => Ok(false),
        Err(e) => Err(ExportError::io("create the film file")(e)),
    }
}

/// Claims `<stem>.mp4` and `<stem>.json` in `dir`, adding " 2", " 3" and so on while taken.
pub(super) async fn reserve_film(dir: &Path, stem: &str) -> Result<(PathBuf, PathBuf), ExportError> {
    for n in 1..=MAX_COPIES {
        let name = numbered(stem, n);
        let film = dir.join(format!("{name}.mp4"));
        let sidecar = dir.join(format!("{name}.json"));
        if !claim(&film).await? {
            continue;
        }
        match claim(&sidecar).await {
            Ok(true) => return Ok((film, sidecar)),
            taken => {
                fs::remove_file(&film).await.map_err(ExportError::io("release a film name"))?;
                taken?;
            }
        }
    }
    Err(ExportError::Invalid(format!("there are already {MAX_COPIES} exports named {stem}")))
}

/// Creates a new folder `<stem>` in `parent`, adding " 2", " 3" and so on while taken.
pub(super) async fn reserve_folder(parent: &Path, stem: &str) -> Result<PathBuf, ExportError> {
    for n in 1..=MAX_COPIES {
        let folder = parent.join(numbered(stem, n));
        match fs::create_dir(&folder).await {
            Ok(()) => return Ok(folder),
            Err(e) if e.kind() == ErrorKind::AlreadyExists => {}
            Err(e) => return Err(ExportError::io("create the handoff folder")(e)),
        }
    }
    Err(ExportError::Invalid(format!("there are already {MAX_COPIES} exports named {stem}")))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::exports::fake::Scratch;

    #[test]
    fn a_name_cannot_leave_its_folder() {
        assert_eq!(safe_name("../../etc/passwd"), "etc passwd");
        assert_eq!(safe_name("a\\b:c*d?e\"f<g>h|i\u{0}j\nk"), "a b c d e f g h i j k");
        assert_eq!(safe_name(" .hidden. "), "hidden");
        assert_eq!(safe_name("..."), "Untitled");
        assert_eq!(safe_name("Été à Nice"), "Été à Nice");
    }

    #[test]
    fn a_long_name_is_cut_between_characters() {
        let name = safe_name(&"é".repeat(200));
        assert_eq!(name, "é".repeat(MAX_NAME_BYTES / 2));
    }

    #[test]
    fn the_stem_carries_the_date() {
        assert_eq!(dated_stem("Lake: 2026", "2026-12-22"), "Lake 2026 2026-12-22");
    }

    #[tokio::test]
    async fn a_film_never_overwrites() {
        let dir = Scratch::new("reserve-film");
        std::fs::write(dir.path().join("Trip.mp4"), b"old").expect("write");
        std::fs::write(dir.path().join("Trip 2.json"), b"old").expect("write");

        let (film, sidecar) = reserve_film(dir.path(), "Trip").await.expect("reserve");

        assert_eq!(film, dir.path().join("Trip 3.mp4"));
        assert_eq!(sidecar, dir.path().join("Trip 3.json"));
        assert_eq!(std::fs::read(dir.path().join("Trip.mp4")).expect("read"), b"old");
        assert!(!dir.path().join("Trip 2.mp4").exists(), "half a claim is released");
    }

    #[tokio::test]
    async fn a_folder_never_reuses_one() {
        let dir = Scratch::new("reserve-folder");
        std::fs::create_dir(dir.path().join("Trip")).expect("mkdir");

        let folder = reserve_folder(dir.path(), "Trip").await.expect("reserve");

        assert_eq!(folder, dir.path().join("Trip 2"));
    }
}
