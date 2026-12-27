//! The environment the app's children inherit: the engine, the assistant host and the user's own assistant programs.
//! A program started from a desktop menu gets a short `PATH` and none of what a shell adds.

use std::ffi::OsString;
use std::path::{Path, PathBuf};

use crate::platform::Os;

/// The hidden argument of the restarted program.
pub const READY: &str = "--environment-ready";

/// What the changes are computed from.
#[derive(Debug, Clone, Copy)]
pub struct Host<'a> {
    /// The system the app runs on.
    pub os: Os,
    /// The user's home.
    pub home: &'a Path,
    /// The bundled programs.
    pub bin_dir: &'a Path,
    /// The bundled headless browser, when it is there.
    pub chrome: Option<&'a Path>,
    /// `bin` folders of the Node versions nvm installed, newest first.
    pub node_bins: &'a [PathBuf],
}

/// Variables to set and to remove.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Changes {
    /// Name and new value.
    pub set: Vec<(&'static str, OsString)>,
    /// Names to take out.
    pub remove: Vec<&'static str>,
}

/// The changes to the environment read through `get`.
#[must_use]
pub fn changes(host: Host<'_>, get: impl Fn(&str) -> Option<OsString>) -> Changes {
    let mut changes = Changes {
        set: vec![
            ("PATH", search_path(host, &get)),
            ("DISABLE_TELEMETRY", "1".into()),
            ("DISABLE_ERROR_REPORTING", "1".into()),
        ],
        // A Claude Code session's markers, and variables that would point the engine or host somewhere else.
        remove: vec![
            "CLAUDECODE",
            "CLAUDE_CODE_ENTRYPOINT",
            "SCARLET_SERVER",
            "SCARLET_TOKEN",
            "SCARLET_DATA",
            "SCARLET_HOME",
        ],
    };
    let defaults: [(&'static str, Option<OsString>); 3] = [
        ("SCARLET_BIN_DIR", Some(host.bin_dir.into())),
        ("SCARLET_CHROME", host.chrome.map(Into::into)),
        // Node's four default threads make a playing video queue behind every other file read.
        ("UV_THREADPOOL_SIZE", Some("16".into())),
    ];
    for (name, value) in defaults {
        if let Some(value) = value.filter(|_| get(name).is_none_or(|v| v.is_empty())) {
            changes.set.push((name, value));
        }
    }
    changes
}

/// The user's `PATH`, then where assistant programs are commonly installed, then the bundled programs.
fn search_path(host: Host<'_>, get: &impl Fn(&str) -> Option<OsString>) -> OsString {
    let current = get("PATH").unwrap_or_default();
    let mut dirs: Vec<PathBuf> = Vec::new();
    for dir in std::env::split_paths(&current)
        .chain(host.os.tool_dirs(host.home, host.node_bins, get))
        .chain([host.bin_dir.to_path_buf()])
    {
        if !dir.as_os_str().is_empty() && !dirs.contains(&dir) {
            dirs.push(dir);
        }
    }
    // Only a folder name holding the separator makes this fail; the user's own PATH is the safe answer then.
    std::env::join_paths(dirs).unwrap_or(current)
}

/// The `bin` folders under nvm's `versions/node`, newest version first. Folders not named like `v24.1.0` are skipped.
#[must_use]
pub fn newest_node_bins(versions: &Path) -> Vec<PathBuf> {
    let number =
        |name: &str| -> Option<Vec<u64>> { name.strip_prefix('v')?.split('.').map(|part| part.parse().ok()).collect() };
    let Ok(entries) = std::fs::read_dir(versions) else {
        return Vec::new();
    };
    let mut found: Vec<(Vec<u64>, PathBuf)> = entries
        .flatten()
        .filter_map(|entry| Some((number(entry.file_name().to_str()?)?, entry.path().join("bin"))))
        .filter(|(_, bin)| bin.is_dir())
        .collect();
    found.sort_by(|a, b| b.0.cmp(&a.0));
    found.into_iter().map(|(_, bin)| bin).collect()
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use super::*;

    fn run(env: &[(&str, &str)], chrome: Option<&Path>) -> Changes {
        let env: HashMap<&str, OsString> = env.iter().map(|(k, v)| (*k, (*v).into())).collect();
        let node_bins = [PathBuf::from("/h/.nvm/versions/node/v24.0.0/bin")];
        let host = Host {
            os: Os::Linux,
            home: Path::new("/h"),
            bin_dir: Path::new("/res/bin"),
            chrome,
            node_bins: &node_bins,
        };
        changes(host, |k| env.get(k).cloned())
    }

    fn set<'a>(changes: &'a Changes, name: &str) -> Option<&'a str> {
        changes.set.iter().find(|(k, _)| *k == name).and_then(|(_, v)| v.to_str())
    }

    #[test]
    fn path_keeps_the_users_order_then_adds_tool_folders_and_ours_last() {
        let c = run(&[("PATH", "/first:/usr/bin")], None);
        let path: Vec<&str> = set(&c, "PATH").unwrap().split(':').collect();
        assert_eq!(&path[..3], ["/first", "/usr/bin", "/h/.local/bin"]);
        for dir in ["/h/.claude/local", "/h/.nvm/versions/node/v24.0.0/bin", "/usr/local/bin", "/opt/homebrew/bin"] {
            assert!(path.contains(&dir), "{dir} missing from {path:?}");
        }
        assert_eq!(path.last(), Some(&"/res/bin"));
        assert_eq!(path.iter().filter(|p| **p == "/usr/bin").count(), 1);
    }

    #[test]
    fn sets_defaults_and_keeps_what_the_user_chose() {
        let chrome = Path::new("/res/chrome-headless-shell/chrome-headless-shell");
        let c = run(&[], Some(chrome));
        assert_eq!(set(&c, "SCARLET_CHROME"), chrome.to_str());
        assert_eq!(set(&c, "SCARLET_BIN_DIR"), Some("/res/bin"));
        assert_eq!(set(&c, "UV_THREADPOOL_SIZE"), Some("16"));
        // Unset, Claude Code uses `~/.claude`: the sign-in the user already has (`Mode::Desktop` in cutroom-engine).
        assert_eq!(set(&c, "CLAUDE_CONFIG_DIR"), None);
        assert!(!c.remove.contains(&"CLAUDE_CONFIG_DIR"), "a folder the user chose is kept");
        assert_eq!(set(&c, "DISABLE_TELEMETRY"), Some("1"));
        assert_eq!(set(&c, "DISABLE_ERROR_REPORTING"), Some("1"));
        for name in ["CLAUDECODE", "CLAUDE_CODE_ENTRYPOINT", "SCARLET_SERVER", "SCARLET_TOKEN", "SCARLET_DATA"] {
            assert!(c.remove.contains(&name), "{name}");
        }
        let kept = run(
            &[("SCARLET_CHROME", "/opt/c"), ("UV_THREADPOOL_SIZE", "8"), ("CLAUDE_CONFIG_DIR", "/c")],
            Some(chrome),
        );
        for name in ["SCARLET_CHROME", "UV_THREADPOOL_SIZE", "CLAUDE_CONFIG_DIR"] {
            assert_eq!(set(&kept, name), None, "{name}");
        }
        assert_eq!(set(&run(&[], None), "SCARLET_CHROME"), None);
    }

    #[test]
    fn node_versions_sort_by_number() {
        let root = std::env::temp_dir().join(format!("opencutroom-nvm-{}", std::process::id()));
        for name in ["v9.9.0", "v24.2.0", "v24.10.1", "system"] {
            std::fs::create_dir_all(root.join(name).join("bin")).unwrap();
        }
        let names: Vec<PathBuf> = ["v24.10.1", "v24.2.0", "v9.9.0"].iter().map(|v| root.join(v).join("bin")).collect();
        assert_eq!(newest_node_bins(&root), names);
        assert_eq!(newest_node_bins(&root.join("nothing")), Vec::<PathBuf>::new());
        std::fs::remove_dir_all(&root).unwrap();
    }
}
