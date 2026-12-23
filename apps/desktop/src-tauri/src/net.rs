//! The loopback listener. A port that stays the same between launches keeps the page's origin, and with it what the
//! page saved in the browser's storage.

use std::io;
use std::net::{Ipv4Addr, TcpListener};

/// Listens on `preferred`, or on any free port when something else holds it. The listener is non-blocking, ready for
/// Tokio.
///
/// # Errors
/// When loopback cannot be bound at all.
pub fn bind_loopback(preferred: u16) -> io::Result<TcpListener> {
    let listener =
        TcpListener::bind((Ipv4Addr::LOCALHOST, preferred)).or_else(|_| TcpListener::bind((Ipv4Addr::LOCALHOST, 0)))?;
    listener.set_nonblocking(true)?;
    Ok(listener)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn takes_the_preferred_port_and_falls_back_when_it_is_held() {
        let free = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap().local_addr().unwrap().port();
        let first = bind_loopback(free).unwrap();
        assert_eq!(first.local_addr().unwrap().port(), free);
        let second = bind_loopback(free).unwrap();
        assert_ne!(second.local_addr().unwrap().port(), free);
        assert!(second.local_addr().unwrap().ip().is_loopback());
    }
}
