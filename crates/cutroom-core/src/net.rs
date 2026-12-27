//! How `cutroom` reaches other servers: which addresses are at home, and the HTTP clients that carry a key.
//!
//! The standard proxy variables (`HTTP_PROXY`, `HTTPS_PROXY`, `ALL_PROXY`, `NO_PROXY`) are honoured as `reqwest` reads
//! them (<https://docs.rs/reqwest/0.13.5/reqwest/#proxies>), except for an address at home ([`is_local_address`]): that
//! is always reached directly, so a key for a home service never passes a proxy in clear, whatever `NO_PROXY` says.
//! `NoProxy` cannot say that itself: it has no rule for a name without a dot, which is what a Docker service has.
//!
//! No client follows a redirect: a key must not follow one to another address.

use std::net::IpAddr;

use reqwest::redirect::Policy;
use reqwest::{Client, ClientBuilder, Url};

/// Endings of names that are given out at home, not on the internet.
const LOCAL_SUFFIXES: [&str; 6] = [".localhost", ".local", ".lan", ".internal", ".home.arpa", ".ts.net"];

/// The host of an address, as a name or an IP address.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Host {
    /// A name, in lower case.
    Name(String),
    /// An IP address; one written as IPv4 inside IPv6 is the IPv4 address.
    Ip(IpAddr),
}

impl Host {
    /// The host of `url`, if it names one.
    #[must_use]
    pub fn of(url: &Url) -> Option<Self> {
        let raw = url.host_str()?;
        let bare = raw.trim_start_matches('[').trim_end_matches(']');
        Some(
            bare.parse::<IpAddr>()
                .map_or_else(|_| Self::Name(bare.to_ascii_lowercase()), |ip| Self::Ip(ip.to_canonical())),
        )
    }
}

/// Whether an address is on this computer or this network rather than the internet: loopback, private and link-local
/// IP addresses, names without a dot (Docker services, computers at home) and the endings home networks use (Scarlet
/// `onTheInternet`, turned around, plus the private IP ranges).
#[must_use]
pub fn is_local_address(address: &str) -> bool {
    match Url::parse(address.trim()).ok().as_ref().and_then(Host::of) {
        Some(Host::Ip(IpAddr::V4(ip))) => ip.is_loopback() || ip.is_private() || ip.is_link_local(),
        Some(Host::Ip(IpAddr::V6(ip))) => ip.is_loopback() || ip.is_unique_local() || ip.is_unicast_link_local(),
        Some(Host::Name(name)) => !name.contains('.') || LOCAL_SUFFIXES.iter().any(|suffix| name.ends_with(suffix)),
        None => false,
    }
}

/// A client builder for the server at `address`: no redirects, and a proxy from the environment only when the address
/// is not at home.
pub fn client_builder(address: &str) -> ClientBuilder {
    builder(is_local_address(address))
}

fn builder(direct: bool) -> ClientBuilder {
    let builder = Client::builder().redirect(Policy::none());
    if direct { builder.no_proxy() } else { builder }
}

/// Long-lived clients for servers whose address is only known at each request. Cheap to clone.
#[derive(Clone, Debug)]
pub struct Clients {
    direct: Client,
    outside: Client,
}

impl Clients {
    /// Builds both clients, each with the time limits `with` sets.
    ///
    /// # Errors
    /// When a client cannot be built.
    pub fn build(with: impl Fn(ClientBuilder) -> ClientBuilder) -> reqwest::Result<Self> {
        Ok(Self { direct: with(builder(true)).build()?, outside: with(builder(false)).build()? })
    }

    /// The client that never uses a proxy, for the engine on loopback.
    #[must_use]
    pub fn direct(&self) -> &Client {
        &self.direct
    }

    /// The client for the server at `address`, as [`client_builder`] would build it.
    #[must_use]
    pub fn to(&self, address: &str) -> &Client {
        if is_local_address(address) { &self.direct } else { &self.outside }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn home_addresses_are_told_from_the_internet() {
        for home in [
            "http://127.0.0.1:8000",
            "http://localhost:8032",
            "http://10.0.0.20:8000",
            "https://172.16.0.4",
            "http://192.168.0.9/v1",
            "http://169.254.3.4",
            "http://[::1]:5180",
            "http://[fd00::5]",
            "http://[fe80::1]",
            "http://[::ffff:10.0.0.20]:8000",
            "http://opentranscribe:5180",
            "http://GPU",
            "http://box.lan:8000",
            "http://host.docker.internal:8000",
        ] {
            assert!(is_local_address(home), "{home}");
        }
        for outside in [
            "https://openrouter.ai/api",
            "http://gw.example.com",
            "http://172.32.0.1",
            "http://203.0.113.9",
            "http://[2001:db8::1]",
            "http://lan.example.com",
            "nonsense",
        ] {
            assert!(!is_local_address(outside), "{outside}");
        }
    }
}
