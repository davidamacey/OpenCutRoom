//! The Tauri application: one window over the server, and an exit that waits for the server to stop.

use std::error::Error;

use tauri::{AppHandle, Context, Manager, RunEvent, Wry};

use crate::layout::Layout;
use crate::lifecycle::{Exit, Lifecycle};
use crate::server::Server;
use crate::settings::Folders;
use crate::{menu, window};

/// Runs the app until it exits.
pub fn run(context: Context<Wry>, layout: Layout, folders: Folders) -> Result<(), Box<dyn Error>> {
    let app = tauri::Builder::default()
        // First, so a second launch never starts a second server on the same library.
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| window::focus(app)))
        .setup(move |app| {
            let handle = app.handle().clone();
            let (server, address) = Server::start(&handle, &layout, &folders)?;
            app.manage(Lifecycle::new(server));
            menu::install(&handle, address.port)?;
            window::open(&handle, &address)?;
            exit_on_signals(&handle)?;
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

/// Without this a logout or Ctrl+C ends the process at once and leaves the assistant host running.
fn exit_on_signals(app: &AppHandle) -> std::io::Result<()> {
    use tokio::signal::unix::{SignalKind, signal};

    // `signal` needs a runtime context, which `setup` is outside of.
    let runtime = tauri::async_runtime::handle();
    let _context = runtime.inner().enter();
    for kind in [SignalKind::interrupt(), SignalKind::terminate(), SignalKind::hangup()] {
        let mut stream = signal(kind)?;
        let app = app.clone();
        tauri::async_runtime::spawn(async move {
            if stream.recv().await.is_some() {
                app.exit(0);
            }
        });
    }
    Ok(())
}
