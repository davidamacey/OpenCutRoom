//! Builds the engine's and the assistant host's launch descriptions from [`Config`].

use std::ffi::OsString;
use std::path::PathBuf;
use std::time::Duration;

use cutroom_core::{Config, EngineProgram};

use crate::agent::AgentLaunch;
use crate::supervisor::EngineLaunch;

/// Names of every `CUTROOM_*` variable in this process's environment. Children never inherit them: they hold the
/// password and the suite keys.
#[must_use]
pub fn cutroom_env_names() -> Vec<OsString> {
    cutroom_names(std::env::vars_os().map(|(k, _)| k))
}

fn cutroom_names(names: impl Iterator<Item = OsString>) -> Vec<OsString> {
    names.filter(|k| k.to_string_lossy().starts_with("CUTROOM_")).collect()
}

/// `cutroom-mcp`'s tools that only read, which the engine also gives a request's helpers.
const HELPER_TOOLS: &str = "find_moments,media_facts,media_overview,cues_get";

/// The engine's launch: `node <scarlet>/apps/server/dist/cli.js` or the single binary, `--data <data>/library`.
/// `skills_seed` is the merged folder from [`crate::skills::build_seed`], when it could be built. With
/// `speakers_from_outside` Scarlet waits for `cutroom` to say who speaks in a recording before it looks for itself.
#[must_use]
pub fn engine(config: &Config, skills_seed: Option<PathBuf>, speakers_from_outside: bool) -> EngineLaunch {
    let (program, args, work_dir) = match &config.engine {
        EngineProgram::Source { node, scarlet } => {
            (node.clone(), vec![scarlet.join("apps/server/dist/cli.js").into_os_string()], scarlet.clone())
        }
        EngineProgram::Binary(bin) => (bin.clone(), Vec::new(), config.data_dir.clone()),
    };
    let data_dir = config.engine_data_dir();
    let mut env: Vec<(OsString, OsString)> = vec![
        ("SCARLET_DATA".into(), data_dir.clone().into_os_string()),
        ("SCARLET_HOME".into(), config.agent_home.clone().into_os_string()),
        ("SCARLET_SAMPLE_DIR".into(), config.sample_dir.clone().into_os_string()),
        ("SCARLET_TELEMETRY_ENABLED".into(), "false".into()),
        // Device-export autosave goes beside the handoff folders, not to ~/Videos.
        ("SCARLET_EXPORTS_DIR".into(), config.exports_dir.clone().into_os_string()),
        ("SCARLET_HELPER_TOOLS".into(), HELPER_TOOLS.into()),
    ];
    if let Some(seed) = skills_seed {
        env.push(("SCARLET_SKILLS_SEED".into(), seed.into_os_string()));
    }
    if speakers_from_outside {
        env.push(("SCARLET_SPEAKERS".into(), "external".into()));
    }
    EngineLaunch {
        program,
        args,
        work_dir,
        data_dir,
        port: config.engine_port,
        env,
        env_remove: child_env_remove(),
        ready_timeout: Duration::from_secs(180),
        stop_grace: Duration::from_secs(15),
    }
}

/// Where the assistant host's stdin watcher ([`crate::agent::EXIT_ON_EOF`]) is written.
#[must_use]
pub fn exit_on_eof_path(config: &Config) -> PathBuf {
    config.runtime_dir().join("exit-on-eof.cjs")
}

/// Variables no child inherits: `cutroom`'s own (`CUTROOM_*`: the password and suite keys) and the model keys and
/// endpoints, which reach the assistant host only through [`crate::providers::Providers::host_env`].
#[must_use]
pub fn child_env_remove() -> Vec<OsString> {
    let mut names = cutroom_env_names();
    names.extend(crate::providers::HOST_ENV_REMOVE.iter().map(OsString::from));
    names
}

/// The assistant host's launch. `exit_on_eof` is the written preload ([`crate::agent::write_exit_on_eof`]).
#[must_use]
pub fn agent(config: &Config, exit_on_eof: Option<PathBuf>) -> AgentLaunch {
    AgentLaunch {
        node: config.node.clone(),
        cli: config.scarlet_dir.join("apps/agent/dist/cli.js"),
        work_dir: config.scarlet_dir.clone(),
        home: config.agent_home.clone(),
        token_file: config.engine_data_dir().join("access-token"),
        mcp_cli: config.mcp_cli.clone(),
        env_remove: child_env_remove(),
        exit_on_eof,
    }
}

/// Where Scarlet's stock skills are in the source tree.
#[must_use]
pub fn scarlet_skills(config: &Config) -> PathBuf {
    config.scarlet_dir.join("skills")
}

/// Where the merged skills folder is built.
#[must_use]
pub fn skills_seed_dir(config: &Config) -> PathBuf {
    config.runtime_dir().join("skills-seed")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_child_inherits_what_is_ours() {
        let ours = ["CUTROOM_PASSWORD", "CUTROOM_DB_HOST", "CUTROOM_DB_PASSWORD_FILE"].map(OsString::from);
        let all = ours.iter().cloned().chain(["PATH".into(), "HOME".into()]);
        assert_eq!(cutroom_names(all), ours);
    }

    #[test]
    fn source_engine_runs_the_cli_with_the_seed_and_no_telemetry() {
        let config = Config::from_lookup(|k| match k {
            "CUTROOM_ACCESS_TOKEN" => Some("t".into()),
            "CUTROOM_DATA" => Some("/d".into()),
            "CUTROOM_SCARLET" => Some("/s".into()),
            _ => None,
        })
        .unwrap();
        let launch = engine(&config, Some("/d/cutroom/skills-seed".into()), false);
        assert_eq!(launch.program, PathBuf::from("node"));
        assert_eq!(launch.args, vec![OsString::from("/s/apps/server/dist/cli.js")]);
        assert_eq!(launch.data_dir, PathBuf::from("/d/library"));
        let env = |k: &str| launch.env.iter().find(|(n, _)| n == k).map(|(_, v)| v.clone());
        assert_eq!(env("SCARLET_TELEMETRY_ENABLED"), Some("false".into()));
        assert_eq!(env("SCARLET_SKILLS_SEED"), Some("/d/cutroom/skills-seed".into()));
        // The reading tools `cutroom-mcp` adds, so a request's helpers can call them.
        assert_eq!(env("SCARLET_HELPER_TOOLS"), Some("find_moments,media_facts,media_overview,cues_get".into()));
        assert_eq!(env("SCARLET_SPEAKERS"), None);
        let waiting = engine(&config, None, true).env;
        assert!(waiting.contains(&("SCARLET_SPEAKERS".into(), "external".into())), "{waiting:?}");
        let host = agent(&config, Some(exit_on_eof_path(&config)));
        assert_eq!(host.token_file, PathBuf::from("/d/library/access-token"));
        assert_eq!(host.exit_on_eof, Some(PathBuf::from("/d/cutroom/exit-on-eof.cjs")));
        for removed in ["ANTHROPIC_API_KEY", "OPENROUTER_API_KEY"] {
            assert!(host.env_remove.iter().any(|n| n == removed), "{removed}");
            assert!(launch.env_remove.iter().any(|n| n == removed), "{removed}");
        }
    }
}
