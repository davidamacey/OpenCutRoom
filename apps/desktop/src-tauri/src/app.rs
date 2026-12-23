//! The Tauri application: one window over the server, and an exit that waits for the server to stop.

use std::error::Error;
use std::path::PathBuf;

use tauri::{AppHandle, Context, Manager, RunEvent, Wry};

use crate::layout::Layout;
use crate::lifecycle::{Exit, Lifecycle};
use crate::platform::Os;
use crate::server::Server;
use crate::settings::{Folders, MEDIA_LIST};
use crate::{menu, platform, window};

/// Runs the app until it exits. `logs` is the log folder.
pub fn run(
    context: Context<Wry>,
    layout: Layout,
    folders: Folders,
    logs: Option<PathBuf>,
) -> Result<(), Box<dyn Error>> {
    let mut builder = tauri::Builder::default();
    // First, so a second launch never starts a second server on the same library. macOS keeps one instance of an
    // app by itself, and the plugin has crashed an app at launch there (standards/18-tauri-desktop.md).
    if Os::CURRENT.single_instance_plugin() {
        builder = builder.plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| window::focus(app)));
    }
    let app = builder
        .setup(move |app| {
            let handle = app.handle().clone();
            let (server, address) = Server::start(&handle, &layout, &folders)?;
            app.manage(Lifecycle::new(server));
            menu::install(&handle, address.port, folders.data.join(MEDIA_LIST), logs)?;
            window::open(&handle, &address)?;
            exit_on_signals(&handle);
            Ok(())
        })
        .on_menu_event(|app, event| menu::on_event(app, &event))
        .build(context)?;
    app.run(|app, event| {
        if let RunEvent::ExitRequested { api, code, .. } = event {
            let Some(life) = app.try_state::<Lifecycle<Server>>() else {
                return;
            };
            match life.request() {
                Exit::Go => {}
                Exit::Wait => api.prevent_exit(),
                Exit::Stop(server) => {
                    api.prevent_exit();
                    window::hide(app);
                    stop_then_exit(app.clone(), server, code.unwrap_or(0));
                }
            }
        }
    });
    Ok(())
}

fn stop_then_exit(app: AppHandle, server: Server, code: i32) {
    tauri::async_runtime::spawn(async move {
        server.stop().await;
        app.state::<Lifecycle<Server>>().stopped();
        app.exit(code);
    });
}

fn exit_on_signals(app: &AppHandle) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        match platform::exit_signal().await {
            Ok(()) => app.exit(0),
            Err(error) => tracing::warn!(%error, "cannot watch for a logout or Ctrl+C"),
        }
    });
}
