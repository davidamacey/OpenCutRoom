//! Sign-in attempts in progress: one at a time from each address and [`LOGINS_AT_ONCE`] in all, with no queue. A
//! flood from one computer is turned away at once and does not hold up a sign-in from another.

use std::collections::HashSet;
use std::net::IpAddr;
use std::sync::{Arc, Mutex, PoisonError};

/// Most sign-in attempts checked at once.
const LOGINS_AT_ONCE: usize = 8;

/// The addresses whose sign-in attempt is being checked.
#[derive(Clone, Debug, Default)]
pub struct LoginSlots(Arc<Mutex<HashSet<Option<IpAddr>>>>);

/// One attempt's turn, given back when dropped.
#[derive(Debug)]
pub struct LoginSlot {
    slots: LoginSlots,
    peer: Option<IpAddr>,
}

impl LoginSlots {
    /// A turn for `peer`; `None` while it already has one, or while all are taken.
    #[must_use]
    pub fn try_take(&self, peer: Option<IpAddr>) -> Option<LoginSlot> {
        let mut taken = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        if taken.len() >= LOGINS_AT_ONCE || !taken.insert(peer) {
            return None;
        }
        Some(LoginSlot { slots: self.clone(), peer })
    }
}

impl Drop for LoginSlot {
    fn drop(&mut self) {
        self.slots.0.lock().unwrap_or_else(PoisonError::into_inner).remove(&self.peer);
    }
}

#[cfg(test)]
mod tests {
    use std::net::Ipv4Addr;

    use super::*;

    fn peer(n: u32) -> IpAddr {
        IpAddr::from(Ipv4Addr::from(n))
    }

    #[test]
    fn one_turn_for_each_address_and_no_more_than_the_limit() {
        let slots = LoginSlots::default();
        let first = slots.try_take(Some(peer(0)));
        assert!(first.is_some());
        assert!(slots.try_take(Some(peer(0))).is_none(), "one at a time from one address");
        let others: Vec<_> =
            (1..u32::try_from(LOGINS_AT_ONCE).unwrap()).map(|n| slots.try_take(Some(peer(n)))).collect();
        assert!(others.iter().all(Option::is_some));
        assert!(slots.try_take(Some(peer(100))).is_none(), "all turns are taken");
        drop(first);
        assert!(slots.try_take(Some(peer(100))).is_some(), "a turn was given back");
    }
}
