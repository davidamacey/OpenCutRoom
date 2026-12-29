//! Finding the agent programs and asking Claude Code whether it is signed in.
//!
//! As Scarlet's host does (`apps/agent/src/detect.ts` at v0.1.1683): each program is the first copy on `PATH`
//! (`opencode` also in `~/.opencode/bin`; Scarlet's host also takes `codex` from the macOS desktop apps that bundle it,
//! which is not done here), its version comes from `--version`, and Claude Code's sign-in from `claude auth status`, which
//! prints JSON and exits 1 when signed out. Its `authMethod` is one of `none`, `claude.ai`, `oauth_token`, `api_key`,
//! `api_key_helper` or `third_party` (code.claude.com/docs/en/cli-reference, "claude auth status"). Every run has a
//! deadline and reads a bounded amount of output.

use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use tokio::io::{AsyncRead, AsyncReadExt};
use tokio::process::Command;
use utoipa::ToSchema;

/// Most output kept from one run of a program.
const MAX_OUTPUT: u64 = 64 * 1024;
/// `--version` deadline.
const VERSION_TIMEOUT: Duration = Duration::from_secs(10);
/// `claude auth status` deadline (as the web host's 20 s).
pub(crate) const STATUS_TIMEOUT: Duration = Duration::from_secs(20);

/// The agent programs Scarlet can run.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum CliId {
    /// Claude Code (`claude`); also runs Ollama, LM Studio, `OpenRouter` and custom endpoints.
    Claude,
    /// `OpenAI` Codex (`codex`).
    Codex,
    /// Google's Antigravity CLI (`agy`), Scarlet's `gemini` agent.
    Gemini,
    /// `OpenCode` (`opencode`).
    Opencode,
}

impl CliId {
    /// Every program, in the order the settings page lists them.
    pub(crate) const ALL: [Self; 4] = [Self::Claude, Self::Codex, Self::Gemini, Self::Opencode];

    /// The program's name on `PATH` (Scarlet `cliBinary`).
    pub(crate) fn binary(self) -> &'static str {
        match self {
            Self::Claude => "claude",
            Self::Codex => "codex",
            Self::Gemini => "agy",
            Self::Opencode => "opencode",
        }
    }
}

/// How Claude Code is signed in.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum SignInKind {
    /// A Claude subscription (`claude.ai` sign-in or `oauth_token`).
    Subscription,
    /// An API key (`api_key`, `api_key_helper`).
    ApiKey,
    /// Something else (`third_party`: a cloud provider).
    Other,
}

/// What `claude auth status` said.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct ClaudeStatus {
    pub(crate) signed_in: bool,
    pub(crate) kind: Option<SignInKind>,
    pub(crate) plan: Option<String>,
}

/// The environment a program runs with: cutroom's own, without `remove`, plus `set`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct CliEnv {
    pub(crate) remove: Vec<&'static str>,
    pub(crate) set: Vec<(String, String)>,
}

impl CliEnv {
    pub(crate) fn apply(&self, cmd: &mut Command) {
        for name in &self.remove {
            cmd.env_remove(name);
        }
        cmd.envs(self.set.iter().map(|(k, v)| (k, v)));
    }
}

/// What a program printed and how it ended.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Captured {
    pub(crate) code: Option<i32>,
    pub(crate) stdout: String,
    pub(crate) stderr: String,
}

/// The first copy of `name` on `path` that is an executable file; `name` itself when it is a path.
pub(crate) fn find_program(name: &OsStr, path: &OsStr, home: Option<&Path>) -> Option<PathBuf> {
    let as_path = Path::new(name);
    if as_path.components().count() > 1 {
        return is_executable(as_path).then(|| as_path.to_path_buf());
    }
    let mut dirs: Vec<PathBuf> = std::env::split_paths(path).filter(|d| !d.as_os_str().is_empty()).collect();
    if name == "opencode"
        && let Some(home) = home
    {
        dirs.push(home.join(".opencode").join("bin"));
    }
    dirs.into_iter().map(|dir| dir.join(name)).find(|candidate| is_executable(candidate))
}

fn is_executable(path: &Path) -> bool {
    let Ok(meta) = std::fs::metadata(path) else { return false };
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        meta.is_file() && meta.permissions().mode() & 0o111 != 0
    }
    #[cfg(not(unix))]
    {
        meta.is_file()
    }
}

async fn read_bounded<R: AsyncRead + Unpin>(stream: Option<R>) -> String {
    let mut out = Vec::new();
    if let Some(stream) = stream {
        // A read error ends the output early; what was read is still worth parsing.
        let _ = stream.take(MAX_OUTPUT).read_to_end(&mut out).await;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Runs `program args` with `env`, stdin closed, and returns what it printed; `None` when it could not start or
/// did not finish by `timeout` (it is killed then).
pub(crate) async fn capture(program: &Path, args: &[&str], env: &CliEnv, timeout: Duration) -> Option<Captured> {
    let mut cmd = Command::new(program);
    cmd.args(args).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).kill_on_drop(true);
    env.apply(&mut cmd);
    let mut child = cmd.spawn().ok()?;
    let (stdout, stderr) = (child.stdout.take(), child.stderr.take());
    let run = async {
        let (out, err, status) = tokio::join!(read_bounded(stdout), read_bounded(stderr), child.wait());
        Captured { code: status.ok().and_then(|s| s.code()), stdout: out, stderr: err }
    };
    tokio::time::timeout(timeout, run).await.ok()
}

/// The first `x.y.z` version in a program's output.
pub(crate) fn parse_version(text: &str) -> Option<String> {
    text.split(|c: char| c.is_whitespace() || c == '(' || c == ')' || c == ',').find_map(|word| {
        let word = word.trim_start_matches('v');
        let mut parts = word.split('.');
        let numeric = |p: Option<&str>| p.is_some_and(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()));
        let looks = numeric(parts.next()) && numeric(parts.next()) && {
            let third = parts.next().unwrap_or_default();
            third.bytes().next().is_some_and(|b| b.is_ascii_digit())
        };
        looks.then(|| word.to_owned())
    })
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct StatusJson {
    logged_in: Option<bool>,
    auth_method: Option<String>,
    subscription_type: Option<String>,
}

/// Reads `claude auth status`: its JSON when there is some, else its words (older versions).
pub(crate) fn parse_claude_status(run: &Captured) -> ClaudeStatus {
    if let Ok(json) = serde_json::from_str::<StatusJson>(run.stdout.trim()) {
        let kind = match json.auth_method.as_deref() {
            Some("claude.ai" | "oauth_token") => Some(SignInKind::Subscription),
            Some("api_key" | "api_key_helper") => Some(SignInKind::ApiKey),
            Some("none") | None => None,
            Some(_) => Some(SignInKind::Other),
        };
        let signed_in = json.logged_in.unwrap_or(run.code == Some(0) && kind.is_some());
        return ClaudeStatus {
            signed_in,
            kind: kind.filter(|_| signed_in),
            plan: json.subscription_type.filter(|p| signed_in && !p.trim().is_empty()),
        };
    }
    let words = format!("{}\n{}", run.stdout, run.stderr).to_lowercase();
    let signed_out = ["not logged in", "not signed in", "not authenticated", "unauthenticated", "run /login"]
        .iter()
        .any(|w| words.contains(w));
    ClaudeStatus {
        signed_in: !signed_out && run.code == Some(0) && words.contains("logged in"),
        kind: None,
        plan: None,
    }
}

/// One program found, or not.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Found {
    pub(crate) id: CliId,
    pub(crate) program: Option<PathBuf>,
    pub(crate) version: Option<String>,
}

/// Where to look for programs.
#[derive(Clone, Debug)]
pub(crate) struct Search {
    pub(crate) path: OsString,
    pub(crate) home: Option<PathBuf>,
    /// The Claude Code program cutroom was configured with (a name or a path).
    pub(crate) claude: PathBuf,
}

impl Search {
    /// Where `id`'s program is. Looked for on the blocking pool: it reads the disk once for each `PATH` folder.
    pub(crate) async fn locate(&self, id: CliId) -> Option<PathBuf> {
        let name = if id == CliId::Claude { self.claude.clone().into_os_string() } else { id.binary().into() };
        let (path, home) = (self.path.clone(), self.home.clone());
        let found = tokio::task::spawn_blocking(move || find_program(&name, &path, home.as_deref())).await;
        found.unwrap_or_else(|error| {
            tracing::warn!(%error, "looking for a program stopped");
            None
        })
    }
}

/// Every program with its version, asked side by side.
pub(crate) async fn find_all(search: &Search, env: &CliEnv) -> Vec<Found> {
    let ask = |id: CliId| async move {
        let program = search.locate(id).await;
        let version = match &program {
            Some(p) => capture(p, &["--version"], env, VERSION_TIMEOUT)
                .await
                .and_then(|run| parse_version(&format!("{}\n{}", run.stdout, run.stderr))),
            None => None,
        };
        Found { id, program, version }
    };
    let [a, b, c, d] = CliId::ALL;
    let (a, b, c, d) = tokio::join!(ask(a), ask(b), ask(c), ask(d));
    vec![a, b, c, d]
}

/// `claude auth status` with `env`; signed out when it can't be asked.
pub(crate) async fn claude_status(program: &Path, env: &CliEnv) -> ClaudeStatus {
    capture(program, &["auth", "status"], env, STATUS_TIMEOUT)
        .await
        .map(|run| parse_claude_status(&run))
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(code: i32, stdout: &str) -> Captured {
        Captured { code: Some(code), stdout: stdout.into(), stderr: String::new() }
    }

    #[test]
    fn reads_claude_auth_status_json() {
        let sub =
            parse_claude_status(&run(0, r#"{"loggedIn":true,"authMethod":"claude.ai","subscriptionType":"max"}"#));
        assert_eq!(
            sub,
            ClaudeStatus { signed_in: true, kind: Some(SignInKind::Subscription), plan: Some("max".into()) }
        );
        let token = parse_claude_status(&run(0, r#"{"loggedIn":true,"authMethod":"oauth_token"}"#));
        assert_eq!(token.kind, Some(SignInKind::Subscription));
        let key = parse_claude_status(&run(0, r#"{"loggedIn":true,"authMethod":"api_key"}"#));
        assert_eq!(key.kind, Some(SignInKind::ApiKey));
        let cloud = parse_claude_status(&run(0, r#"{"loggedIn":true,"authMethod":"third_party"}"#));
        assert_eq!(cloud.kind, Some(SignInKind::Other));
        let out = parse_claude_status(&run(1, r#"{"loggedIn":false,"authMethod":"none","subscriptionType":"max"}"#));
        assert_eq!(out, ClaudeStatus::default());
    }

    #[test]
    fn reads_older_claude_words() {
        assert!(parse_claude_status(&run(0, "Logged in as someone")).signed_in);
        assert!(!parse_claude_status(&run(1, "Not logged in. Run /login")).signed_in);
        assert!(!parse_claude_status(&run(0, "")).signed_in);
    }

    #[test]
    fn finds_versions() {
        assert_eq!(parse_version("2.1.318 (Claude Code)").as_deref(), Some("2.1.318"));
        assert_eq!(parse_version("codex-cli 0.98.0").as_deref(), Some("0.98.0"));
        assert_eq!(parse_version("opencode v1.2.3-beta.1").as_deref(), Some("1.2.3-beta.1"));
        assert_eq!(parse_version("no version here 1.2"), None);
    }

    #[cfg(unix)]
    #[test]
    fn finds_the_first_executable_copy_on_path() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let (a, b) = (dir.path().join("a"), dir.path().join("b"));
        std::fs::create_dir_all(&a).unwrap();
        std::fs::create_dir_all(&b).unwrap();
        std::fs::write(a.join("claude"), "").unwrap();
        std::fs::write(b.join("claude"), "#!/bin/sh\n").unwrap();
        std::fs::set_permissions(b.join("claude"), std::fs::Permissions::from_mode(0o755)).unwrap();
        let path = std::env::join_paths([&a, &b]).unwrap();
        assert_eq!(find_program(OsStr::new("claude"), &path, None), Some(b.join("claude")));
        assert_eq!(find_program(OsStr::new("codex"), &path, None), None);
        let opencode = dir.path().join(".opencode").join("bin");
        std::fs::create_dir_all(&opencode).unwrap();
        std::fs::write(opencode.join("opencode"), "#!/bin/sh\n").unwrap();
        std::fs::set_permissions(opencode.join("opencode"), std::fs::Permissions::from_mode(0o755)).unwrap();
        assert_eq!(find_program(OsStr::new("opencode"), &path, Some(dir.path())), Some(opencode.join("opencode")));
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn a_program_that_hangs_is_cut_off() {
        let started = std::time::Instant::now();
        let out = capture(Path::new("/bin/sleep"), &["30"], &CliEnv::default(), Duration::from_millis(200)).await;
        assert!(out.is_none());
        assert!(started.elapsed() < Duration::from_secs(5));
    }
}
