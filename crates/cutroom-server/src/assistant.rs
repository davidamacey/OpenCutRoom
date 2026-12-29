//! The assistant host and its models: the thin `/api/assistant*` handlers call [`Providers`](cutroom_engine::providers::Providers); this module starts the
//! host with the providers' environment, restarts it when they change, and runs the modalities proxy in front of a
//! local model. On a desktop it also names the files the assistant's shell and file tools must not read.

use std::path::PathBuf;
use std::time::Duration;

use cutroom_core::Config;
use cutroom_engine::AgentHandle;
use cutroom_engine::providers::{Mode, ProviderError};
use tokio_util::sync::CancellationToken;

use crate::error::ApiError;
use crate::state::AppState;

impl From<ProviderError> for ApiError {
    fn from(error: ProviderError) -> Self {
        if let ProviderError::Io { .. } = &error {
            tracing::error!(%error, "assistant settings");
        }
        let status =
            axum::http::StatusCode::from_u16(error.status()).unwrap_or(axum::http::StatusCode::INTERNAL_SERVER_ERROR);
        Self::new(status, error.code(), error.public_message())
    }
}

/// The files that hold a key, a token or a sign-in. The image's managed settings name the same ones for the web build
/// (`docker/claude-managed-settings.json`).
pub(crate) fn private_files(config: &Config) -> Vec<PathBuf> {
    let data = &config.data_dir;
    let mut files = vec![
        config.engine_data_dir().join("access-token"),
        config.engine_data_dir().join("desktop-session.json"),
        config.agent_home.join("cutroom-mcp.json"),
        config.agent_home.join("agent.json"),
        data.join("ai/providers.json"),
        data.join("ai/claude/.credentials.json"),
        data.join("ai/claude/.claude.json"),
        // In the data folder while `opencutroom.sh` packs or unpacks a backup.
        data.join("database.dump"),
    ];
    // Its log, and what `cutroom database move` leaves of it.
    for database in [config.database_path(), config.tool_keys_path()] {
        let name = database.into_os_string();
        files.extend(["", "-wal", "-shm", ".moved"].map(|suffix| {
            let mut file = name.clone();
            file.push(suffix);
            PathBuf::from(file)
        }));
    }
    files.extend(config.database.iter().map(|database| database.password_file.clone()));
    files
}

/// Folders of the same. Neither holds the folder a task works in, which Claude Code could not open again.
pub(crate) fn private_folders(config: &Config) -> [PathBuf; 2] {
    [config.data_dir.join("ai/claude/backups"), config.data_dir.join("secrets")]
}

/// `SCARLET_DENY_READ`: whole paths, joined as `PATH` is. Scarlet takes no backslash (Node takes `/` on Windows) and
/// starts no run on a list it can't keep, as when a path holds the separator.
fn deny_read(paths: impl Iterator<Item = PathBuf>) -> String {
    let separator = if cfg!(windows) { ";" } else { ":" };
    let whole = paths.map(|path| {
        let path = std::path::absolute(&path).unwrap_or(path);
        let text = path.to_string_lossy();
        if cfg!(windows) { text.replace('\\', "/") } else { text.into_owned() }
    });
    whole.collect::<Vec<_>>().join(separator)
}

/// The assistant host's whole extra environment: the providers' (keys, Claude's config folder), the pair `cutroom-mcp`
/// reaches `/api` with and, on a desktop, what is closed to it. Never log it.
#[must_use]
pub fn agent_env(state: &AppState) -> Vec<(String, String)> {
    let mut env = state.providers.host_env();
    env.push(("CUTROOM_API_URL".to_owned(), state.api_url.clone()));
    env.push(("CUTROOM_API_TOKEN".to_owned(), state.api_token.expose().to_owned()));
    if crate::mode(&state.config) == Mode::Desktop {
        let engine_secret = state.settings.get().transcribe_client_secret_file.clone().map(PathBuf::from);
        let files = private_files(&state.config).into_iter().chain(private_folders(&state.config)).chain(engine_secret);
        env.push(("SCARLET_DENY_READ".to_owned(), deny_read(files)));
    }
    env
}

/// Restarts the assistant host with the new environment each time the providers change (a save, a sign-in, a
/// sign-out). Ends with `shutdown`.
pub async fn follow_providers(state: AppState, agent: AgentHandle, shutdown: CancellationToken) {
    let mut changes = state.providers.subscribe();
    loop {
        tokio::select! {
            next = changes.changed() => if next.is_err() { return },
            () = shutdown.cancelled() => return,
        }
        // Let a burst of saves settle into one restart.
        tokio::time::sleep(Duration::from_millis(200)).await;
        changes.borrow_and_update();
        agent.set_env(agent_env(&state));
        agent.restart();
    }
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};

    use cutroom_core::Settings;

    use super::*;
    use crate::app_tests::harness;
    use crate::state::SettingsCache;

    fn closed(env: &[(String, String)]) -> Option<Vec<PathBuf>> {
        let value = env.iter().find(|(name, _)| name == "SCARLET_DENY_READ")?;
        Some(std::env::split_paths(&value.1).collect())
    }

    /// The image closes these with Claude Code's managed settings; a desktop has none of ours.
    #[tokio::test]
    async fn the_desktop_assistant_is_closed_to_every_file_that_holds_a_key() {
        let mut desktop = harness(true).await;
        let secret = "relative/engine-secret".to_owned();
        let settings = Settings { transcribe_client_secret_file: Some(secret.clone()), ..Settings::default() };
        desktop.state.settings = SettingsCache::new(settings);
        let paths = closed(&agent_env(&desktop.state)).expect("nothing is closed to the desktop assistant");

        let config = &desktop.state.config;
        let data = &config.data_dir;
        for path in [
            config.database_path(),
            data.join("tool_keys.sqlite-wal"),
            data.join("cutroom.sqlite.moved"),
            data.join("tool_keys.sqlite.moved"),
            data.join("database.dump"),
            data.join("ai/providers.json"),
            data.join("secrets"),
            config.agent_home.join("agent.json"),
            config.agent_home.join("cutroom-mcp.json"),
            config.engine_data_dir().join("access-token"),
            std::path::absolute(&secret).unwrap(),
        ] {
            assert!(paths.contains(&path), "{} is open", path.display());
        }
        assert!(paths.iter().all(|path| path.is_absolute()), "{paths:?}");
        // Claude Code can't open part of a closed folder again, so none may hold the folder a task works in.
        let tasks = config.agent_home.join("work/task");
        assert!(!paths.iter().any(|path| Path::new(&tasks).starts_with(path)), "{paths:?}");

        assert_eq!(closed(&agent_env(&harness(false).await.state)), None);
    }

    #[test]
    fn the_database_password_is_a_private_file() {
        let dir = tempfile::tempdir().unwrap();
        let password = dir.path().join("db");
        std::fs::write(&password, "a password").unwrap();
        let config = Config::from_lookup(|key| match key {
            "CUTROOM_ACCESS_TOKEN" => Some("t".into()),
            "CUTROOM_DB_HOST" => Some("postgres".into()),
            "CUTROOM_DB_PASSWORD_FILE" => Some(password.display().to_string()),
            _ => None,
        })
        .unwrap();
        assert!(private_files(&config).contains(&password));
    }
}
