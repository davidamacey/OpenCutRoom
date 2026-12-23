//! The menu: Settings, the media folder list, the log folder and Quit, and an Edit menu where copy and paste need one
//! to reach the page.

use std::path::PathBuf;

use tauri::menu::{Menu, MenuEvent, MenuItemBuilder, SubmenuBuilder};
use tauri::{AppHandle, Manager, Url, Wry};

use crate::platform::Os;
use crate::window;

const SETTINGS: &str = "settings";
const MEDIA: &str = "media-folders";
const LOGS: &str = "log-folder";
const QUIT: &str = "quit";

/// Where the menu's items lead.
struct Targets {
    settings: Url,
    media_list: PathBuf,
    logs: Option<PathBuf>,
}

/// Sets the application menu.
pub fn install(
    app: &AppHandle,
    port: u16,
    media_list: PathBuf,
    logs: Option<PathBuf>,
) -> Result<(), Box<dyn std::error::Error>> {
    app.manage(Targets { settings: format!("http://127.0.0.1:{port}/settings").parse()?, media_list, logs });
    let settings = MenuItemBuilder::with_id(SETTINGS, "Settings").accelerator("CmdOrCtrl+,").build(app)?;
    let media = MenuItemBuilder::with_id(MEDIA, "Edit media folders (applies at next start)").build(app)?;
    let log_folder = MenuItemBuilder::with_id(LOGS, "Open log folder").build(app)?;
    // Our own item, not the predefined one, so quitting goes through the server's stop on every system.
    let quit = MenuItemBuilder::with_id(QUIT, "Quit OpenCutRoom").accelerator("CmdOrCtrl+Q").build(app)?;
    let main = SubmenuBuilder::new(app, "OpenCutRoom")
        .item(&settings)
        .item(&media)
        .item(&log_folder)
        .separator()
        .item(&quit)
        .build()?;
    let menu: Menu<Wry> = Menu::with_items(app, &[&main])?;
    // No undo or redo here: a native item would take the shortcut away from the timeline's own history.
    if Os::CURRENT.needs_edit_menu() {
        menu.append(&SubmenuBuilder::new(app, "Edit").cut().copy().paste().select_all().build()?)?;
    }
    app.set_menu(menu)?;
    Ok(())
}

/// Handles a chosen menu item.
pub fn on_event(app: &AppHandle, event: &MenuEvent) {
    let Some(targets) = app.try_state::<Targets>() else {
        return;
    };
    match event.id().as_ref() {
        SETTINGS => window::navigate(app, targets.settings.clone()),
        MEDIA => window::open_outside(&targets.media_list.to_string_lossy()),
        LOGS => {
            if let Some(logs) = &targets.logs {
                window::open_outside(&logs.to_string_lossy());
            }
        }
        QUIT => app.exit(0),
        _ => {}
    }
}
