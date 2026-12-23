//! Child-process plumbing shared by the engine and assistant-host supervisors: bounded log forwarding and the
//! graceful stop (close stdin, then SIGTERM, then kill).

use std::process::ExitStatus;
use std::time::Duration;

use futures_util::StreamExt;
use nix::sys::signal::{Signal, kill};
use nix::unistd::Pid;
use tokio::io::AsyncRead;
use tokio::process::{Child, ChildStdin};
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

/// Stops a child: closes its stdin first when given (Scarlet's `--solo` engine stops on that), then SIGTERM, then
/// SIGKILL, waiting up to `grace` after each of the first two.
pub async fn stop(
    child: &mut Child,
    stdin: Option<ChildStdin>,
    grace: Duration,
    name: &'static str,
) -> Option<ExitStatus> {
    if let Some(stdin) = stdin {
        drop(stdin);
        if let Ok(status) = tokio::time::timeout(grace, child.wait()).await {
            return status.ok();
        }
    }
    if let Some(pid) = child.id().and_then(|p| i32::try_from(p).ok()) {
        if let Err(e) = kill(Pid::from_raw(pid), Signal::SIGTERM) {
            tracing::warn!(child = name, error = %e, "could not send SIGTERM");
        }
        if let Ok(status) = tokio::time::timeout(grace, child.wait()).await {
            return status.ok();
        }
    }
    tracing::warn!(child = name, "did not stop in time; killing it");
    if let Err(e) = child.kill().await {
        tracing::warn!(child = name, error = %e, "could not kill");
    }
    child.wait().await.ok()
}
