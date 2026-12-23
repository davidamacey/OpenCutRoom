//! A token bucket per key and kind of call. Keys are bounded ([`crate::keys::MAX_KEYS`]), so the map is too.

use std::collections::HashMap;
use std::sync::{Mutex, PoisonError};
use std::time::Instant;

use crate::error::ToolError;

/// What is being limited.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Class {
    /// Looking.
    Read,
    /// Starting work.
    Run,
}

impl Class {
    /// Calls that may come at once, and seconds to earn one more.
    fn bucket(self) -> (f64, f64) {
        match self {
            Self::Read => (30.0, 1.0),
            Self::Run => (5.0, 60.0),
        }
    }
}

#[derive(Debug, Default)]
pub(crate) struct Limiter {
    buckets: Mutex<HashMap<(i64, Class), (f64, Instant)>>,
}

impl Limiter {
    pub(crate) fn take(&self, key: i64, class: Class) -> Result<(), ToolError> {
        self.take_at(key, class, Instant::now())
    }

    fn take_at(&self, key: i64, class: Class, now: Instant) -> Result<(), ToolError> {
        let (burst, every) = class.bucket();
        let mut buckets = self.buckets.lock().unwrap_or_else(PoisonError::into_inner);
        let (tokens, at) = buckets.entry((key, class)).or_insert((burst, now));
        *tokens = (*tokens + now.saturating_duration_since(*at).as_secs_f64() / every).min(burst);
        *at = now;
        if *tokens >= 1.0 {
            *tokens -= 1.0;
            return Ok(());
        }
        let wait = std::time::Duration::from_secs_f64((1.0 - *tokens) * every);
        Err(ToolError::RateLimited(wait.as_secs() + 1))
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    #[test]
    fn a_burst_then_one_at_a_time_per_key_and_class() {
        let limiter = Limiter::default();
        let start = Instant::now();
        for _ in 0..5 {
            assert!(limiter.take_at(1, Class::Run, start).is_ok());
        }
        let sixth = limiter.take_at(1, Class::Run, start);
        assert!(matches!(sixth, Err(ToolError::RateLimited(60..=61))), "{sixth:?}");
        assert!(limiter.take_at(2, Class::Run, start).is_ok(), "another key has its own");
        assert!(limiter.take_at(1, Class::Read, start).is_ok(), "reads are counted apart");
        assert!(limiter.take_at(1, Class::Run, start + Duration::from_secs(61)).is_ok());
    }
}
