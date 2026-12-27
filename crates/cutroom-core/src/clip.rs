//! How long a media clip lasts on the timeline, speed ramps included. A port of `mediaClipDuration` and its helpers
//! in Scarlet's `packages/timeline/src/speedRamp.ts` (v0.1.1666, MIT), so that cutroom reads a clip's end as the
//! engine does.

use serde::Deserialize;

/// The slowest speed the search for a ramp's end assumes, so a broken keyframe cannot make it run for ever.
const MIN_SPEED: f64 = 0.05;
/// Halvings of the search for a ramp's end, as in `timelineOffsetForSource`.
const STEPS: u32 = 64;

/// One point of a clip's speed ramp.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct SpeedKey {
    /// Timeline seconds from the clip's start.
    pub time: f64,
    /// Source seconds played per timeline second.
    pub speed: f64,
    /// How the speed moves to the next point: `linear` (the default), `easeIn`, `easeOut`, `easeInOut` or `hold`.
    #[serde(default)]
    pub ease: Option<String>,
}

/// `easeIntegral`: the area under the ease curve from 0 to `p`.
fn ease_integral(ease: Option<&str>, p: f64) -> f64 {
    match ease {
        Some("easeIn") => p * p * p / 3.0,
        Some("easeOut") => p * p - p * p * p / 3.0,
        Some("easeInOut") => p * p * p - 0.5 * p * p * p * p,
        _ => 0.5 * p * p,
    }
}

/// `integrateSpeed` from the clip's start to `end`: the source seconds played by then. `keys` are sorted by time.
fn played(keys: &[&SpeedKey], end: f64) -> f64 {
    let (Some(first), Some(last)) = (keys.first(), keys.last()) else { return 0.0 };
    let mut total = 0.0;
    if first.time > 0.0 {
        total += end.min(first.time) * first.speed;
    }
    for pair in keys.windows(2) {
        let (from, to) = (pair[0], pair[1]);
        let (low, high) = (from.time.max(0.0), to.time.min(end));
        if high <= low {
            continue;
        }
        let length = to.time - from.time;
        total += from.speed * (high - low);
        let hold = from.ease.as_deref() == Some("hold");
        if length > 0.0 && !hold {
            let ease = from.ease.as_deref();
            let area =
                ease_integral(ease, (high - from.time) / length) - ease_integral(ease, (low - from.time) / length);
            total += (to.speed - from.speed) * length * area;
        }
    }
    if end > last.time {
        total += (end - last.time.max(0.0)) * last.speed;
    }
    total
}

/// Timeline seconds that `source_span` seconds of footage take. A ramp replaces the flat `speed`; a held frame
/// ignores the ramp, as in `mediaClipDuration`.
#[must_use]
pub fn media_seconds(source_span: f64, speed: Option<f64>, ramp: &[SpeedKey], freeze_frame: bool) -> f64 {
    let span = source_span.max(0.0);
    let flat = span / speed.filter(|s| *s > 0.0).unwrap_or(1.0);
    if freeze_frame || ramp.is_empty() || span == 0.0 {
        return flat;
    }
    let mut keys: Vec<&SpeedKey> = ramp.iter().collect();
    keys.sort_by(|a, b| a.time.total_cmp(&b.time));
    let slowest = keys.iter().map(|k| k.speed).fold(f64::INFINITY, f64::min).max(MIN_SPEED);
    let (mut low, mut high) = (0.0, span / slowest);
    for _ in 0..STEPS {
        if played(&keys, high) >= span {
            break;
        }
        high *= 2.0;
    }
    for _ in 0..STEPS {
        let middle = f64::midpoint(low, high);
        if played(&keys, middle) < span {
            low = middle;
        } else {
            high = middle;
        }
    }
    f64::midpoint(low, high)
}

/// Where an engine clip sits on the timeline.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TimelineClip {
    /// Start on the timeline, seconds.
    #[serde(default)]
    pub timeline_in: f64,
    timeline_out: Option<f64>,
    source_in: Option<f64>,
    source_out: Option<f64>,
    speed: Option<f64>,
    #[serde(default)]
    speed_keyframes: Vec<SpeedKey>,
    #[serde(default)]
    freeze_frame: bool,
}

impl TimelineClip {
    /// Where it ends on the timeline, seconds.
    #[must_use]
    pub fn end(&self) -> f64 {
        self.timeline_out.unwrap_or_else(|| {
            let span = self.source_out.unwrap_or(0.0) - self.source_in.unwrap_or(0.0);
            self.timeline_in + media_seconds(span, self.speed, &self.speed_keyframes, self.freeze_frame)
        })
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn seconds(span: f64, keys: serde_json::Value) -> f64 {
        let keys: Vec<SpeedKey> = serde_json::from_value(keys).unwrap();
        media_seconds(span, Some(1.0), &keys, false)
    }

    /// The expected lengths are what Scarlet's own `mediaClipDuration` answers for the same clips at the pinned tag.
    #[test]
    fn ramps_last_as_long_as_scarlet_says() {
        let ramp = |ease: &str| json!([{ "time": 1, "speed": 2, "ease": ease }, { "time": 3, "speed": 0.5 }]);
        let cases = [
            (10.0, json!([{ "time": 0, "speed": 0.5, "ease": "hold" }, { "time": 4, "speed": 2 }]), 8.0),
            (10.0, json!([{ "time": 0, "speed": 1 }, { "time": 4, "speed": 3 }]), 4.666_666_666_666_666),
            (8.0, ramp("easeIn"), 9.0),
            (8.0, ramp("easeOut"), 11.0),
            (8.0, ramp("easeInOut"), 10.0),
            (6.0, json!([{ "time": 5, "speed": 4 }, { "time": 1, "speed": 0.25 }]), 4.245_850_632_618_531),
            (6.0, json!([{ "time": 2, "speed": 0.5 }]), 12.0),
        ];
        for (span, keys, expected) in cases {
            let got = seconds(span, keys.clone());
            assert!((got - expected).abs() < 1e-9, "{keys}: {got} is not {expected}");
        }
    }

    #[test]
    fn without_a_ramp_or_on_a_held_frame_the_flat_speed_counts() {
        assert!((media_seconds(8.0, Some(2.0), &[], false) - 4.0).abs() < 1e-9);
        assert!((media_seconds(8.0, None, &[], false) - 8.0).abs() < 1e-9);
        assert!((media_seconds(8.0, Some(0.0), &[], false) - 8.0).abs() < 1e-9);
        let ramp = [SpeedKey { time: 0.0, speed: 4.0, ease: None }];
        assert!((media_seconds(8.0, Some(2.0), &ramp, true) - 4.0).abs() < 1e-9);
        assert!(media_seconds(-1.0, Some(2.0), &ramp, false).abs() < 1e-9);
    }

    #[test]
    fn a_broken_keyframe_still_ends() {
        let ramp = [SpeedKey { time: 0.0, speed: 0.0, ease: None }];
        assert!(media_seconds(8.0, None, &ramp, false).is_finite());
    }
}
