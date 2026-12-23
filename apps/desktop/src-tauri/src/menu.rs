//! The menu: Settings and Quit. macOS also needs an Edit menu for copy and paste to reach the page.

use tauri::menu::{Menu, MenuEvent, MenuItemBuilder, SubmenuBuilder};
use tauri::{AppHandle, Manager, Url, Wry};

use crate::window;

const SETTINGS: &str = "settings";
const QUIT: &str = "quit";

/// The settings page's address.
struct SettingsPage(Url);

/// Sets the application menu.
pub fn install(app: &AppHandle, port: u16) -> Result<(), Box<dyn std::error::Error>> {
    app.manage(SettingsPage(format!("http://127.0.0.1:{port}/settings").parse()?));
    let settings = MenuItemBuilder::with_id(SETTINGS, "Settings").accelerator("CmdOrCtrl+,").build(app)?;
    // Our own item, not the predefined one, so quitting goes through the server's stop on every system.
    let quit = MenuItemBuilder::with_id(QUIT, "Quit OpenCutRoom").accelerator("CmdOrCtrl+Q").build(app)?;
    let main = SubmenuBuilder::new(app, "OpenCutRoom").item(&settings).separator().item(&quit).build()?;
    let menu: Menu<Wry> = Menu::with_items(app, &[&main])?;
    // No undo or redo here: a native item would take the shortcut away from the timeline's own history.
    #[cfg(target_os = "macos")]
    menu.append(&SubmenuBuilder::new(app, "Edit").cut().copy().paste().select_all().build()?)?;
    app.set_menu(menu)?;
    Ok(())
}

/// Handles a chosen menu item.
pub fn on_event(app: &AppHandle, event: &MenuEvent) {
    match event.id().as_ref() {
        SETTINGS => {
            if let Some(page) = app.try_state::<SettingsPage>() {
                window::navigate(app, page.0.clone());
            }
        }
        QUIT => app.exit(0),
        _ => {}
    }
}
