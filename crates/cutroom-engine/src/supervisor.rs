//! Runs Scarlet's engine (`serve --solo`) and keeps it running.
//!
//! - The engine's stdin is taken out of the `Child` at once and held for the life of the run: `--solo` stops when its
//!   stdin closes (Scarlet `apps/server/src/cli.ts:247-267`), and Tokio's `Child::wait` closes a stdin still inside the
//!   `Child`. Dropping it is the first stop signal; SIGTERM and SIGKILL follow (`process::stop`).
//! - The `SCARLET_READY` line carries the engine tokens, so it is parsed and never logged.
//! - An engine that exits is started again with backoff (1 s doubling to 30 s, reset after a minute of healthy run).
//!   Exit codes 78 (damaged library) and 80–85 (privacy refusals) are permanent: the supervisor stops trying.
//! - `--import-dir` and `--export-dir` are not passed: the engine accepts them only with `--headless`, which excludes
//!   `--solo` and its ready line (`cli.ts:116-124`).

use std::ffi::OsString;
use std::path::PathBuf;
use std::process::Stdio;
use std::time::{Duration, Instant};

use cutroom_core::Secret;
use serde::Deserialize;
use tokio::process::Command;
use tokio::sync::{oneshot, watch};
use tokio::task::JoinHandle;
use tokio_util::sync::CancellationToken;

use crate::process::{self, Backoff, HEALTHY_RUN};

const READY_PREFIX: &str = "SCARLET_READY ";
const MAX_BACKOFF: Duration = Duration::from_secs(30);
/// Exit codes after which a restart cannot help (`cli.ts:73-85`).
const PERMANENT_EXITS: [i32; 7] = [78, 80, 81, 82, 83, 84, 85];

/// How to start the engine: `program args... serve --solo --port P --data D`.
#[derive(Clone, Debug)]
pub struct EngineLaunch {
    /// The program (`node`, or the engine's single binary).
    pub program: PathBuf,
    /// Arguments before `serve` (for `node`: the path of `apps/server/dist/cli.js`).
    pub args: Vec<OsString>,
    /// Working folder.
    pub work_dir: PathBuf,
    /// `--data`.
    pub data_dir: PathBuf,
    /// Loopback port; 0 means any free one, kept over restarts until a start with it fails.
    pub port: u16,
    /// Environment added to `cutroom`'s own.
    pub env: Vec<(OsString, OsString)>,
    /// Variables of `cutroom`'s own environment the engine must not inherit (every `CUTROOM_*`: keys, the password).
    pub env_remove: Vec<OsString>,
    /// Longest wait for the ready line.
    pub ready_timeout: Duration,
    /// Wait after each stop signal.
    pub stop_grace: Duration,
}

/// What the ready line tells `cutroom`. `Debug` hides the token.
#[derive(Clone, Debug)]
pub struct EngineReady {
    /// Loopback port.
    pub port: u16,
    /// The editor token, valid as `Authorization: Bearer` only.
    pub editor_token: Secret,
    /// Engine version.
    pub version: Option<String>,
}

impl EngineReady {
    /// `http://127.0.0.1:<port>`.
    #[must_use]
    pub fn base_url(&self) -> String {
        format!("http://127.0.0.1:{}", self.port)
    }
}

#[derive(Deserialize)]
struct ReadyLine {
    port: u16,
    #[serde(rename = "editorToken")]
    editor_token: String,
    #[serde(default)]
    version: Option<String>,
}

/// Where the engine is.
#[derive(Clone, Debug)]
pub enum EngineStatus {
    /// Started, waiting for its ready line.
    Starting,
    /// Answering on loopback.
    Ready(EngineReady),
    /// Stopped unexpectedly; it will be started again.
    Restarting {
        /// Why it stopped.
        reason: String,
    },
    /// Not running and not coming back (asked to stop, or a permanent failure).
    Stopped {
        /// Why.
        reason: String,
    },
}

/// Read side of the engine's status. Cheap to clone.
#[derive(Clone, Debug)]
pub struct EngineHandle {
    rx: watch::Receiver<EngineStatus>,
}

impl EngineHandle {
    /// A handle fed by `rx` (tests and the desktop host can drive it directly).
    #[must_use]
    pub fn from_receiver(rx: watch::Receiver<EngineStatus>) -> Self {
        Self { rx }
    }

    /// The status now.
    #[must_use]
    pub fn status(&self) -> EngineStatus {
        self.rx.borrow().clone()
    }

    /// The engine's address and token when it is ready.
    #[must_use]
    pub fn ready(&self) -> Option<EngineReady> {
        match &*self.rx.borrow() {
            EngineStatus::Ready(ready) => Some(ready.clone()),
            _ => None,
        }
    }

    /// Waits up to `timeout` for the engine to be ready.
    pub async fn wait_ready(&self, timeout: Duration) -> Option<EngineReady> {
        let mut rx = self.rx.clone();
        let wait = rx.wait_for(|s| matches!(s, EngineStatus::Ready(_)));
        match tokio::time::timeout(timeout, wait).await {
            Ok(Ok(status)) => match &*status {
                EngineStatus::Ready(ready) => Some(ready.clone()),
                _ => None,
            },
            _ => None,
        }
    }

    /// A receiver that sees every status change.
    #[must_use]
    pub fn subscribe(&self) -> watch::Receiver<EngineStatus> {
        self.rx.clone()
    }
}

/// Starts supervising the engine until `shutdown` is cancelled. The task ends after the engine has stopped.
#[must_use]
pub fn spawn(launch: EngineLaunch, shutdown: CancellationToken) -> (EngineHandle, JoinHandle<()>) {
    let (tx, rx) = watch::channel(EngineStatus::Starting);
    let task = tokio::spawn(supervise(launch, tx, shutdown));
    (EngineHandle { rx }, task)
}

enum RunEnd {
    /// Asked to stop.
    Stopped,
    /// Exited or failed; may be restarted.
    Failed(String),
    /// Exited with a code a restart cannot fix.
    Permanent(String),
}

async fn supervise(mut launch: EngineLaunch, status: watch::Sender<EngineStatus>, shutdown: CancellationToken) {
    let any_port = launch.port == 0;
    if any_port {
        launch.port = free_loopback_port().unwrap_or(0);
    }
    let mut backoff = Backoff::new(Duration::from_secs(1), MAX_BACKOFF, HEALTHY_RUN);
    loop {
        status.send_replace(EngineStatus::Starting);
        let started = Instant::now();
        let reason = match run_once(&launch, &status, &shutdown).await {
            RunEnd::Stopped => break,
            RunEnd::Permanent(reason) => {
                tracing::error!(%reason, "the engine cannot start; not trying again");
                status.send_replace(EngineStatus::Stopped { reason });
                return;
            }
            RunEnd::Failed(reason) => reason,
        };
        // Another program may have taken the port since. After a run that got ready the port was good, and keeping it
        // keeps the address others hold.
        if any_port && !matches!(*status.borrow(), EngineStatus::Ready(_)) {
            launch.port = free_loopback_port().unwrap_or(0);
        }
        let wait = backoff.wait_after(started.elapsed());
        tracing::error!(%reason, secs = wait.as_secs(), "engine stopped; starting it again");
        status.send_replace(EngineStatus::Restarting { reason });
        tokio::select! {
            () = tokio::time::sleep(wait) => {}
            () = shutdown.cancelled() => break,
        }
    }
    status.send_replace(EngineStatus::Stopped { reason: "cutroom is stopping".into() });
}

async fn run_once(launch: &EngineLaunch, status: &watch::Sender<EngineStatus>, shutdown: &CancellationToken) -> RunEnd {
    let mut cmd = Command::new(&launch.program);
    for name in &launch.env_remove {
        cmd.env_remove(name);
    }
    process::isolate(&mut cmd);
    cmd.args(&launch.args)
        .args(["serve", "--solo", "--port", &launch.port.to_string(), "--data"])
        .arg(&launch.data_dir)
        .current_dir(&launch.work_dir)
        .envs(launch.env.iter().map(|(k, v)| (k, v)))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    let mut child = match cmd.spawn() {
        Ok(child) => child,
        Err(e) => return RunEnd::Failed(format!("could not start {}: {e}", launch.program.display())),
    };
    // Held until this run ends: closing it stops a --solo engine.
    let stdin = child.stdin.take();
    if let Some(stderr) = child.stderr.take() {
        process::log_lines(stderr, "engine");
    }
    let (ready_tx, ready_rx) = oneshot::channel();
    if let Some(stdout) = child.stdout.take() {
        let mut ready_tx = Some(ready_tx);
        process::read_lines(stdout, "engine", move |line| {
            if let Some(json) = line.strip_prefix(READY_PREFIX) {
                // The line holds the tokens: parsed here, never logged.
                if let Some(tx) = ready_tx.take() {
                    let parsed = serde_json::from_str::<ReadyLine>(json).map_err(|e| e.to_string());
                    let _ = tx.send(parsed);
                }
            } else {
                tracing::info!(target: "child", child = "engine", "{line}");
            }
        });
    }

    let ready = tokio::select! {
        r = tokio::time::timeout(launch.ready_timeout, ready_rx) => r,
        () = shutdown.cancelled() => {
            process::stop(&mut child, stdin, launch.stop_grace, "engine").await;
            return RunEnd::Stopped;
        }
    };
    let ready = match ready {
        Ok(Ok(Ok(line))) => {
            EngineReady { port: line.port, editor_token: Secret::new(line.editor_token), version: line.version }
        }
        Ok(Ok(Err(e))) => {
            process::stop(&mut child, stdin, launch.stop_grace, "engine").await;
            return RunEnd::Failed(format!("the ready line did not parse: {e}"));
        }
        // Its output closed with no ready line. It has usually exited; one still running will never be ready.
        Ok(Err(_)) => {
            let exit = process::stop(&mut child, stdin, launch.stop_grace, "engine").await;
            return exited(exit, " before it was ready");
        }
        Err(_) => {
            process::stop(&mut child, stdin, launch.stop_grace, "engine").await;
            return RunEnd::Failed("no ready line in time".into());
        }
    };
    tracing::info!(port = ready.port, version = ?ready.version, "engine ready");
    status.send_replace(EngineStatus::Ready(ready));

    tokio::select! {
        exit = process::wait_and_sweep(&mut child, "engine") => {
            drop(stdin);
            exited(exit.ok(), "")
        }
        () = shutdown.cancelled() => {
            status.send_replace(EngineStatus::Stopped { reason: "cutroom is stopping".into() });
            let exit = process::stop(&mut child, stdin, launch.stop_grace, "engine").await;
            tracing::info!(?exit, "engine stopped");
            RunEnd::Stopped
        }
    }
}

fn exited(exit: Option<std::process::ExitStatus>, when: &str) -> RunEnd {
    let code = exit.and_then(|s| s.code());
    let reason =
        format!("the engine exited{when} ({})", code.map_or_else(|| "by a signal".to_owned(), |c| format!("code {c}")));
    match code {
        Some(c) if PERMANENT_EXITS.contains(&c) => RunEnd::Permanent(reason),
        _ => RunEnd::Failed(reason),
    }
}

fn free_loopback_port() -> Option<u16> {
    let listener = std::net::TcpListener::bind(("127.0.0.1", 0)).ok()?;
    listener.local_addr().ok().map(|a| a.port())
}

#[cfg(test)]
mod tests {
    use std::io::Write;
    use std::sync::{Arc, Mutex};

    use super::*;

    /// A fake engine: prints the ready line and a normal line, then lives until its stdin closes.
    const FAKE_ENGINE: &str = r#"
echo 'SCARLET_READY {"port":4567,"url":"http://127.0.0.1:4567","token":"sct_access","editorToken":"editor-secret-token","version":"0.1.1538"}'
echo "engine says hello"
cat > /dev/null
echo stdin > "$MARK"
"#;

    fn launch(dir: &std::path::Path, script: &str) -> EngineLaunch {
        let path = dir.join("engine.sh");
        std::fs::write(&path, script).unwrap();
        EngineLaunch {
            program: "/bin/sh".into(),
            args: vec![path.into_os_string()],
            work_dir: dir.to_path_buf(),
            data_dir: dir.join("data"),
            port: 4567,
            env: vec![("MARK".into(), dir.join("mark").into_os_string())],
            env_remove: Vec::new(),
            ready_timeout: Duration::from_secs(10),
            stop_grace: Duration::from_secs(10),
        }
    }

    #[derive(Clone, Default)]
    struct Captured(Arc<Mutex<Vec<u8>>>);

    impl Write for Captured {
        fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
            self.0.lock().unwrap().extend_from_slice(buf);
            Ok(buf.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    #[tokio::test]
    async fn the_engine_stays_up_past_ready_and_stops_when_stdin_closes() {
        let captured = Captured::default();
        let writer = captured.clone();
        let subscriber = tracing_subscriber::fmt().with_writer(move || writer.clone()).with_ansi(false).finish();
        let _guard = tracing::subscriber::set_default(subscriber);

        let dir = tempfile::tempdir().unwrap();
        let shutdown = CancellationToken::new();
        let (engine, task) = spawn(launch(dir.path(), FAKE_ENGINE), shutdown.clone());
        let ready = engine.wait_ready(Duration::from_secs(10)).await.unwrap();
        assert_eq!(ready.port, 4567);
        assert_eq!(ready.editor_token.expose(), "editor-secret-token");

        // tokio's Child::wait would close a stdin left in the Child; the engine must still be up.
        tokio::time::sleep(Duration::from_millis(700)).await;
        assert!(engine.ready().is_some(), "engine restarted or stopped after ready: {:?}", engine.status());
        assert!(!dir.path().join("mark").exists());

        let stopping = Instant::now();
        shutdown.cancel();
        task.await.unwrap();
        assert!(stopping.elapsed() < Duration::from_secs(5), "stop waited for SIGTERM instead of closing stdin");
        assert_eq!(std::fs::read_to_string(dir.path().join("mark")).unwrap().trim(), "stdin");
        assert!(matches!(engine.status(), EngineStatus::Stopped { .. }));

        let log = String::from_utf8(captured.0.lock().unwrap().clone()).unwrap();
        assert!(log.contains("engine says hello"), "{log}");
        assert!(!log.contains("editor-secret-token"), "the ready line reached the log: {log}");
        assert!(!log.contains("sct_access"), "{log}");
        assert!(!format!("{ready:?}").contains("editor-secret-token"));
    }

    #[tokio::test]
    async fn a_crashing_engine_is_restarted_and_a_damaged_one_is_not() {
        let dir = tempfile::tempdir().unwrap();
        let shutdown = CancellationToken::new();
        let (engine, task) = spawn(launch(dir.path(), "exit 1\n"), shutdown.clone());
        let mut rx = engine.subscribe();
        tokio::time::timeout(Duration::from_secs(10), rx.wait_for(|s| matches!(s, EngineStatus::Restarting { .. })))
            .await
            .unwrap()
            .unwrap();
        shutdown.cancel();
        task.await.unwrap();

        let (engine, task) = spawn(launch(dir.path(), "exit 78\n"), CancellationToken::new());
        tokio::time::timeout(Duration::from_secs(10), task).await.unwrap().unwrap();
        assert!(matches!(engine.status(), EngineStatus::Stopped { reason } if reason.contains("78")));
    }

    /// Gets ready and dies the first time. After that its first port counts as taken by another program.
    const PORT_TAKEN_ENGINE: &str = r#"
first=$(head -n 1 "$MARK" 2> /dev/null)
echo "$4" >> "$MARK"
[ "$4" != "$first" ] || exit 1
echo "SCARLET_READY {\"port\":$4,\"editorToken\":\"t\"}"
[ -n "$first" ] || exit 1
cat > /dev/null
"#;

    #[tokio::test]
    async fn an_engine_whose_port_is_taken_gets_another_one() {
        let dir = tempfile::tempdir().unwrap();
        let shutdown = CancellationToken::new();
        let any_port = EngineLaunch { port: 0, ..launch(dir.path(), PORT_TAKEN_ENGINE) };
        let (engine, task) = spawn(any_port, shutdown.clone());
        let tried = || -> Vec<u16> {
            let text = std::fs::read_to_string(dir.path().join("mark")).unwrap_or_default();
            text.lines().map(|port| port.parse().unwrap()).collect()
        };
        let mut rx = engine.subscribe();
        let moved = rx.wait_for(|s| matches!(s, EngineStatus::Ready(r) if tried().first() != Some(&r.port)));
        let ready = tokio::time::timeout(Duration::from_secs(15), moved).await.is_ok();
        shutdown.cancel();
        task.await.unwrap();
        let tried = tried();
        assert!(ready, "ports tried: {tried:?}");
        assert_eq!(tried[0], tried[1], "a crash alone keeps the port, and with it the address others hold");
    }

    #[tokio::test]
    async fn a_port_the_owner_set_is_kept() {
        let dir = tempfile::tempdir().unwrap();
        let shutdown = CancellationToken::new();
        let script = "echo \"$4\" >> \"$MARK\"\nexit 1\n";
        let (_engine, task) = spawn(launch(dir.path(), script), shutdown.clone());
        let twice = async {
            loop {
                let text = std::fs::read_to_string(dir.path().join("mark")).unwrap_or_default();
                if text.lines().count() >= 2 {
                    break text;
                }
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
        };
        let tried = tokio::time::timeout(Duration::from_secs(10), twice).await.unwrap();
        shutdown.cancel();
        task.await.unwrap();
        assert!(tried.lines().all(|port| port == "4567"), "{tried}");
    }

    /// Leaves a process of its own behind (as the engine can a render or a browser), then dies.
    const MESSY_ENGINE: &str = r#"
echo 'SCARLET_READY {"port":4567,"editorToken":"t"}'
sleep 30 > /dev/null 2>&1 &
echo $! >> "$MARK"
exit 1
"#;

    #[cfg(unix)]
    #[tokio::test]
    async fn what_a_crashed_engine_left_running_is_killed() {
        let dir = tempfile::tempdir().unwrap();
        let shutdown = CancellationToken::new();
        let (engine, task) = spawn(launch(dir.path(), MESSY_ENGINE), shutdown.clone());
        let mut rx = engine.subscribe();
        tokio::time::timeout(Duration::from_secs(10), rx.wait_for(|s| matches!(s, EngineStatus::Restarting { .. })))
            .await
            .unwrap()
            .unwrap();
        let gone = process::tests::first_pid_ends(&dir.path().join("mark")).await;
        shutdown.cancel();
        task.await.unwrap();
        assert!(gone, "a process of the crashed engine is still running");
    }

    /// Prints one 64 KiB line before the ready line. Like Node, it ignores SIGPIPE.
    const LOUD_ENGINE: &str = r#"
trap '' PIPE
head -c 65536 /dev/zero | tr '\0' x
echo
echo 'SCARLET_READY {"port":4567,"editorToken":"t"}'
cat > /dev/null
"#;

    #[tokio::test]
    async fn an_overlong_line_does_not_hide_the_ready_line() {
        let dir = tempfile::tempdir().unwrap();
        let shutdown = CancellationToken::new();
        let (engine, task) = spawn(launch(dir.path(), LOUD_ENGINE), shutdown.clone());
        let ready = engine.wait_ready(Duration::from_secs(5)).await;
        assert_eq!(ready.map(|r| r.port), Some(4567), "{:?}", engine.status());
        shutdown.cancel();
        task.await.unwrap();
    }

    #[tokio::test]
    async fn an_engine_that_closes_its_output_before_ready_is_not_waited_on() {
        let dir = tempfile::tempdir().unwrap();
        let shutdown = CancellationToken::new();
        let mut launch = launch(dir.path(), "exec >&-\nexec sleep 30\n");
        launch.stop_grace = Duration::from_millis(300);
        let (engine, task) = spawn(launch, shutdown.clone());
        let mut rx = engine.subscribe();
        let restarting = rx.wait_for(|s| matches!(s, EngineStatus::Restarting { .. }));
        assert!(tokio::time::timeout(Duration::from_secs(5), restarting).await.is_ok(), "{:?}", engine.status());
        shutdown.cancel();
        task.await.unwrap();
    }
}
