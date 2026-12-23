//! Signing Claude Code in to the owner's Claude subscription from the page, as Scarlet's desktop app
//! (`apps/desktop/src-tauri/src/host/login.rs`) and web host (`webhost/serve.mjs`) do it: run
//! `claude auth login --claudeai` with no credential in its environment, show the address it prints, write the code
//! the owner pastes to its input, then confirm with `claude auth status` (code.claude.com/docs/en/cli-reference).
//!
//! States: `waiting` (address not yet printed, or printed and waiting for a code), then `done`, `failed` or
//! `cancelled`. One sign-in at a time; a new start cancels the old one. A sign-in that finishes bumps the revision,
//! so the assistant host restarts and sees it.

use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use tokio::io::{AsyncBufReadExt, AsyncRead, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::process::{ChildStdin, Command};
use tokio::sync::{oneshot, watch};
use utoipa::ToSchema;

use super::ProviderError;
use super::detect::{CliEnv, SignInKind, capture, claude_status};

/// How long a sign-in may wait for the browser round trip (the desktop app's 10 minutes).
pub(crate) const LOGIN_TIMEOUT: Duration = Duration::from_secs(10 * 60);
/// `claude auth logout` deadline.
const LOGOUT_TIMEOUT: Duration = Duration::from_secs(20);
/// Longest line kept from Claude Code's output.
const MAX_LINE: usize = 2000;
/// Longest code accepted.
const MAX_CODE: usize = 4096;

/// Where a sign-in is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum LoginState {
    /// Claude Code is running: waiting for its address, or for the code from that page.
    Waiting,
    /// Signed in.
    Done,
    /// It ended without a sign-in.
    Failed,
    /// The owner cancelled it.
    Cancelled,
}

/// A sign-in as the page shows it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, ToSchema)]
pub struct LoginView {
    /// Where it is.
    pub state: LoginState,
    /// The sign-in page Claude Code printed (https only).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    /// Claude Code takes a pasted code.
    pub accepts_code: bool,
    /// Why it failed, or what Claude Code said about a pasted code.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
}

/// `POST /api/assistant/claude-login`.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize, ToSchema)]
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
pub enum LoginAction {
    /// Start (or restart) a sign-in.
    Start,
    /// Send the code from the sign-in page.
    Code {
        /// The code; only its first word is sent.
        code: String,
    },
    /// Stop the sign-in under way.
    Cancel,
    /// Sign Claude Code out (`claude auth logout`).
    SignOut,
}

/// How to run Claude Code for a sign-in.
#[derive(Clone, Debug)]
pub(crate) struct LoginCommand {
    pub(crate) program: PathBuf,
    /// For `auth login` and `auth logout`: no credential.
    pub(crate) sign_in_env: CliEnv,
    /// For `auth status` afterwards.
    pub(crate) status_env: CliEnv,
}

struct Session {
    id: u64,
    view: LoginView,
    stdin: Option<Arc<tokio::sync::Mutex<ChildStdin>>>,
    stop: Option<oneshot::Sender<()>>,
    code_sent: bool,
    last_error: Option<String>,
}

/// The Claude sign-in. Cheap to clone.
#[derive(Clone)]
pub(crate) struct ClaudeLogin {
    session: Arc<Mutex<Option<Session>>>,
    revision: Arc<watch::Sender<u64>>,
    next_id: Arc<std::sync::atomic::AtomicU64>,
}

fn lock(session: &Mutex<Option<Session>>) -> MutexGuard<'_, Option<Session>> {
    session.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The first https address in a line, without trailing punctuation.
pub(crate) fn extract_url(line: &str) -> Option<String> {
    let start = line.find("https://")?;
    let rest = &line[start..];
    let end = rest.find(|c: char| c.is_whitespace() || matches!(c, '"' | '\'' | '<' | '>')).unwrap_or(rest.len());
    let url = rest[..end].trim_end_matches(['.', ')', ',']);
    (url.len() > "https://".len()).then(|| url.to_owned())
}

fn clip(line: &str) -> String {
    line.trim().chars().take(MAX_LINE).collect()
}

/// Lines of at most [`MAX_LINE`] bytes from `stream`; a longer line comes in pieces.
async fn each_line<R: AsyncRead + Unpin>(stream: R, mut on_line: impl FnMut(&str)) {
    let mut reader = BufReader::new(stream);
    let mut buf = Vec::new();
    loop {
        buf.clear();
        match (&mut reader).take(MAX_LINE as u64).read_until(b'\n', &mut buf).await {
            Ok(0) | Err(_) => break,
            Ok(_) => on_line(&String::from_utf8_lossy(&buf)),
        }
    }
}

impl ClaudeLogin {
    pub(crate) fn new(revision: Arc<watch::Sender<u64>>) -> Self {
        Self { session: Arc::default(), revision, next_id: Arc::default() }
    }

    /// The sign-in under way or last finished.
    pub(crate) fn view(&self) -> Option<LoginView> {
        lock(&self.session).as_ref().map(|s| s.view.clone())
    }

    /// Whether a sign-in is waiting.
    pub(crate) fn waiting(&self) -> bool {
        lock(&self.session).as_ref().is_some_and(|s| s.view.state == LoginState::Waiting)
    }

    fn update(&self, id: u64, change: impl FnOnce(&mut Session)) {
        if let Some(session) = lock(&self.session).as_mut().filter(|s| s.id == id) {
            change(session);
        }
    }

    /// Starts a sign-in, cancelling one under way. Returns once Claude Code is running.
    pub(crate) fn start(&self, command: &LoginCommand) -> Result<LoginView, ProviderError> {
        self.cancel();
        let mut cmd = Command::new(&command.program);
        cmd.args(["auth", "login", "--claudeai"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true);
        command.sign_in_env.apply(&mut cmd);
        let mut child = cmd.spawn().map_err(|error| {
            tracing::warn!(%error, program = %command.program.display(), "Claude Code sign-in could not start");
            ProviderError::Unavailable("Claude Code could not start. Is it installed?".into())
        })?;
        let id = self.next_id.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let (stop_tx, stop_rx) = oneshot::channel();
        let view = LoginView { state: LoginState::Waiting, url: None, accepts_code: true, message: None };
        *lock(&self.session) = Some(Session {
            id,
            view: view.clone(),
            stdin: child.stdin.take().map(|s| Arc::new(tokio::sync::Mutex::new(s))),
            stop: Some(stop_tx),
            code_sent: false,
            last_error: None,
        });

        let stdout = child.stdout.take().map(|out| {
            let me = self.clone();
            tokio::spawn(each_line(out, move |line| {
                if let Some(url) = extract_url(line) {
                    me.update(id, |s| {
                        if s.view.url.is_none() {
                            s.view.url = Some(url);
                        }
                    });
                }
            }))
        });
        let stderr = child.stderr.take().map(|err| {
            let me = self.clone();
            tokio::spawn(each_line(err, move |line| {
                let line = clip(line);
                if line.is_empty() {
                    return;
                }
                me.update(id, |s| {
                    if s.code_sent {
                        s.view.message = Some(line.clone());
                    }
                    s.last_error = Some(line);
                });
            }))
        });

        let me = self.clone();
        let command = command.clone();
        tokio::spawn(async move {
            // `None` inside: it ran out of time. `None` outside: the owner stopped it.
            let ended = tokio::select! {
                exit = tokio::time::timeout(LOGIN_TIMEOUT, child.wait()) => Some(match exit {
                    Ok(Ok(status)) => Some(status.success()),
                    Ok(Err(_)) => Some(false),
                    Err(_) => None,
                }),
                _ = stop_rx => None,
            };
            let Some(ended) = ended else {
                let _ = child.kill().await;
                return;
            };
            if ended.is_none() {
                let _ = child.kill().await;
            }
            for reader in [stdout, stderr].into_iter().flatten() {
                let _ = tokio::time::timeout(Duration::from_secs(2), reader).await;
            }
            me.finish(id, ended, &command).await;
        });
        Ok(view)
    }

    async fn finish(&self, id: u64, ended: Option<bool>, command: &LoginCommand) {
        let confirmed = if ended == Some(true) {
            let status = claude_status(&command.program, &command.status_env).await;
            status.signed_in && matches!(status.kind, Some(SignInKind::Subscription) | None)
        } else {
            false
        };
        let mut changed = false;
        self.update(id, |s| {
            if s.view.state != LoginState::Waiting {
                return;
            }
            s.stdin = None;
            s.stop = None;
            s.view.url = None;
            if confirmed {
                s.view.state = LoginState::Done;
                s.view.message = None;
                changed = true;
            } else {
                s.view.state = LoginState::Failed;
                s.view.message = Some(match ended {
                    None => "The sign-in took too long. Start again.".into(),
                    Some(_) => s
                        .last_error
                        .clone()
                        .unwrap_or_else(|| "Couldn’t confirm your Claude sign-in. Please try again.".into()),
                });
            }
        });
        if changed {
            self.revision.send_modify(|r| *r = r.wrapping_add(1));
        }
    }

    /// Sends the code from the sign-in page (its first word, as Claude Code expects one line).
    pub(crate) async fn code(&self, code: &str) -> Result<LoginView, ProviderError> {
        let word = code.split_whitespace().next().unwrap_or_default();
        if word.is_empty() || word.len() > MAX_CODE {
            return Err(ProviderError::Invalid("Paste the code from the sign-in page.".into()));
        }
        let (id, stdin) = {
            let mut guard = lock(&self.session);
            let session = guard
                .as_mut()
                .filter(|s| s.view.state == LoginState::Waiting)
                .ok_or_else(|| ProviderError::Conflict("No sign-in is waiting for a code.".into()))?;
            let stdin = session
                .stdin
                .clone()
                .ok_or_else(|| ProviderError::Conflict("No sign-in is waiting for a code.".into()))?;
            session.code_sent = true;
            session.view.message = None;
            (session.id, stdin)
        };
        let mut pipe = stdin.lock().await;
        let written = pipe.write_all(format!("{word}\n").as_bytes()).await.and(pipe.flush().await);
        drop(pipe);
        if written.is_err() {
            self.update(id, |s| s.view.message = Some("Claude Code stopped listening. Start again.".into()));
        }
        self.view().ok_or_else(|| ProviderError::Conflict("No sign-in is waiting for a code.".into()))
    }

    /// Stops a sign-in that is waiting.
    pub(crate) fn cancel(&self) -> Option<LoginView> {
        let mut guard = lock(&self.session);
        let session = guard.as_mut()?;
        if session.view.state == LoginState::Waiting {
            if let Some(stop) = session.stop.take() {
                let _ = stop.send(());
            }
            session.stdin = None;
            session.view = LoginView { state: LoginState::Cancelled, url: None, accepts_code: true, message: None };
        }
        Some(session.view.clone())
    }

    /// Signs Claude Code out and forgets the last sign-in.
    pub(crate) async fn sign_out(&self, program: &Path, env: &CliEnv) -> Result<(), ProviderError> {
        self.cancel();
        let run = capture(program, &["auth", "logout"], env, LOGOUT_TIMEOUT)
            .await
            .ok_or_else(|| ProviderError::Unavailable("Claude Code could not sign out.".into()))?;
        *lock(&self.session) = None;
        self.revision.send_modify(|r| *r = r.wrapping_add(1));
        if run.code == Some(0) {
            Ok(())
        } else {
            Err(ProviderError::Unavailable(clip(
                run.stderr.lines().last().unwrap_or("Claude Code could not sign out."),
            )))
        }
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    /// A fake `claude`: `auth login` prints an address, reads a code; `good` signs in, anything else is refused on
    /// the error output and the program goes on waiting, as Claude Code does; `fail` ends it. `auth status` answers
    /// from a marker file. The environment it saw is written down so a test can look for keys.
    const FAKE_CLAUDE: &str = r#"#!/bin/sh
dir="$(dirname "$0")"
case "$1 $2" in
"auth login")
  env > "$dir/login-env"
  echo "Opening browser. If it does not open, visit: https://claude.ai/oauth/authorize?code=true&state=abc."
  while read code; do
    case "$code" in
      good) touch "$dir/signed-in"; exit 0 ;;
      fail) echo "OAuth error: invalid_grant" >&2; exit 1 ;;
      *) echo "Invalid code. Paste the whole code." >&2 ;;
    esac
  done
  exit 1 ;;
"auth status")
  if [ -f "$dir/signed-in" ]; then echo '{"loggedIn":true,"authMethod":"claude.ai","subscriptionType":"max"}'; exit 0; fi
  echo '{"loggedIn":false,"authMethod":"none"}'; exit 1 ;;
"auth logout")
  rm -f "$dir/signed-in"; exit 0 ;;
esac
exit 2
"#;

    struct Fixture {
        _dir: tempfile::TempDir,
        root: PathBuf,
        command: LoginCommand,
        login: ClaudeLogin,
        revision: watch::Receiver<u64>,
    }

    #[expect(clippy::unwrap_used, reason = "a test fixture")]
    fn fixture() -> Fixture {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().to_path_buf();
        let program = root.join("claude");
        cutroom_core::fixtures::write_program(&program, FAKE_CLAUDE).unwrap();
        let sign_in_env = CliEnv { remove: vec!["ANTHROPIC_API_KEY"], set: Vec::new() };
        let command = LoginCommand { program, sign_in_env: sign_in_env.clone(), status_env: sign_in_env };
        let (tx, revision) = watch::channel(0);
        Fixture { _dir: dir, root, command, login: ClaudeLogin::new(Arc::new(tx)), revision }
    }

    #[expect(clippy::unwrap_used, reason = "a test helper; the caller asserts on what it returns")]
    async fn until(login: &ClaudeLogin, ok: impl Fn(&LoginView) -> bool) -> LoginView {
        for _ in 0..250 {
            if let Some(view) = login.view().filter(|v| ok(v)) {
                return view;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        login.view().unwrap()
    }

    #[test]
    fn finds_the_sign_in_address() {
        assert_eq!(
            extract_url("visit: https://claude.ai/oauth/authorize?x=1&y=2."),
            Some("https://claude.ai/oauth/authorize?x=1&y=2".into())
        );
        assert_eq!(extract_url("go to http://localhost:54545/callback"), None);
        assert_eq!(extract_url("no address"), None);
    }

    #[tokio::test]
    async fn a_good_code_signs_in_and_restarts_the_host() {
        let mut f = fixture();
        let started = f.login.start(&f.command).unwrap();
        assert_eq!(started.state, LoginState::Waiting);
        let shown = until(&f.login, |v| v.url.is_some()).await;
        assert_eq!(shown.url.as_deref(), Some("https://claude.ai/oauth/authorize?code=true&state=abc"));
        f.login.code("good extra-words").await.unwrap();
        let done = until(&f.login, |v| v.state != LoginState::Waiting).await;
        assert_eq!(done.state, LoginState::Done, "{done:?}");
        assert!(done.url.is_none());
        assert!(f.revision.has_changed().unwrap());
        assert_eq!(*f.revision.borrow_and_update(), 1);
    }

    #[tokio::test]
    async fn a_bad_code_is_answered_and_the_sign_in_keeps_waiting() {
        let f = fixture();
        f.login.start(&f.command).unwrap();
        until(&f.login, |v| v.url.is_some()).await;
        f.login.code("half-a-code").await.unwrap();
        let said = until(&f.login, |v| v.message.is_some()).await;
        assert_eq!(said.state, LoginState::Waiting);
        assert_eq!(said.message.as_deref(), Some("Invalid code. Paste the whole code."));
        f.login.code("fail").await.unwrap();
        let failed = until(&f.login, |v| v.state != LoginState::Waiting).await;
        assert_eq!(failed.state, LoginState::Failed);
        assert_eq!(failed.message.as_deref(), Some("OAuth error: invalid_grant"));
        assert!(!f.revision.has_changed().unwrap());
    }

    #[tokio::test]
    async fn cancel_stops_it_and_a_code_is_then_refused() {
        let f = fixture();
        f.login.start(&f.command).unwrap();
        until(&f.login, |v| v.url.is_some()).await;
        assert_eq!(f.login.cancel().unwrap().state, LoginState::Cancelled);
        assert!(matches!(f.login.code("good").await, Err(ProviderError::Conflict(_))));
        tokio::time::sleep(Duration::from_millis(200)).await;
        assert_eq!(f.login.view().unwrap().state, LoginState::Cancelled);
        assert!(!f.root.join("signed-in").exists());
    }

    #[tokio::test]
    async fn the_sign_in_runs_without_the_removed_variables() {
        let f = fixture();
        let mut command = f.command.clone();
        // HOME is always in the test's own environment, so its absence shows the removal reached the child.
        command.sign_in_env.remove.push("HOME");
        command.sign_in_env.set.push(("CUTROOM_MARK".into(), "seen".into()));
        f.login.start(&command).unwrap();
        until(&f.login, |v| v.url.is_some()).await;
        let env = std::fs::read_to_string(f.root.join("login-env")).unwrap();
        assert!(env.lines().any(|l| l == "CUTROOM_MARK=seen"));
        assert!(!env.lines().any(|l| l.starts_with("HOME=")));
        f.login.cancel();
    }

    #[tokio::test]
    async fn sign_out_forgets_the_sign_in() {
        let mut f = fixture();
        std::fs::write(f.root.join("signed-in"), "").unwrap();
        f.login.sign_out(&f.command.program, &f.command.sign_in_env).await.unwrap();
        assert!(!f.root.join("signed-in").exists());
        assert!(f.login.view().is_none());
        assert_eq!(*f.revision.borrow_and_update(), 1);
    }

    #[tokio::test]
    async fn a_missing_program_is_said_plainly() {
        let f = fixture();
        let mut command = f.command.clone();
        command.program = f.root.join("not-there");
        assert!(matches!(f.login.start(&command), Err(ProviderError::Unavailable(_))));
    }
}
