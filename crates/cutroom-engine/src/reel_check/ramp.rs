//! How long a speed-ramped clip plays. The same arithmetic as the engine's, since it has no route that says it:
//! adapted from Scarlet v0.1.1683, `packages/timeline/src/speedRamp.ts` (MIT, Copyright (c) 2026 Matthew Berman and
//! Scarlet contributors).

use serde::Deserialize;

/// The engine's speed at `time`, seconds from the clip's start.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct SpeedKey {
    time: f64,
    speed: f64,
    ease: String,
}

/// The slowest speed the engine allows, which bounds the search for a clip's end.
const SLOWEST: f64 = 0.1;

/// The integral of the ease from 0 to `p`.
fn eased(ease: &str, p: f64) -> f64 {
    match ease {
        "hold" => 0.0,
        "easeIn" => p.powi(3) / 3.0,
        "easeOut" => p * p - p.powi(3) / 3.0,
        "easeInOut" => p.powi(3) - 0.5 * p.powi(4),
        _ => 0.5 * p * p,
    }
}

/// Source seconds used from the clip's start to `to` seconds of timeline. `keys` are in time order.
fn used(keys: &[SpeedKey], to: f64) -> f64 {
    let (Some(first), Some(last)) = (keys.first(), keys.last()) else { return to };
    let mut total = to.min(first.time).max(0.0) * first.speed;
    for pair in keys.windows(2) {
        let [a, b] = pair else { continue };
        let (lo, hi) = (a.time.max(0.0), b.time.min(to));
        if hi <= lo {
            continue;
        }
        let span = b.time - a.time;
        total += (hi - lo) * a.speed;
        if span > 0.0 && a.ease != "hold" {
            let (from, till) = ((lo - a.time) / span, (hi - a.time) / span);
            total += (b.speed - a.speed) * span * (eased(&a.ease, till) - eased(&a.ease, from));
        }
    }
    total + (to - last.time.max(0.0)).max(0.0) * last.speed
}

/// Timeline seconds a clip with these keys takes to play `source` seconds of its file.
pub fn duration(keys: &[SpeedKey], source: f64) -> f64 {
    let mut keys = keys.to_vec();
    keys.sort_by(|a, b| a.time.total_cmp(&b.time));
    let (mut lo, mut hi) = (0.0, source.max(0.0) / SLOWEST);
    for _ in 0..64 {
        let mid = f64::midpoint(lo, hi);
        if used(&keys, mid) < source {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    f64::midpoint(lo, hi)
}
