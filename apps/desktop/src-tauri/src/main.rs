//! `OpenCutRoom` for the desktop: `cutroom`'s server runs in this process on a loopback port behind a random token, one
//! window shows its page, and Scarlet's engine, Node, the headless browser and whisper.cpp ship beside the app.
//!
//! `opencutroom transcribe ...` is passed to the bundled `cutroom` command, for an engine setting that names this
//! program as its transcription adapter.

mod app;
mod downloads;
mod env;
mod layout;
mod lifecycle;
mod menu;
mod navigation;
mod net;
mod server;
mod settings;
mod window;

use std::error::Error;
use std::ffi::OsString;
use std::os::unix::process::CommandExt;
use std::process::{Command, ExitCode};

use crate::layout::{Layout, Os};
use crate::settings::Folders;

const OS: Os = if cfg!(target_os = "macos") { Os::Mac } else { Os::Linux };

fn main() -> ExitCode {
    tracing_subscriber::fmt()
        .with_env_filter(tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| "info".into()))
        .with_writer(std::io::stderr)
        .init();
    match start() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            tracing::error!(%error, "OpenCutRoom could not start");
            ExitCode::FAILURE
        }
    }
}

fn start() -> Result<(), Box<dyn Error>> {
    let context: tauri::Context<tauri::Wry> = tauri::generate_context!();
    let exe = std::env::current_exe()?;
    let exe_dir = exe.parent().ok_or("the program has no folder")?;
    let resources = tauri::utils::platform::resource_dir(context.package_info(), &tauri::utils::Env::default())?;
    let layout = Layout::new(exe_dir, &resources, OS);
    let args: Vec<OsString> = std::env::args_os().skip(1).collect();

    if args.first().is_some_and(|first| first == "transcribe") {
        // `exec` returns only when it failed.
        return Err(Command::new(&layout.cutroom).args(&args).exec().into());
    }
    let missing = layout.missing();
    if !missing.is_empty() {
        return Err(format!("the package is incomplete, missing: {missing:?} (scripts/build_desktop.sh)").into());
    }

    let home = dirs::home_dir().ok_or("no home folder")?;
    let data = dirs::data_dir().ok_or("no data folder")?.join(&context.config().identifier);
    let videos = dirs::video_dir().unwrap_or_else(|| home.join("Videos"));
    let env_var = |key: &str| std::env::var(key).ok().filter(|v| !v.is_empty());
    let folders = Folders::new(OS, &home, &data, &videos, env_var, std::path::Path::exists);

    // Changing this process's environment in place is unsafe in Rust, so the program starts itself again with the
    // environment its children need. `exec` keeps the process id, which marks the second pass.
    let pid = std::process::id();
    if std::env::var(env::MARK).ok() != Some(pid.to_string()) {
        let node_bins = env::newest_node_bins(&home.join(".nvm/versions/node"));
        let host = env::Host {
            home: &home,
            data: &folders.data,
            bin_dir: &layout.bin_dir,
            chrome: layout.chrome.is_file().then_some(layout.chrome.as_path()),
            node_bins: &node_bins,
            pid,
        };
        let changes = env::changes(host, |key| std::env::var_os(key));
        let mut again = Command::new(&exe);
        again.args(&args);
        for name in changes.remove {
            again.env_remove(name);
        }
        return Err(again.envs(changes.set).exec().into());
    }

    for folder in [&folders.data, &folders.films] {
        std::fs::create_dir_all(folder).map_err(|e| format!("{}: {e}", folder.display()))?;
    }
    app::run(context, layout, folders)
}
