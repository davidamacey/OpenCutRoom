//! Child-process plumbing shared by the engine and assistant-host supervisors: bounded log forwarding, a process group
//! of its own for each child, and the graceful stop (close stdin, then SIGTERM to the group, then kill the group).
//!
//! On Unix each child leads its own process group, so the stop (and the desktop's crash watcher) reaches the Claude
//! Code sessions and Chrome the child started. On Windows children start without a console window and stop when
//! their stdin closes, then by `TerminateProcess`.

use std::process::ExitStatus;
use std::time::Duration;

use futures_util::StreamExt;
use tokio::io::AsyncRead;
use tokio::process::{Child, ChildStdin, Command};
use tokio::task::JoinHandle;
use tokio_util::codec::{FramedRead, LinesCodec, LinesCodecError};

/// Longest child output line forwarded to the log; longer lines are dropped with a warning.
pub const MAX_LINE: usize = 16 * 1024;

/// Reads `reader` line by line until it closes, handing each line to `on_line`. Memory per line is bounded.
pub fn read_lines<R, F>(reader: R, name: &'static str, mut on_line: F) -> JoinHandle<()>
where
    R: AsyncRead + Unpin + Send + 'static,
    F: FnMut(String) + Send + 'static,
{
    tokio::spawn(async move {
        let mut lines = FramedRead::new(reader, LinesCodec::new_with_max_length(MAX_LINE));
        while let Some(line) = lines.next().await {
            match line {
                Ok(line) => on_line(line),
                Err(LinesCodecError::MaxLineLengthExceeded) => {
                    tracing::warn!(target: "child", child = name, "dropped an output line longer than {MAX_LINE} bytes");
                }
                Err(LinesCodecError::Io(e)) => {
                    tracing::warn!(target: "child", child = name, error = %e, "output stopped");
                    break;
                }
            }
        }
    })
}

/// Forwards every line of `reader` to the log.
pub fn log_lines<R>(reader: R, name: &'static str) -> JoinHandle<()>
where
    R: AsyncRead + Unpin + Send + 'static,
{
    read_lines(reader, name, move |line| tracing::info!(target: "child", child = name, "{line}"))
}

/// `CREATE_NO_WINDOW`: a child of the desktop app opens no console window.
#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// Starts `cmd`'s child in a process group of its own (Unix) or without a console window (Windows).
pub fn isolate(cmd: &mut Command) {
    #[cfg(unix)]
    cmd.process_group(0);
    #[cfg(windows)]
    cmd.creation_flags(CREATE_NO_WINDOW);
}

/// Signals the process group `group` leads (see [`isolate`]); a group that is already empty is no error.
#[cfg(unix)]
fn signal_group(group: Option<u32>, signal: nix::sys::signal::Signal, name: &'static str) {
    use nix::errno::Errno;
    use nix::unistd::Pid;
    let Some(pid) = group.and_then(|p| i32::try_from(p).ok()) else { return };
    match nix::sys::signal::killpg(Pid::from_raw(pid), signal) {
        Ok(()) | Err(Errno::ESRCH) => {}
        Err(e) => tracing::warn!(child = name, error = %e, ?signal, "could not signal the process group"),
    }
}

/// Stops a child: closes its stdin first when given (Scarlet's `--solo` engine and the assistant host stop on that),
/// then SIGTERM to its process group, then SIGKILL to the group, waiting up to `grace` after each of the first two.
/// Whatever is left in the group once the child is gone is killed too. Windows has no SIGTERM: after the stdin close
/// it kills the child.
pub async fn stop(
    child: &mut Child,
    stdin: Option<ChildStdin>,
    grace: Duration,
    name: &'static str,
) -> Option<ExitStatus> {
    // Read now: once the child is reaped its id is gone, and the group may still hold its children.
    #[cfg(unix)]
    let group = child.id();
    let mut status = None;
    if let Some(stdin) = stdin {
        drop(stdin);
        status = tokio::time::timeout(grace, child.wait()).await.ok().and_then(Result::ok);
    }
    #[cfg(unix)]
    if status.is_none() {
        signal_group(group, nix::sys::signal::Signal::SIGTERM, name);
        status = tokio::time::timeout(grace, child.wait()).await.ok().and_then(Result::ok);
    }
    #[cfg(unix)]
    signal_group(group, nix::sys::signal::Signal::SIGKILL, name);
    if status.is_some() {
        return status;
    }
    tracing::warn!(child = name, "did not stop in time; killing it");
    if let Err(e) = child.kill().await {
        tracing::warn!(child = name, error = %e, "could not kill");
    }
    child.wait().await.ok()
}
