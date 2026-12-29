//! Runs Scarlet's assistant host (`apps/agent`), which runs Claude Code (or a local model through it) with the
//! engine's tools and ours.
//!
//! Each run: wait for the engine, `agent connect --server <engine> --token-file <data>/access-token --name server`,
//! then `agent start` with `SCARLET_SERVER` (the engine's address now), `SCARLET_HOME`, `SCARLET_MCP_CLI`
//! (`cutroom-mcp`) and the variables from [`AgentHandle::set_env`] (the local model's `LMSTUDIO_HOST`, the
//! `CUTROOM_API_*` pair). The host reads its settings once, so a change of those variables, a new engine address,
//! or [`AgentHandle::restart`] (after a Claude sign-in) starts it again. An exit is followed by a restart with backoff.

use std::ffi::OsString;
use std::path::PathBuf;
use std::process::Stdio;
use std::time::{Duration, Instant};

use tokio::process::Command;
use tokio::sync::watch;
use tokio::task::JoinHandle;
use tokio_util::sync::CancellationToken;

use crate::process::{self, Backoff, HEALTHY_RUN};
use crate::supervisor::{EngineHandle, EngineStatus};

const CONNECT_TIMEOUT: Duration = Duration::from_secs(60);
const STOP_GRACE: Duration = Duration::from_secs(8);
const FIRST_BACKOFF: Duration = Duration::from_secs(2);
const MAX_BACKOFF: Duration = Duration::from_secs(60);

/// How to start the assistant host.
#[derive(Clone, Debug)]
pub struct AgentLaunch {
    /// Node.
    pub node: PathBuf,
    /// `apps/agent/dist/cli.js` in the Scarlet tree.
    pub cli: PathBuf,
    /// Working folder (the Scarlet tree).
    pub work_dir: PathBuf,
    /// `SCARLET_HOME`: where `agent.json` lives.
    pub home: PathBuf,
    /// The engine's persistent access token file (`<engine data>/access-token`, mode 0600).
    pub token_file: PathBuf,
    /// `cutroom-mcp`'s entry, passed as `SCARLET_MCP_CLI`.
    pub mcp_cli: Option<PathBuf>,
    /// Variables of `cutroom`'s own environment the host must not inherit.
    pub env_remove: Vec<OsString>,
    /// A script Node loads first (`--require`) that ends the host when its stdin closes ([`EXIT_ON_EOF`]), so a
    /// `cutroom` that crashes or is killed leaves no host behind. Written by [`write_exit_on_eof`].
    pub exit_on_eof: Option<PathBuf>,
}

/// The preload behind [`AgentLaunch::exit_on_eof`]. The host never reads its stdin (Scarlet `apps/agent/src/cli.ts`
/// asks for a token only on a terminal), so watching it costs nothing.
pub const EXIT_ON_EOF: &str = "// Written by cutroom: the assistant host ends when cutroom's end of its stdin closes.
process.stdin.on(\"end\", () => process.exit(0));
process.stdin.on(\"error\", () => process.exit(0));
process.stdin.resume();
";

/// Writes [`EXIT_ON_EOF`] to `path` (creating its folder) and returns the path for [`AgentLaunch::exit_on_eof`].
///
/// # Errors
/// When the folder or file cannot be written.
pub async fn write_exit_on_eof(path: PathBuf) -> std::io::Result<PathBuf> {
    if let Some(parent) = path.parent() {
        tokio::fs::create_dir_all(parent).await?;
    }
    tokio::fs::write(&path, EXIT_ON_EOF).await?;
    Ok(path)
}

/// Where the assistant host is.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, utoipa::ToSchema)]
#[serde(rename_all = "snake_case", tag = "state")]
pub enum AgentStatus {
    /// Turned off by configuration.
    Off,
    /// Waiting for the engine or connecting.
    Starting,
    /// Running.
    Running,
    /// Exited; it will be started again.
    Restarting {
        /// Why it stopped.
        reason: String,
    },
    /// Stopped with `cutroom`.
    Stopped,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Wanted {
    env: Vec<(String, String)>,
    generation: u64,
}

/// Control and status of the assistant host. Cheap to clone.
#[derive(Clone, Debug)]
pub struct AgentHandle {
    wanted: std::sync::Arc<watch::Sender<Wanted>>,
    status: watch::Receiver<AgentStatus>,
}

impl AgentHandle {
    /// A handle for a host that is turned off.
    #[must_use]
    pub fn off() -> Self {
        let (wanted, _) = watch::channel(Wanted::default());
        let (_, status) = watch::channel(AgentStatus::Off);
        Self { wanted: std::sync::Arc::new(wanted), status }
    }

    /// The status now.
    #[must_use]
    pub fn status(&self) -> AgentStatus {
        self.status.borrow().clone()
    }

    /// Sets the extra environment; the host restarts if it changed.
    pub fn set_env(&self, env: Vec<(String, String)>) {
        self.wanted.send_if_modified(|w| {
            if w.env == env {
                false
            } else {
                w.env = env;
                true
            }
        });
    }

    /// Restarts the host (it reads its settings and sign-ins only at start).
    pub fn restart(&self) {
        self.wanted.send_modify(|w| w.generation = w.generation.wrapping_add(1));
    }
}

/// Starts supervising the assistant host until `shutdown` is cancelled.
#[must_use]
pub fn spawn(
    launch: AgentLaunch,
    engine: EngineHandle,
    env: Vec<(String, String)>,
    shutdown: CancellationToken,
) -> (AgentHandle, JoinHandle<()>) {
    let (wanted_tx, wanted_rx) = watch::channel(Wanted { env, generation: 0 });
    let (status_tx, status_rx) = watch::channel(AgentStatus::Starting);
    let backoff = Backoff::new(FIRST_BACKOFF, MAX_BACKOFF, HEALTHY_RUN);
    let task = tokio::spawn(supervise(launch, engine, wanted_rx, status_tx, shutdown, backoff));
    (AgentHandle { wanted: std::sync::Arc::new(wanted_tx), status: status_rx }, task)
}

enum RunEnd {
    Stopped,
    Changed,
    /// It exited or did not start; `ran` is how long the host itself was up.
    Failed {
        reason: String,
        ran: Duration,
    },
}

async fn supervise(
    launch: AgentLaunch,
    engine: EngineHandle,
    mut wanted: watch::Receiver<Wanted>,
    status: watch::Sender<AgentStatus>,
    shutdown: CancellationToken,
    mut backoff: Backoff,
) {
    loop {
        status.send_replace(AgentStatus::Starting);
        let mut engine_rx = engine.subscribe();
        let ready = tokio::select! {
            r = engine_rx.wait_for(|s| matches!(s, EngineStatus::Ready(_))) => match r {
                Ok(s) => match &*s { EngineStatus::Ready(r) => r.clone(), _ => continue },
                Err(_) => break,
            },
            () = shutdown.cancelled() => break,
        };
        let env = wanted.borrow_and_update().env.clone();
        let end = run_once(&launch, &ready.base_url(), &env, &mut engine_rx, &mut wanted, &status, &shutdown).await;
        match end {
            RunEnd::Stopped => break,
            RunEnd::Changed => backoff.reset(),
            RunEnd::Failed { reason, ran } => {
                let wait = backoff.wait_after(ran);
                tracing::warn!(%reason, secs = wait.as_secs(), "assistant host stopped; starting it again");
                status.send_replace(AgentStatus::Restarting { reason });
                tokio::select! {
                    () = tokio::time::sleep(wait) => {}
                    () = shutdown.cancelled() => break,
                }
            }
        }
    }
    status.send_replace(AgentStatus::Stopped);
}

/// Whether a run of the host CLI loads the stdin watcher ([`AgentLaunch::exit_on_eof`]).
#[derive(Clone, Copy)]
enum Watch {
    /// The long-lived `start`, whose stdin cutroom holds open.
    Stdin,
    /// A one-off command such as `connect`: it gets no stdin, so the watcher would end it before it does its work.
    None,
}

/// Claude Code's limit on a tool description, inherited by the runs the host starts. Without tool search, which a run
/// on an API key or a cloud provider doesn't have (`--bare`), it is 4,096 characters, and `timeline_propose` loses the
/// list of edit operations at its end: the model then guesses their names. 16,384 is the limit with tool search, which
/// Scarlet's descriptions are written for. <https://code.claude.com/docs/en/mcp#change-the-description-length-limits>
const DESCRIPTION_LIMIT: (&str, &str) = ("CLAUDE_CODE_MAX_MCP_DESCRIPTION_LENGTH", "16384");

fn command(launch: &AgentLaunch, server: &str, env: &[(String, String)], watch: Watch) -> Command {
    let mut cmd = Command::new(&launch.node);
    for name in &launch.env_remove {
        cmd.env_remove(name);
    }
    if let (Watch::Stdin, Some(preload)) = (watch, &launch.exit_on_eof) {
        cmd.arg("--require").arg(preload);
    }
    process::isolate(&mut cmd);
    cmd.arg(&launch.cli)
        .current_dir(&launch.work_dir)
        .env("SCARLET_HOME", &launch.home)
        .env("SCARLET_SERVER", server)
        .env(DESCRIPTION_LIMIT.0, DESCRIPTION_LIMIT.1)
        .envs(env.iter().map(|(k, v)| (k, v)))
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    if let Some(mcp) = &launch.mcp_cli {
        cmd.env("SCARLET_MCP_CLI", mcp);
    }
    cmd
}

async fn connect(
    launch: &AgentLaunch,
    server: &str,
    env: &[(String, String)],
    shutdown: &CancellationToken,
) -> Result<(), String> {
    tokio::fs::create_dir_all(&launch.home).await.map_err(|e| format!("{}: {e}", launch.home.display()))?;
    let mut cmd = command(launch, server, env, Watch::None);
    cmd.args(["connect", "--server", server, "--token-file"]).arg(&launch.token_file).args(["--name", "server"]);
    let mut child = cmd.spawn().map_err(|e| format!("could not start the assistant host: {e}"))?;
    if let Some(out) = child.stdout.take() {
        process::log_lines(out, "agent-connect");
    }
    if let Some(err) = child.stderr.take() {
        process::log_lines(err, "agent-connect");
    }
    let unfinished = tokio::select! {
        ended = child.wait() => return match ended {
            Ok(status) if status.success() => Ok(()),
            Ok(status) => Err(format!("agent connect failed ({status})")),
            Err(e) => Err(format!("agent connect failed: {e}")),
        },
        () = tokio::time::sleep(CONNECT_TIMEOUT) => "agent connect did not finish in time",
        () = shutdown.cancelled() => "cutroom stopped while the assistant host connected",
    };
    process::stop(&mut child, None, STOP_GRACE, "agent-connect").await;
    Err(unfinished.into())
}

async fn run_once(
    launch: &AgentLaunch,
    server: &str,
    env: &[(String, String)],
    engine_rx: &mut watch::Receiver<EngineStatus>,
    wanted: &mut watch::Receiver<Wanted>,
    status: &watch::Sender<AgentStatus>,
    shutdown: &CancellationToken,
) -> RunEnd {
    let never_up = |reason| RunEnd::Failed { reason, ran: Duration::ZERO };
    if let Err(reason) = connect(launch, server, env, shutdown).await {
        return never_up(reason);
    }
    let mut cmd = command(launch, server, env, Watch::Stdin);
    cmd.arg("start").stdin(Stdio::piped());
    let mut child = match cmd.spawn() {
        Ok(child) => child,
        Err(e) => return never_up(format!("could not start the assistant host: {e}")),
    };
    let started = Instant::now();
    if let Some(out) = child.stdout.take() {
        process::log_lines(out, "agent");
    }
    if let Some(err) = child.stderr.take() {
        process::log_lines(err, "agent");
    }
    // Held for the life of the run: its close ends the host (see `exit_on_eof`).
    let stdin = child.stdin.take();
    status.send_replace(AgentStatus::Running);
    let server = server.to_owned();
    let engine_moved = engine_rx.wait_for(|s| !matches!(s, EngineStatus::Ready(r) if r.base_url() == server));
    let end = tokio::select! {
        exit = process::wait_and_sweep(&mut child, "agent") => {
            let exit = exit.map_or_else(|e| e.to_string(), |s| s.to_string());
            return RunEnd::Failed { reason: format!("the assistant host exited ({exit})"), ran: started.elapsed() };
        }
        _ = wanted.changed() => RunEnd::Changed,
        _ = engine_moved => RunEnd::Changed,
        () = shutdown.cancelled() => RunEnd::Stopped,
    };
    // Only a host that watches its stdin stops on the close; without the watch, waiting for it would only delay the stop.
    let watched = stdin.filter(|_| launch.exit_on_eof.is_some());
    process::stop(&mut child, watched, STOP_GRACE, "agent").await;
    end
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::supervisor::EngineReady;
    use cutroom_core::Secret;

    /// A fake `node`: records each command line, `connect` exits at once, `start` lives until killed.
    const FAKE_NODE: &str = r#"#!/bin/sh
while [ "$1" != cli.js ]; do shift; done
shift
echo "$1 $SCARLET_SERVER $LMSTUDIO_HOST" >> "$SCARLET_HOME/calls"
if [ "$1" = start ]; then exec sleep 30; fi
"#;

    fn ready(port: u16) -> EngineStatus {
        EngineStatus::Ready(EngineReady { port, editor_token: Secret::new("t"), version: None })
    }

    async fn calls(home: &std::path::Path, count: usize) -> Vec<String> {
        for _ in 0..300 {
            let text = std::fs::read_to_string(home.join("calls")).unwrap_or_default();
            let lines: Vec<String> = text.lines().map(|l| l.trim_end().to_owned()).collect();
            if lines.len() >= count {
                return lines;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        std::fs::read_to_string(home.join("calls"))
            .unwrap_or_default()
            .lines()
            .map(|l| l.trim_end().to_owned())
            .collect()
    }

    /// Records each whole command line (the preload included), so a test can see which runs load it.
    const RECORDING_NODE: &str = r#"#!/bin/sh
echo "$*" >> "$SCARLET_HOME/argv"
for arg; do [ "$arg" = start ] && exec sleep 30; done
exit 0
"#;

    #[tokio::test]
    async fn only_the_long_lived_host_loads_the_stdin_watcher() {
        // `connect` runs with no stdin; with the watcher loaded it would end at once, report success and save nothing.
        let dir = tempfile::tempdir().unwrap();
        let node = dir.path().join("node");
        cutroom_core::fixtures::write_program(&node, RECORDING_NODE).unwrap();
        let home = dir.path().join("home");
        let launch = AgentLaunch {
            node,
            cli: "cli.js".into(),
            work_dir: dir.path().to_path_buf(),
            home: home.clone(),
            token_file: dir.path().join("access-token"),
            mcp_cli: None,
            env_remove: Vec::new(),
            exit_on_eof: Some(dir.path().join("watch-stdin.cjs")),
        };
        let (engine_tx, engine_rx) = watch::channel(EngineStatus::Starting);
        let shutdown = CancellationToken::new();
        let (_agent, task) = spawn(launch, EngineHandle::from_receiver(engine_rx), Vec::new(), shutdown.clone());
        engine_tx.send_replace(ready(4000));
        let mut lines = Vec::new();
        for _ in 0..300 {
            let text = std::fs::read_to_string(home.join("argv")).unwrap_or_default();
            lines = text.lines().map(str::to_owned).collect();
            if lines.len() >= 2 {
                break;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        shutdown.cancel();
        task.await.unwrap();
        assert!(lines[0].contains(" connect ") && !lines[0].contains("--require"), "{lines:?}");
        assert!(lines[1].ends_with(" start") && lines[1].starts_with("--require "), "{lines:?}");
    }

    fn launch(dir: &std::path::Path, script: &str) -> AgentLaunch {
        let node = dir.join("node");
        cutroom_core::fixtures::write_program(&node, script).unwrap();
        AgentLaunch {
            node,
            cli: "cli.js".into(),
            work_dir: dir.to_path_buf(),
            home: dir.join("home"),
            token_file: dir.join("access-token"),
            mcp_cli: None,
            env_remove: Vec::new(),
            exit_on_eof: None,
        }
    }

    #[tokio::test]
    async fn the_host_gives_claude_code_room_for_whole_tool_descriptions() {
        // Without tool search (an API key makes a run `--bare`) Claude Code cuts a description at 4,096 characters,
        // which takes the list of edit operations off the end of `timeline_propose`.
        const ENV_NODE: &str = r#"#!/bin/sh
echo "$CLAUDE_CODE_MAX_MCP_DESCRIPTION_LENGTH" >> "$SCARLET_HOME/calls"
for arg; do [ "$arg" = start ] && exec sleep 30; done
exit 0
"#;
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("home")).unwrap();
        let (_engine_tx, engine_rx) = watch::channel(ready(4000));
        let shutdown = CancellationToken::new();
        let engine = EngineHandle::from_receiver(engine_rx);
        let (_agent, task) = spawn(launch(dir.path(), ENV_NODE), engine, Vec::new(), shutdown.clone());
        let seen = calls(&dir.path().join("home"), 2).await;
        shutdown.cancel();
        task.await.unwrap();
        assert_eq!(seen, ["16384", "16384"]);
    }

    #[tokio::test]
    async fn a_stop_is_seen_while_the_host_connects() {
        const HANGING_CONNECT: &str =
            "#!/bin/sh\nmkdir -p \"$SCARLET_HOME\"; echo x > \"$SCARLET_HOME/calls\"; exec sleep 30\n";
        let dir = tempfile::tempdir().unwrap();
        let (_engine_tx, engine_rx) = watch::channel(ready(4000));
        let shutdown = CancellationToken::new();
        let engine = EngineHandle::from_receiver(engine_rx);
        let (_agent, task) = spawn(launch(dir.path(), HANGING_CONNECT), engine, Vec::new(), shutdown.clone());
        assert_eq!(calls(&dir.path().join("home"), 1).await.len(), 1);
        shutdown.cancel();
        tokio::time::timeout(Duration::from_secs(5), task).await.expect("still connecting").unwrap();
    }

    /// `start` leaves a process of its own behind (Claude Code, a browser), then dies.
    const MESSY_NODE: &str = r#"#!/bin/sh
for arg; do
  if [ "$arg" = start ]; then
    sleep 30 > /dev/null 2>&1 &
    echo $! >> "$SCARLET_HOME/pids"
    exit 1
  fi
done
exit 0
"#;

    #[cfg(unix)]
    #[tokio::test]
    async fn what_a_crashed_host_left_running_is_killed() {
        let dir = tempfile::tempdir().unwrap();
        let (_engine_tx, engine_rx) = watch::channel(ready(4000));
        let shutdown = CancellationToken::new();
        let engine = EngineHandle::from_receiver(engine_rx);
        let (agent, task) = spawn(launch(dir.path(), MESSY_NODE), engine, Vec::new(), shutdown.clone());
        let mut status = agent.status.clone();
        let restarting = status.wait_for(|s| matches!(s, AgentStatus::Restarting { .. }));
        tokio::time::timeout(Duration::from_secs(10), restarting).await.unwrap().unwrap();
        let gone = process::tests::first_pid_ends(&dir.path().join("home/pids")).await;
        shutdown.cancel();
        task.await.unwrap();
        assert!(gone, "a process of the crashed host is still running");
    }

    /// `start` dies at once, except the fourth time, when it stays up for a while first.
    const FLAKY_NODE: &str = r#"#!/bin/sh
for arg; do
  if [ "$arg" = start ]; then
    echo x >> "$SCARLET_HOME/starts"
    [ "$(wc -l < "$SCARLET_HOME/starts")" -ne 4 ] || sleep 3.5
    exit 1
  fi
done
exit 0
"#;

    #[tokio::test]
    async fn a_healthy_run_starts_the_backoff_over() {
        let dir = tempfile::tempdir().unwrap();
        let (_engine_tx, engine_rx) = watch::channel(ready(4000));
        let (_wanted_tx, wanted_rx) = watch::channel(Wanted::default());
        let (status_tx, mut status) = watch::channel(AgentStatus::Starting);
        let shutdown = CancellationToken::new();
        let backoff = Backoff::new(Duration::from_millis(250), Duration::from_secs(30), Duration::from_secs(3));
        let engine = EngineHandle::from_receiver(engine_rx);
        let launch = launch(dir.path(), FLAKY_NODE);
        let task = tokio::spawn(supervise(launch, engine, wanted_rx, status_tx, shutdown.clone(), backoff));
        let mut waits = Vec::new();
        for _ in 0..4 {
            let restarting = status.wait_for(|s| matches!(s, AgentStatus::Restarting { .. }));
            tokio::time::timeout(Duration::from_secs(20), restarting).await.unwrap().unwrap();
            let from = Instant::now();
            status.wait_for(|s| !matches!(s, AgentStatus::Restarting { .. })).await.unwrap();
            waits.push(from.elapsed());
        }
        shutdown.cancel();
        task.await.unwrap();
        assert!(waits[2] >= Duration::from_millis(900), "quick failures must back off: {waits:?}");
        assert!(waits[3] < Duration::from_millis(1500), "the wait after a healthy run must start over: {waits:?}");
    }

    #[tokio::test]
    async fn connects_starts_and_restarts_on_change() {
        let dir = tempfile::tempdir().unwrap();
        let node = dir.path().join("node");
        cutroom_core::fixtures::write_program(&node, FAKE_NODE).unwrap();
        let home = dir.path().join("home");
        let launch = AgentLaunch {
            node,
            cli: "cli.js".into(),
            work_dir: dir.path().to_path_buf(),
            home: home.clone(),
            token_file: dir.path().join("access-token"),
            mcp_cli: None,
            env_remove: Vec::new(),
            exit_on_eof: None,
        };
        let (engine_tx, engine_rx) = watch::channel(EngineStatus::Starting);
        let shutdown = CancellationToken::new();
        let (agent, task) = spawn(launch, EngineHandle::from_receiver(engine_rx), Vec::new(), shutdown.clone());
        engine_tx.send_replace(ready(4000));
        let first = calls(&home, 2).await;
        assert_eq!(first, ["connect http://127.0.0.1:4000", "start http://127.0.0.1:4000"]);

        agent.set_env(vec![("LMSTUDIO_HOST".into(), "http://127.0.0.1:9".into())]);
        let second = calls(&home, 4).await;
        assert_eq!(second[3], "start http://127.0.0.1:4000 http://127.0.0.1:9");

        engine_tx.send_replace(ready(4001));
        let third = calls(&home, 6).await;
        assert_eq!(third[5], "start http://127.0.0.1:4001 http://127.0.0.1:9");

        shutdown.cancel();
        tokio::time::timeout(Duration::from_secs(20), task).await.unwrap().unwrap();
        assert_eq!(agent.status(), AgentStatus::Stopped);
    }
}
