//! Which addresses the app window may show. It shows only cutroom on its own loopback port; anything else on the web
//! opens in the system browser, and other schemes are refused.

/// What to do with an address the page asks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Route {
    /// Part of the app: show it in the window.
    Stay,
    /// A web address: hand it to the system browser.
    External,
    /// Refused.
    Block,
}

/// Routes an address by its parts. `app_port` is the port cutroom listens on.
#[must_use]
pub fn route(scheme: &str, host: Option<&str>, port: Option<u16>, app_port: u16) -> Route {
    match scheme {
        "http" if host == Some("127.0.0.1") && port == Some(app_port) => Route::Stay,
        // Pages the app itself makes, such as the player's media source.
        "about" | "blob" => Route::Stay,
        "http" | "https" | "mailto" => Route::External,
        _ => Route::Block,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_our_own_port_on_loopback_stays() {
        assert_eq!(route("http", Some("127.0.0.1"), Some(45673), 45673), Route::Stay);
        assert_eq!(route("http", Some("127.0.0.1"), Some(8080), 45673), Route::External);
        assert_eq!(route("http", Some("localhost"), Some(45673), 45673), Route::External);
        assert_eq!(route("https", Some("claude.ai"), None, 45673), Route::External);
        assert_eq!(route("mailto", None, None, 45673), Route::External);
        assert_eq!(route("blob", None, None, 45673), Route::Stay);
        assert_eq!(route("about", None, None, 45673), Route::Stay);
        assert_eq!(route("file", None, None, 45673), Route::Block);
        assert_eq!(route("javascript", None, None, 45673), Route::Block);
    }
}
