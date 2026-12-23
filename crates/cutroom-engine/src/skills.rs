//! The merged skills folder for `SCARLET_SKILLS_SEED` (build plan C8).
//!
//! The variable replaces the engine's seed folder instead of adding to it (`apps/server/src/cli.ts:134-141`), and the
//! seeder takes only regular single-link files (`apps/server/src/services/skillSeed.ts:123-141`). So at each start
//! `cutroom` copies Scarlet's `skills/` and ours into one fresh folder of plain copies and points the engine at it.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

/// Copies `scarlet` and then `ours` (when given) into `out`, replacing what was there. A skill of ours with the same
/// folder name as one of Scarlet's replaces it. Symbolic links are skipped. Blocking: call from a blocking task.
///
/// # Errors
/// Any I/O error, with the path in its message.
pub fn build_seed(scarlet: &Path, ours: Option<&Path>, out: &Path) -> io::Result<()> {
    let staging = staging_path(out);
    if staging.exists() {
        fs::remove_dir_all(&staging).map_err(|e| with_path(&staging, &e))?;
    }
    fs::create_dir_all(&staging).map_err(|e| with_path(&staging, &e))?;
    copy_tree(scarlet, &staging)?;
    if let Some(ours) = ours {
        for entry in fs::read_dir(ours).map_err(|e| with_path(ours, &e))? {
            let entry = entry.map_err(|e| with_path(ours, &e))?;
            let target = staging.join(entry.file_name());
            if entry.file_type().map_err(|e| with_path(&entry.path(), &e))?.is_dir() && target.exists() {
                fs::remove_dir_all(&target).map_err(|e| with_path(&target, &e))?;
            }
        }
        copy_tree(ours, &staging)?;
    }
    if out.exists() {
        fs::remove_dir_all(out).map_err(|e| with_path(out, &e))?;
    }
    fs::rename(&staging, out).map_err(|e| with_path(out, &e))
}

fn staging_path(out: &Path) -> PathBuf {
    let mut name = out.file_name().map(std::ffi::OsStr::to_os_string).unwrap_or_default();
    name.push(".new");
    out.with_file_name(name)
}

fn copy_tree(from: &Path, to: &Path) -> io::Result<()> {
    for entry in fs::read_dir(from).map_err(|e| with_path(from, &e))? {
        let entry = entry.map_err(|e| with_path(from, &e))?;
        let kind = entry.file_type().map_err(|e| with_path(&entry.path(), &e))?;
        let target = to.join(entry.file_name());
        if kind.is_dir() {
            fs::create_dir_all(&target).map_err(|e| with_path(&target, &e))?;
            copy_tree(&entry.path(), &target)?;
        } else if kind.is_file() {
            fs::copy(entry.path(), &target).map_err(|e| with_path(&target, &e))?;
        }
    }
    Ok(())
}

fn with_path(path: &Path, e: &io::Error) -> io::Error {
    io::Error::new(e.kind(), format!("{}: {e}", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write(path: &Path, text: &str) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }

    #[test]
    fn merges_copies_and_ours_win() {
        let dir = tempfile::tempdir().unwrap();
        let scarlet = dir.path().join("scarlet");
        let ours = dir.path().join("ours");
        let out = dir.path().join("seed");
        write(&scarlet.join("rough-cut/SKILL.md"), "scarlet rough cut");
        write(&scarlet.join("shared/SKILL.md"), "scarlet version");
        write(&scarlet.join("shared/extra.md"), "only in scarlet's copy");
        write(&scarlet.join("README.md"), "readme");
        write(&ours.join("family-film/SKILL.md"), "ours");
        write(&ours.join("shared/SKILL.md"), "our version");
        std::os::unix::fs::symlink(scarlet.join("README.md"), scarlet.join("link.md")).unwrap();
        write(&out.join("stale/SKILL.md"), "left from last start");

        build_seed(&scarlet, Some(&ours), &out).unwrap();

        assert_eq!(fs::read_to_string(out.join("rough-cut/SKILL.md")).unwrap(), "scarlet rough cut");
        assert_eq!(fs::read_to_string(out.join("family-film/SKILL.md")).unwrap(), "ours");
        assert_eq!(fs::read_to_string(out.join("shared/SKILL.md")).unwrap(), "our version");
        assert!(!out.join("shared/extra.md").exists());
        assert!(out.join("README.md").is_file());
        assert!(!out.join("link.md").exists());
        assert!(!out.join("stale").exists());
        assert!(!fs::symlink_metadata(out.join("family-film/SKILL.md")).unwrap().file_type().is_symlink());
    }
}
