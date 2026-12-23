//! Rules the outbound calls of this crate share: how the client of a keyed server is built, what must be free on disk
//! before a file is fetched, and how a service's own words are quoted.

use std::path::Path;
use std::time::Duration;

use reqwest::{Client, ClientBuilder, redirect};

/// Free space kept beyond the file being written.
const SPARE_BYTES: u64 = 1024 * 1024 * 1024;

/// A client builder for a server that is sent a key: no redirects and no proxy, so the key goes to the configured
/// address only.
pub(crate) fn client_builder(connect: Duration) -> ClientBuilder {
    Client::builder().connect_timeout(connect).redirect(redirect::Policy::none()).no_proxy()
}

/// Whether the disk of `folder` holds a file of `size` bytes and still has room to spare.
pub(crate) async fn has_room(folder: &Path, size: u64) -> std::io::Result<bool> {
    let folder = folder.to_path_buf();
    let free =
        tokio::task::spawn_blocking(move || fs4::available_space(folder)).await.map_err(std::io::Error::other)??;
    Ok(free >= size.saturating_add(SPARE_BYTES))
}

/// A service's own words made safe to pass on, to a person or a chat model: one line, no control characters, at most
/// `max` characters.
pub(crate) fn remote_text(text: &str, max: usize) -> String {
    let words = text.split(|c: char| c.is_whitespace() || c.is_control()).filter(|w| !w.is_empty());
    words.collect::<Vec<_>>().join(" ").chars().take(max).collect()
}
