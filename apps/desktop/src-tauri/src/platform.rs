//! Everything that differs between Linux, macOS and Windows.
//!
//! [`Os`] holds the differences that are only data and takes the system as a value, so all three answers are tested
//! on any of them. Calls into the system are behind `cfg(target_os)` below it.

use std::ffi::OsString;
use std::io;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};

/// Where assistant programs are installed under the home folder on Linux and macOS.
const UNIX_HOME_TOOLS: [&str; 7] =
    [".local/bin", ".claude/local", ".npm-global/bin", ".volta/bin", ".bun/bin", ".local/share/pnpm", ".opencode/bin"];
const UNIX_SYSTEM_TOOLS: [&str; 4] = ["/usr/local/bin", "/opt/homebrew/bin", "/usr/bin", "/bin"];

// The Windows folders are the ones Scarlet's desktop app searches (`apps/desktop/src-tauri/src/util.rs`, v0.1.1683).
const WINDOWS_HOME_TOOLS: [&[&str]; 5] =
    [&[".local", "bin"], &[".claude", "local"], &[".codex", "bin"], &[".opencode", "bin"], &[".bun", "bin"]];
const WINDOWS_LOCAL_APP_TOOLS: [&[&str]; 7] = [
    &["agy", "bin"],
    &["antigravity-cli", "bin"],
    &["Programs", "OpenAI", "Codex", "bin"],
    &["Microsoft", "WinGet", "Links"],
    &["pnpm"],
    &["Programs", "nodejs"],
    &["Volta", "bin"],
];

fn under(root: &Path, parts: &[&str]) -> PathBuf {
    parts.iter().fold(root.to_path_buf(), |path, part| path.join(part))
}

/// The systems the app is built for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Os {
    /// Linux (deb, `AppImage`).
    Linux,
    /// macOS (.app, dmg).
    Mac,
    /// Windows (NSIS, MSI).
    Windows,
}

impl Os {
    /// The system this program was built for.
    pub const CURRENT: Self = if cfg!(target_os = "windows") {
        Self::Windows
    } else if cfg!(target_os = "macos") {
        Self::Mac
    } else {
        Self::Linux
    };

    /// The file name of a bundled program.
    #[must_use]
    pub fn program(self, name: &str) -> String {
        match self {
            Self::Windows => format!("{name}.exe"),
            Self::Linux | Self::Mac => name.to_owned(),
        }
    }

    /// Whether Tauri puts the bundled programs beside the app's own program. Linux keeps them in the resource folder,
    /// as Scarlet's `.deb` does, so nothing generic lands in `/usr/bin`.
    #[must_use]
    pub fn programs_beside_app(self) -> bool {
        self != Self::Linux
    }

    /// The headless browser's folder in the resources.
    #[must_use]
    pub fn browser_folder(self) -> &'static str {
        match self {
            // Signing treats a folder named after its program as a bundle of its own, hence the other name.
            Self::Mac => "browser",
            Self::Linux | Self::Windows => "chrome-headless-shell",
        }
    }

    /// Whether copy and paste reach a web page only through an Edit menu.
    #[must_use]
    pub fn needs_edit_menu(self) -> bool {
        self == Self::Mac
    }

    /// The bundled programs the app cannot do without. Linux takes ffmpeg from the distribution, and only macOS and
    /// Windows have the frame renderer.
    #[must_use]
    pub fn programs(self) -> &'static [&'static str] {
        match self {
            Self::Linux => &["scarlet-engine", "scarlet-net", "cutroom-node", "cutroom", "whisper-cli"],
            Self::Mac | Self::Windows => &[
                "scarlet-engine",
                "scarlet-net",
                "scarlet-frames",
                "cutroom-node",
                "cutroom",
                "ffmpeg",
                "ffprobe",
                "whisper-cli",
            ],
        }
    }

    /// Where the log files go (<https://v2.tauri.app/plugin/logging/>, the plugin's log folders).
    #[must_use]
    pub fn log_dir(self, home: &Path, data_local: &Path, identifier: &str) -> PathBuf {
        match self {
            Self::Mac => home.join("Library").join("Logs").join(identifier),
            Self::Linux | Self::Windows => data_local.join(identifier).join("logs"),
        }
    }

    /// Whether a second launch is caught by the single-instance plugin. macOS keeps one instance of an app itself,
    /// and the plugin has crashed an app there at launch.
    #[must_use]
    pub fn single_instance_plugin(self) -> bool {
        self != Self::Mac
    }

    /// Where assistant programs and Node are commonly installed, in search order. `node_bins` are nvm's.
    #[must_use]
    pub fn tool_dirs(self, home: &Path, node_bins: &[PathBuf], get: impl Fn(&str) -> Option<OsString>) -> Vec<PathBuf> {
        match self {
            Self::Linux | Self::Mac => UNIX_HOME_TOOLS
                .iter()
                .map(|dir| home.join(dir))
                .chain(node_bins.iter().cloned())
                .chain(UNIX_SYSTEM_TOOLS.iter().map(PathBuf::from))
                .collect(),
            Self::Windows => {
                let folder = |name: &str| get(name).filter(|v| !v.is_empty()).map(PathBuf::from);
                let mut dirs: Vec<PathBuf> = WINDOWS_HOME_TOOLS.iter().map(|parts| under(home, parts)).collect();
                if let Some(roaming) = folder("APPDATA") {
                    dirs.push(roaming.join("npm"));
                }
                if let Some(local) = folder("LOCALAPPDATA") {
                    dirs.extend(WINDOWS_LOCAL_APP_TOOLS.iter().map(|parts| under(&local, parts)));
                }
                dirs.extend(node_bins.iter().cloned());
                if let Some(programs) = folder("ProgramFiles") {
                    dirs.push(programs.join("nodejs"));
                }
                dirs
            }
        }
    }

    /// Whether these arguments are the engine calling its transcription adapter: the `transcribe` subcommand, or
    /// whisper.cpp's flags without one, as `cutroom` reads them.
    #[must_use]
    pub fn is_adapter_call(self, args: &[OsString]) -> bool {
        let Some(first) = args.first().and_then(|first| first.to_str()) else {
            return false;
        };
        // Finder can start a program with a process serial number.
        let from_finder = self == Self::Mac && first.starts_with("-psn_");
        first == "transcribe" || (first.starts_with('-') && first != crate::env::READY && !from_finder)
    }
}

/// Runs `command` in this program's place. Linux and macOS become it, and this only returns when that failed.
///
/// # Errors
/// When the program cannot be started.
#[cfg(not(target_os = "windows"))]
pub fn hand_over(mut command: Command) -> io::Result<ExitCode> {
    use std::os::unix::process::CommandExt as _;
    Err(command.exec())
}

/// Runs `command` in this program's place. Windows cannot become another program, so this waits for it and gives
/// back its exit code.
///
/// # Errors
/// When the program cannot be started.
#[cfg(target_os = "windows")]
pub fn hand_over(mut command: Command) -> io::Result<ExitCode> {
    use std::os::windows::process::CommandExt as _;
    // Without this a console program started by a window program opens a console window.
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let status = command.creation_flags(CREATE_NO_WINDOW).status()?;
    Ok(status.code().and_then(|code| u8::try_from(code).ok()).map_or(ExitCode::FAILURE, ExitCode::from))
}

/// Waits for a logout, a closed terminal or Ctrl+C. Without this the process would end at once and leave the
/// assistant host running.
///
/// # Errors
/// When a signal cannot be watched.
#[cfg(not(target_os = "windows"))]
pub async fn exit_signal() -> io::Result<()> {
    use tokio::signal::unix::{SignalKind, signal};

    let mut interrupt = signal(SignalKind::interrupt())?;
    let mut terminate = signal(SignalKind::terminate())?;
    let mut hangup = signal(SignalKind::hangup())?;
    tokio::select! {
        _ = interrupt.recv() => {}
        _ = terminate.recv() => {}
        _ = hangup.recv() => {}
    }
    Ok(())
}

/// Never returns: a window program gets no console signals, and [`contain_from_start`] ends its children however it
/// ends.
///
/// # Errors
/// Never.
#[cfg(target_os = "windows")]
pub async fn exit_signal() -> io::Result<()> {
    std::future::pending().await
}

/// Windows: makes every program this process and its children start end with it, also after a crash, through a job
/// object that closes with it (<https://learn.microsoft.com/en-us/windows/win32/procthread/job-objects>). Called
/// first, so the restarted program and the transcription adapter are inside.
///
/// # Errors
/// When the job cannot be made or joined.
#[cfg(target_os = "windows")]
pub fn contain_from_start() -> Result<(), win32job::JobError> {
    let mut limits = win32job::ExtendedLimitInfo::new();
    // Breakaway lets `opener_command` leave the job.
    limits.limit_kill_on_job_close().limit_breakaway_ok();
    let job = win32job::Job::create_with_limit_info(&limits)?;
    job.assign_current_process()?;
    // The handle stays open as long as this process lives; Windows closes it then, which ends the whole job.
    let _ = job.into_handle();
    Ok(())
}

/// Linux and macOS (where nothing is needed from the start, unlike Windows' job object): makes the app lead a process group that a small watcher ends once the app has ended, however it
/// ended. Called by the process that stays, after its last restart: the watcher's pipe closes on `exec`.
///
/// # Errors
/// Any I/O error.
#[cfg(not(target_os = "windows"))]
pub fn contain_app_children() -> io::Result<()> {
    use std::io::IsTerminal as _;

    use nix::errno::Errno;
    use nix::unistd::{Pid, setpgid};

    // In a terminal Ctrl+C reaches the whole group already; leaving it would cut the app off from the keyboard.
    if io::stdin().is_terminal() {
        return Ok(());
    }
    match setpgid(Pid::from_raw(0), Pid::from_raw(0)) {
        // `EPERM`: a session leader, which leads its group already.
        Ok(()) | Err(Errno::EPERM) => {}
        Err(error) => return Err(error.into()),
    }
    // Held open until this process ends; the pipe closes then.
    std::mem::forget(watch_group(std::process::id())?);
    Ok(())
}

/// Nothing to do on Windows: the job object of [`contain_from_start`] covers it.
///
/// # Errors
/// Never.
#[cfg(target_os = "windows")]
pub fn contain_app_children() -> io::Result<()> {
    Ok(())
}

/// Ends the process group `leader` leads once the returned pipe closes.
#[cfg(not(target_os = "windows"))]
fn watch_group(leader: u32) -> io::Result<std::process::ChildStdin> {
    use std::os::unix::process::CommandExt as _;
    use std::process::Stdio;

    // Waits for the pipe to close, asks the group to end and, after five seconds, ends what is left.
    const SCRIPT: &str = r#"read -r _
kill -s TERM -- "-$1" 2>/dev/null
for _ in 1 2 3 4 5; do
    kill -s 0 -- "-$1" 2>/dev/null || exit 0
    sleep 1
done
kill -s KILL -- "-$1" 2>/dev/null"#;
    let mut watcher = Command::new("/bin/sh")
        .args(["-c", SCRIPT, "watcher", &leader.to_string()])
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        // A group of its own: it must outlive the one it ends.
        .process_group(0)
        .spawn()?;
    watcher.stdin.take().ok_or_else(|| io::Error::other("no pipe to the watcher"))
}

/// The command that opens `target` (a link, file or folder) so that what it starts does not end with the app: here
/// outside the app's process group. macOS has none: `open` asks the system to start the program, which is then no
/// child of the app, so the ordinary opener serves there.
#[cfg(target_os = "linux")]
#[must_use]
pub fn opener_command(target: &str) -> Command {
    use std::os::unix::process::CommandExt as _;
    let mut command = Command::new("xdg-open");
    command.arg(target).process_group(0);
    command
}

/// The command that opens `target` (a link, file or folder) so that what it starts does not end with the app: here
/// outside the app's job.
#[cfg(target_os = "windows")]
#[must_use]
pub fn opener_command(target: &str) -> Command {
    use std::os::windows::process::CommandExt as _;
    const CREATE_BREAKAWAY_FROM_JOB: u32 = 0x0100_0000;
    let windows = std::env::var_os("SystemRoot").map_or_else(|| PathBuf::from(r"C:\Windows"), PathBuf::from);
    let mut command = Command::new(windows.join("System32").join("rundll32.exe"));
    command.args(["url.dll,FileProtocolHandler", target]).creation_flags(CREATE_BREAKAWAY_FROM_JOB);
    command
}

/// Leaves `folder` to its owner alone (mode 0700): the suite keys and the engine's token are in it. Applied at each
/// start, so an earlier install is changed too.
///
/// # Errors
/// When the mode cannot be set, for example on a disk that has none.
#[cfg(not(target_os = "windows"))]
pub fn keep_private(folder: &Path) -> io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(folder, std::fs::Permissions::from_mode(0o700))
}

/// Nothing to do: the per-user data folder's ACL already gives only its owner access.
///
/// # Errors
/// Never.
#[cfg(target_os = "windows")]
pub fn keep_private(_folder: &Path) -> io::Result<()> {
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALL: [Os; 3] = [Os::Linux, Os::Mac, Os::Windows];

    fn args(args: &[&str]) -> Vec<OsString> {
        args.iter().map(OsString::from).collect()
    }

    #[test]
    fn only_windows_programs_end_in_exe() {
        assert_eq!(ALL.map(|os| os.program("cutroom")), ["cutroom", "cutroom", "cutroom.exe"]);
    }

    #[test]
    fn bundle_shape_per_system() {
        assert_eq!(ALL.map(Os::programs_beside_app), [false, true, true]);
        assert_eq!(ALL.map(Os::browser_folder), ["chrome-headless-shell", "browser", "chrome-headless-shell"]);
        assert_eq!(ALL.map(Os::needs_edit_menu), [false, true, false]);
    }

    #[test]
    fn every_system_names_the_programs_it_cannot_do_without() {
        for os in ALL {
            for name in ["scarlet-engine", "scarlet-net", "cutroom-node", "cutroom", "whisper-cli"] {
                assert!(os.programs().contains(&name), "{os:?} {name}");
            }
        }
        for name in ["ffmpeg", "ffprobe", "scarlet-frames"] {
            assert!(!Os::Linux.programs().contains(&name), "{name}");
            assert!(Os::Mac.programs().contains(&name) && Os::Windows.programs().contains(&name), "{name}");
        }
    }

    #[test]
    fn logs_go_where_each_system_keeps_them() {
        let (home, local) = (Path::new("/h"), Path::new("/h/local"));
        assert_eq!(Os::Linux.log_dir(home, local, "id"), Path::new("/h/local/id/logs"));
        assert_eq!(Os::Windows.log_dir(home, local, "id"), Path::new("/h/local/id/logs"));
        assert_eq!(Os::Mac.log_dir(home, local, "id"), Path::new("/h/Library/Logs/id"));
    }

    #[test]
    fn mac_leaves_single_instance_to_the_system() {
        assert_eq!(ALL.map(Os::single_instance_plugin), [true, false, true]);
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn linux_opens_links_in_a_group_of_their_own() {
        let command = opener_command("https://example.org/");
        assert_eq!(command.get_program(), "xdg-open");
        assert_eq!(command.get_args().collect::<Vec<_>>(), ["https://example.org/"]);
    }

    #[cfg(not(target_os = "windows"))]
    #[test]
    fn the_watcher_ends_the_group_when_its_pipe_closes() {
        use std::os::unix::process::CommandExt as _;
        use std::time::{Duration, Instant};

        let mut leader = Command::new("sleep").arg("30").process_group(0).spawn().unwrap();
        let pipe = watch_group(leader.id()).unwrap();
        std::thread::sleep(Duration::from_millis(300));
        assert!(leader.try_wait().unwrap().is_none(), "ended while the pipe was open");
        drop(pipe);
        let deadline = Instant::now() + Duration::from_secs(5);
        while leader.try_wait().unwrap().is_none() && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(50));
        }
        let ended = leader.try_wait().unwrap().is_some();
        if !ended {
            leader.kill().unwrap();
            leader.wait().unwrap();
        }
        assert!(ended, "the group outlived its pipe");
    }

    #[test]
    fn unix_tool_folders_are_the_home_ones_then_node_then_the_systems() {
        let node = [PathBuf::from("/h/.nvm/versions/node/v24.0.0/bin")];
        for os in [Os::Linux, Os::Mac] {
            let dirs = os.tool_dirs(Path::new("/h"), &node, |_| None);
            let at = |path: &str| dirs.iter().position(|d| d == Path::new(path)).unwrap_or(usize::MAX);
            assert!(at("/h/.local/bin") < at("/h/.nvm/versions/node/v24.0.0/bin"), "{dirs:?}");
            assert!(at("/h/.nvm/versions/node/v24.0.0/bin") < at("/usr/local/bin"), "{dirs:?}");
            assert!(at("/usr/local/bin") < at("/usr/bin"), "{dirs:?}");
            assert!(dirs.contains(&PathBuf::from("/h/.claude/local")), "{dirs:?}");
        }
    }

    #[test]
    fn windows_tool_folders_come_from_the_profile_variables() {
        let home = Path::new("profile");
        let dirs = Os::Windows.tool_dirs(home, &[], |key| match key {
            "APPDATA" => Some("roaming".into()),
            "LOCALAPPDATA" => Some("local".into()),
            "ProgramFiles" => Some("programs".into()),
            _ => None,
        });
        for expected in [
            home.join(".local").join("bin"),
            Path::new("roaming").join("npm"),
            Path::new("local").join("Microsoft").join("WinGet").join("Links"),
            Path::new("local").join("pnpm"),
            Path::new("programs").join("nodejs"),
        ] {
            assert!(dirs.contains(&expected), "{expected:?} missing from {dirs:?}");
        }
        assert!(!dirs.iter().any(|d| d.starts_with("/usr")), "{dirs:?}");
        let bare = Os::Windows.tool_dirs(home, &[], |_| None);
        assert!(bare.iter().all(|d| d.starts_with(home)), "{bare:?}");
    }

    #[cfg(not(target_os = "windows"))]
    #[test]
    fn a_program_that_cannot_start_is_an_error() {
        assert!(hand_over(Command::new("/nonexistent/cutroom")).is_err());
    }

    #[cfg(not(target_os = "windows"))]
    #[tokio::test]
    async fn a_hangup_is_an_exit_signal() {
        let mut waiting = std::pin::pin!(exit_signal());
        // The first poll registers the handlers; only then is the signal safe to send.
        let early = tokio::time::timeout(std::time::Duration::from_millis(50), waiting.as_mut()).await;
        assert!(early.is_err(), "{early:?}");
        let sent = Command::new("kill").args(["-HUP", &std::process::id().to_string()]).status().unwrap();
        assert!(sent.success());
        let got = tokio::time::timeout(std::time::Duration::from_secs(5), waiting).await;
        assert!(matches!(got, Ok(Ok(()))), "{got:?}");
    }

    #[test]
    fn adapter_calls_are_the_subcommand_or_bare_whisper_flags() {
        for os in ALL {
            assert!(os.is_adapter_call(&args(&["transcribe", "-f", "a.wav"])));
            assert!(os.is_adapter_call(&args(&["-m", "t.json", "-f", "a.wav", "-of", "a"])));
            assert!(!os.is_adapter_call(&args(&[])));
            assert!(!os.is_adapter_call(&args(&["film.mp4"])));
            assert!(!os.is_adapter_call(&args(&[crate::env::READY])));
        }
        // Finder can pass a process serial number.
        assert!(!Os::Mac.is_adapter_call(&args(&["-psn_0_12345"])));
    }

    #[cfg(not(target_os = "windows"))]
    #[test]
    fn the_data_folder_is_the_users_alone() {
        use std::os::unix::fs::PermissionsExt;
        let data = std::env::temp_dir().join(format!("opencutroom-private-{}", std::process::id()));
        std::fs::create_dir_all(&data).unwrap();
        // As an install from before this rule left it.
        std::fs::set_permissions(&data, std::fs::Permissions::from_mode(0o755)).unwrap();
        keep_private(&data).unwrap();
        assert_eq!(std::fs::metadata(&data).unwrap().permissions().mode() & 0o777, 0o700);
        std::fs::remove_dir_all(&data).unwrap();
    }
}
