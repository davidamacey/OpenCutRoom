//! Helpers for tests in this workspace, behind the `test-support` feature.

use std::io;
use std::os::unix::fs::PermissionsExt as _;
use std::path::Path;
use std::time::Duration;

/// The argument the probe in [`write_program`] runs the script with; the line it adds answers it and exits.
const PROBE: &str = "--test-support-probe";

/// Writes the shell `script` (starting with its `#!` line) to `path` as an executable and returns once it can be run.
///
/// A test that forks while this one writes the file hands its child a copy of the open file, kept until the child
/// starts its own program; running the script in that moment fails with "text file busy" (`ETXTBSY`). So the script is
/// run here until that error stops; as the write handle is closed by then, no new copy can appear. A line added after
/// the `#!` line makes that run exit at once, so the script's own work never runs for it.
///
/// # Errors
/// When the file cannot be written, or is still busy after a second.
pub fn write_program(path: &Path, script: &str) -> io::Result<()> {
    const TEXT_FILE_BUSY: i32 = 26;
    let (shebang, body) = script.split_once('\n').unwrap_or((script, ""));
    std::fs::write(path, format!("{shebang}\n[ \"$1\" = \"{PROBE}\" ] && exit 0\n{body}"))?;
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755))?;
    for _ in 0..100 {
        match std::process::Command::new(path).arg(PROBE).output() {
            Err(error) if error.raw_os_error() == Some(TEXT_FILE_BUSY) => std::thread::sleep(Duration::from_millis(10)),
            _ => return Ok(()),
        }
    }
    Err(io::Error::other(format!("{} stayed busy", path.display())))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writes_a_program_that_runs() -> io::Result<()> {
        let dir = tempfile::tempdir()?;
        let program = dir.path().join("hello");
        write_program(&program, "#!/bin/sh\necho hi > \"$(dirname \"$0\")/ran\"\necho hi\n")?;
        assert!(!dir.path().join("ran").exists(), "the probe ran the script's own work");
        let out = std::process::Command::new(&program).output()?;
        assert_eq!(out.stdout, b"hi\n");
        Ok(())
    }
}
