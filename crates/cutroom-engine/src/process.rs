//! Child-process plumbing shared by the engine and assistant-host supervisors: bounded log forwarding, a process group
//! of its own for each child, and the graceful stop (close stdin, then SIGTERM to the group, then kill the group).
//!
//! On Unix each child leads its own process group, so the stop (and the desktop's crash watcher) reaches the Claude
//! Code sessions and Chrome the child started. On Windows children start without a console window and stop when
//! their stdin closes, then by `TerminateProcess`.

use std::process::ExitStatus;
use std::time::Duration;

use tokio::io::{AsyncBufReadExt, AsyncRead, BufReader};
use tokio::process::{Child, ChildStdin, Command};
use tokio::task::JoinHandle;

/// A run longer than this is healthy: the wait before the next restart starts over.
pub const HEALTHY_RUN: Duration = Duration::from_secs(60);

/// The wait before a child is started again: it doubles from `first` to `max`, and starts over after a healthy run.
#[derive(Clone, Copy, Debug)]
pub struct Backoff {
    first: Duration,
    max: Duration,
    healthy: Duration,
    next: Duration,
}

impl Backoff {
    /// Waits from `first` to `max`; a run longer than `healthy` starts over.
    #[must_use]
    pub fn new(first: Duration, max: Duration, healthy: Duration) -> Self {
        Self { first, max, healthy, next: first }
    }

    /// The next wait is the first one again.
    pub fn reset(&mut self) {
        self.next = self.first;
    }

    /// How long to wait after a run of length `ran` ended.
    pub fn wait_after(&mut self, ran: Duration) -> Duration {
        if ran > self.healthy {
            self.reset();
        }
        let wait = self.next;
        self.next = (wait * 2).min(self.max);
        wait
    }
}

/// Longest child output line forwarded to the log; longer lines are dropped with a warning.
pub const MAX_LINE: usize = 16 * 1024;

/// Reads `reader` to its end, handing each line (without its line break) to `on_line`, with whether it was cut.
///
/// Only the first `max` bytes of a line are kept. The rest is read and thrown away, so memory per line is bounded and
/// the pipe is always drained: a child with a full pipe blocks. Bytes that are not UTF-8 are replaced.
///
/// Not `FramedRead` with `LinesCodec`: it yields `None` after any decoder error, a line that is too long among them
/// (tokio-util 0.7 `codec/framed_impl.rs`, tokio issue 3976).
///
/// # Errors
/// The read error that ended the output.
pub async fn each_line<R: AsyncRead + Unpin>(
    reader: R,
    max: usize,
    mut on_line: impl FnMut(&str, bool),
) -> std::io::Result<()> {
    let mut reader = BufReader::new(reader);
    let mut line = Vec::new();
    let mut cut = false;
    let mut emit = |line: &[u8], cut: bool| {
        let line = line.strip_suffix(b"\r").unwrap_or(line);
        on_line(&String::from_utf8_lossy(line), cut);
    };
    loop {
        let chunk = reader.fill_buf().await?;
        if chunk.is_empty() {
            break;
        }
        let newline = chunk.iter().position(|&b| b == b'\n');
        let part = &chunk[..newline.unwrap_or(chunk.len())];
        let kept = part.len().min(max - line.len());
        line.extend_from_slice(&part[..kept]);
        cut |= kept < part.len();
        let used = newline.map_or(chunk.len(), |at| at + 1);
        reader.consume(used);
        if newline.is_some() {
            emit(&line, cut);
            line.clear();
            cut = false;
        }
    }
    if !line.is_empty() {
        emit(&line, cut);
    }
    Ok(())
}

/// Reads `reader` line by line until it closes, handing each line to `on_line`. A line over [`MAX_LINE`] is dropped
/// with a warning.
pub fn read_lines<R, F>(reader: R, name: &'static str, mut on_line: F) -> JoinHandle<()>
where
    R: AsyncRead + Unpin + Send + 'static,
    F: FnMut(String) + Send + 'static,
{
    tokio::spawn(async move {
        let read = each_line(reader, MAX_LINE, move |line, cut| {
            if cut {
                tracing::warn!(target: "child", child = name, "dropped an output line longer than {MAX_LINE} bytes");
            } else {
                on_line(line.to_owned());
            }
        });
        if let Err(e) = read.await {
            tracing::warn!(target: "child", child = name, error = %e, "output stopped");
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

/// Waits for a child that is meant to stay up, then kills whatever it left in its process group (see [`isolate`]).
/// Cancel safe. Windows has no process groups: it only waits.
pub async fn wait_and_sweep(child: &mut Child, name: &'static str) -> std::io::Result<ExitStatus> {
    // Read now: once the child is reaped its id is gone.
    #[cfg(unix)]
    let group = child.id();
    let status = child.wait().await;
    #[cfg(unix)]
    signal_group(group, nix::sys::signal::Signal::SIGKILL, name);
    #[cfg(not(unix))]
    let _ = name;
    status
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

#[cfg(test)]
pub(crate) mod tests {
    use std::sync::{Arc, Mutex};

    use super::*;

    /// Whether the process whose id is the first line of `file` is gone within a few seconds.
    #[cfg(unix)]
    pub(crate) async fn first_pid_ends(file: &std::path::Path) -> bool {
        let text = std::fs::read_to_string(file).unwrap();
        let pid = nix::unistd::Pid::from_raw(text.lines().next().unwrap().parse().unwrap());
        for _ in 0..150 {
            if nix::sys::signal::kill(pid, None).is_err() {
                return true;
            }
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        }
        false
    }

    /// Every line `read_lines` hands on for `input`.
    async fn read(input: Vec<u8>) -> Vec<String> {
        let lines: Arc<Mutex<Vec<String>>> = Arc::default();
        let sink = lines.clone();
        read_lines(std::io::Cursor::new(input), "test", move |line| sink.lock().unwrap().push(line)).await.unwrap();
        lines.lock().unwrap().clone()
    }

    #[test]
    fn the_wait_doubles_to_its_limit_and_starts_over_after_a_healthy_run() {
        let secs = Duration::from_secs;
        let mut backoff = Backoff::new(secs(1), secs(5), secs(60));
        let waits: Vec<_> = [0, 60, 1, 1, 61, 0].map(|ran| backoff.wait_after(secs(ran)).as_secs()).into();
        assert_eq!(waits, [1, 2, 4, 5, 1, 2]);
        backoff.reset();
        assert_eq!(backoff.wait_after(Duration::ZERO), secs(1));
    }

    #[tokio::test]
    async fn hands_on_each_line_without_its_line_break() {
        assert_eq!(read(b"one\ntwo\r\n\nlast".to_vec()).await, ["one", "two", "", "last"]);
    }

    #[tokio::test]
    async fn a_line_that_is_too_long_is_dropped_and_reading_goes_on() {
        let mut input = vec![b'x'; 20 * 1024];
        input.extend_from_slice(b"\nok\n");
        input.extend(vec![b'y'; MAX_LINE]);
        input.push(b'\n');
        let lines = read(input).await;
        assert_eq!(lines.len(), 2);
        assert_eq!(lines[0], "ok");
        assert_eq!(lines[1], "y".repeat(MAX_LINE));
    }

    #[tokio::test]
    async fn a_cut_line_is_its_first_bytes() {
        let mut lines = Vec::new();
        each_line(&b"abcdefgh\nij\nklmnopq"[..], 5, |line, cut| lines.push((line.to_owned(), cut))).await.unwrap();
        assert_eq!(lines, [("abcde".to_owned(), true), ("ij".to_owned(), false), ("klmno".to_owned(), true)]);
    }

    #[tokio::test]
    async fn output_that_is_not_utf8_does_not_stop_the_reading() {
        assert_eq!(read(b"a\xffb\nok\n".to_vec()).await, ["a\u{fffd}b", "ok"]);
    }
}
