//! Rules the outbound calls of this crate share: how the client of a keyed server is built.

use std::time::Duration;

use reqwest::{Client, ClientBuilder, redirect};

/// A client builder for a server that is sent a key: no redirects and no proxy, so the key goes to the configured
/// address only.
pub(crate) fn client_builder(connect: Duration) -> ClientBuilder {
    Client::builder().connect_timeout(connect).redirect(redirect::Policy::none()).no_proxy()
}
