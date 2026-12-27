//! `OpenCutRoom` for the desktop: `cutroom`'s server runs in this process on a loopback port behind a random token, one
//! window shows its page, and Scarlet's engine, Node, the headless browser and whisper.cpp ship beside the app.
//!
//! Called the way the engine calls its transcription adapter, it passes the call to the bundled `cutroom` command.

// A window program on Windows: a release build opens no console beside the app.
#![cfg_attr(all(target_os = "windows", not(debug_assertions)), windows_subsystem = "windows")]

mod app;
mod downloads;
mod env;
mod layout;
mod lifecycle;
mod logging;
mod menu;
mod navigation;
mod net;
mod platform;
mod server;
mod settings;
mod window;

use std::error::Error;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};

use crate::layout::Layout;
use crate::platform::Os;
use crate::settings::Folders;

fn main() -> ExitCode {
    // First, so every program started from here on ends with this one (Windows).
    #[cfg(target_os = "windows")]
    let contained = platform::contain_from_start();
    let args: Vec<OsString> = std::env::args_os().skip(1).collect();
    let context: tauri::Context<tauri::Wry> = tauri::generate_context!();
    let logs = dirs::home_dir()
        .zip(dirs::data_local_dir())
        .map(|(home, local)| Os::CURRENT.log_dir(&home, &local, &context.config().identifier));
    logging::init(logs.as_deref());
    #[cfg(target_os = "windows")]
    if let Err(error) = contained {
        tracing::warn!(%error, "programs the app starts may outlive it");
    }
    start(context, &args, logs).unwrap_or_else(|error| {
        tracing::error!(%error, "OpenCutRoom could not start");
        ExitCode::FAILURE
    })
}

fn start(
    context: tauri::Context<tauri::Wry>,
    args: &[OsString],
    logs: Option<PathBuf>,
) -> Result<ExitCode, Box<dyn Error>> {
    let exe = std::env::current_exe()?;
    let exe_dir = exe.parent().ok_or("the program has no folder")?;
    let resources = tauri::utils::platform::resource_dir(context.package_info(), &tauri::utils::Env::default())?;
    // Windows gives `\\?\` paths here, which Node cannot run a script from.
    let layout = Layout::new(exe_dir, dunce::simplified(&resources), Os::CURRENT);

    if Os::CURRENT.is_adapter_call(args) {
        let mut adapter = Command::new(&layout.cutroom);
        adapter.args(args);
        return Ok(platform::hand_over(adapter)?);
    }
    let missing = layout.missing();
    if !missing.is_empty() {
        return Err(format!("the package is incomplete, missing: {missing:?} (scripts/build_desktop.*)").into());
    }

    let home = dirs::home_dir().ok_or("no home folder")?;
    let data = dirs::data_dir().ok_or("no data folder")?.join(&context.config().identifier);
    let videos = dirs::video_dir().unwrap_or_else(|| home.join("Videos"));
    let browsable: Vec<PathBuf> =
        [Some(videos.clone()), dirs::picture_dir(), dirs::desktop_dir(), dirs::download_dir()]
            .into_iter()
            .flatten()
            .collect();
    let env_var = |key: &str| std::env::var(key).ok().filter(|v| !v.is_empty());
    let folders = Folders::open(&data, &videos, &browsable, env_var, Path::exists)
        .map_err(|e| format!("{}: {e}", data.display()))?;

    // Changing this process's environment in place is unsafe in Rust, so the program starts itself again with the
    // environment its children need.
    if !args.iter().any(|arg| arg == env::READY) {
        let node_bins = env::newest_node_bins(&home.join(".nvm").join("versions").join("node"));
        let host = env::Host {
            os: Os::CURRENT,
            home: &home,
            bin_dir: &layout.bin_dir,
            chrome: layout.chrome.is_file().then_some(layout.chrome.as_path()),
            node_bins: &node_bins,
        };
        let changes = env::changes(host, |key| std::env::var_os(key));
        let mut again = Command::new(&exe);
        again.args(args).arg(env::READY);
        for name in changes.remove {
            again.env_remove(name);
        }
        again.envs(changes.set);
        return Ok(platform::hand_over(again)?);
    }

    for folder in [&folders.data, &folders.films, &folders.handoff] {
        std::fs::create_dir_all(folder).map_err(|e| format!("{}: {e}", folder.display()))?;
    }
    if let Err(error) = platform::keep_private(&folders.data) {
        tracing::warn!(%error, "other users of this computer may be able to read the app's data folder");
    }
    if let Err(error) = platform::contain_app_children() {
        tracing::warn!(%error, "programs the app starts may outlive it after a crash");
    }
    app::run(context, layout, folders, logs)?;
    Ok(ExitCode::SUCCESS)
}
