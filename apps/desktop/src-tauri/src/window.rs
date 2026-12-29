//! The one window. It shows only our own server, without any Tauri API: the page is the same one the web build serves.

use std::path::PathBuf;

use tauri::webview::{DownloadEvent, NewWindowResponse, PermissionKind, PermissionResponse};
use tauri::{AppHandle, Manager, Url, WebviewUrl, WebviewWindowBuilder};

use crate::downloads::free_path;
use crate::navigation::{Route, route};
use crate::platform;
use crate::server::Address;

/// The window's label.
const LABEL: &str = "main";

fn route_url(url: &Url, port: u16) -> Route {
    route(url.scheme(), url.host_str(), url.port_or_known_default(), port)
}

/// Opens a link, file or folder in the user's own program.
pub fn open_outside(target: &str) {
    // Where a program started the ordinary way would close with the app, the platform has its own command; when that
    // fails too (a launcher that forbids leaving its job), the ordinary way still opens it.
    #[cfg(not(target_os = "macos"))]
    let detached = platform::opener_command(target).spawn().ok();
    #[cfg(target_os = "macos")]
    let detached: Option<std::process::Child> = None;
    if let Some(mut opener) = detached {
        // Collects its exit status, so no defunct process stays behind.
        std::thread::spawn(move || opener.wait());
    } else if let Err(error) = tauri_plugin_opener::open_url(target, None::<&str>) {
        tracing::warn!(%error, "could not open it outside the app");
    }
}

/// Opens the window on the server.
pub fn open(app: &AppHandle, address: &Address) -> Result<(), Box<dyn std::error::Error>> {
    let port = address.port;
    let handle = app.clone();
    let downloads: PathBuf = app.path().download_dir()?;
    WebviewWindowBuilder::new(app, LABEL, WebviewUrl::External(address.entry.parse()?))
        .title("OpenCutRoom")
        .inner_size(1440.0, 900.0)
        .min_inner_size(900.0, 600.0)
        .center()
        // The page handles dropped files itself, to upload them.
        .disable_drag_drop_handler()
        .on_navigation(move |url| match route_url(url, port) {
            Route::Stay => true,
            Route::External => {
                open_outside(url.as_str());
                false
            }
            Route::Block => false,
        })
        // Links with target="_blank", such as the assistant's sign-in page.
        .on_new_window(move |url, _features| {
            match route_url(&url, port) {
                Route::External => open_outside(url.as_str()),
                Route::Stay => navigate(&handle, url),
                Route::Block => {}
            }
            NewWindowResponse::Deny
        })
        // For dictation. WebKitGTK refuses unless told otherwise, and only our own page is ever shown here. macOS and
        // Windows still apply their own privacy settings.
        .on_permission_request(|_webview, kind| match kind {
            PermissionKind::Microphone => PermissionResponse::Allow,
            _ => PermissionResponse::Default,
        })
        .on_download(move |_webview, event| {
            if let DownloadEvent::Requested { destination, .. } = event {
                *destination = free_path(&downloads, destination.file_name(), std::path::Path::exists);
            }
            true
        })
        .build()?;
    Ok(())
}

/// Loads another address of the app in the window.
pub fn navigate(app: &AppHandle, url: Url) {
    if let Some(window) = app.get_webview_window(LABEL)
        && let Err(error) = window.navigate(url)
    {
        tracing::warn!(%error, "could not change page");
    }
}

/// Brings the window forward, for a second launch.
pub fn focus(app: &AppHandle) {
    if let Some(window) = app.get_webview_window(LABEL)
        && let Err(error) = window.unminimize().and_then(|()| window.show()).and_then(|()| window.set_focus())
    {
        tracing::warn!(%error, "could not focus the window");
    }
}

/// Hides the window while the server stops.
pub fn hide(app: &AppHandle) {
    if let Some(window) = app.get_webview_window(LABEL)
        && let Err(error) = window.hide()
    {
        tracing::warn!(%error, "could not hide the window");
    }
}
