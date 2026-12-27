//! The checks themselves.

use std::collections::{BTreeMap, HashMap};

use super::cut::{Cut, EPS, Motion, Placed, Shot, Shown};
use super::{BeatOffset, Check, Finding, Known, Music, Status};

/// How far a cut may be from a beat: two frames at 30 frames a second.
const ON_BEAT: f64 = 0.07;
/// A shot shorter than this is a flash, not something one reads.
const SHORTEST_SHOT: f64 = 0.5;
/// The shortest hole in the picture that counts: less than a frame.
const GAP: f64 = 0.02;
/// Source seconds two clips must share to be a repeat.
const REPEAT: f64 = 0.1;
/// How deep into a word or a laugh a cut has to be.
const INTO_WORD: f64 = 0.03;
const INTO_LAUGH: f64 = 0.1;
/// How far over its neighbours a clip's level or noise has to be, dB.
const STANDS_OUT: f64 = 8.0;
/// A cut within this of its target length passes: a second, or this share of the target.
const LENGTH_SLACK: f64 = 0.05;
/// Most findings listed of one check, and most beat offsets.
const LISTED: usize = 40;
const OFFSETS: usize = 500;
/// Most media ids a reason names.
const NAMED: usize = 5;

/// A time or a level as it is reported.
fn round(value: f64) -> f64 {
    let rounded = (value * 100.0).round() / 100.0;
    // No "-0".
    if rounded == 0.0 { 0.0 } else { rounded }
}

/// A check from what it found and what it could not look at.
fn done(name: &'static str, mut findings: Vec<Finding>, missing: Option<String>) -> Check {
    let status = match (&findings, &missing) {
        (found, _) if !found.is_empty() => Status::Found,
        (_, Some(_)) => Status::NotDone,
        _ => Status::Passed,
    };
    findings.sort_by(|a, b| a.at_s.total_cmp(&b.at_s));
    let count = findings.len();
    findings.truncate(LISTED);
    Check { name, status, count, reason: missing, findings }
}

pub(super) fn not_done(name: &'static str, reason: &str) -> Check {
    done(name, Vec::new(), Some(reason.to_owned()))
}

/// "No transcript for m1, m2 and 3 more.", when some are missing.
fn lacking(what: &str, media: &[&str]) -> Option<String> {
    let mut ids: Vec<&str> = Vec::new();
    for id in media {
        if !ids.contains(id) {
            ids.push(id);
        }
    }
    let more = ids.len().saturating_sub(NAMED);
    let more = if more == 0 { String::new() } else { format!(" and {more} more") };
    let named = ids.iter().take(NAMED).copied().collect::<Vec<_>>().join(", ");
    (!ids.is_empty()).then(|| format!("{what} {named}{more}."))
}

fn at(at_s: f64, by: Option<f64>, clip: &Placed) -> Finding {
    Finding {
        at_s: round(at_s),
        by: by.map(round),
        clips: vec![clip.id.clone()],
        media: clip.media.clone().into_iter().collect(),
        ..Finding::default()
    }
}

/// A start and an end.
type Stretch = (f64, f64);

/// The beats of every clip of the music on the timeline, and the stretches it plays.
fn placed_beats(cut: &Cut, music: &Music) -> Result<(Vec<f64>, Vec<Stretch>), String> {
    let (mut beats, mut spans) = (Vec::new(), Vec::new());
    let heard = music.beats.as_ref().map_err(Clone::clone)?;
    for clip in cut.clips.iter().filter(|c| c.media.as_deref() == Some(music.media_id.as_str())) {
        if clip.motion != Motion::Even {
            return Err("The music clip's speed changes, so its beats cannot be placed.".into());
        }
        spans.push((clip.start, clip.end));
        let inside = heard.iter().filter(|b| **b >= clip.source_in - EPS && **b <= clip.source_out + EPS);
        beats.extend(inside.map(|b| clip.start + (b - clip.source_in) / clip.speed));
    }
    beats.sort_by(f64::total_cmp);
    if beats.is_empty() {
        return Err("No beat of the music falls in the part that plays.".into());
    }
    Ok((beats, spans))
}

fn nearest(beats: &[f64], time: f64) -> f64 {
    let after = beats.partition_point(|b| *b < time);
    let around = [after.checked_sub(1).and_then(|i| beats.get(i)), beats.get(after)];
    around.into_iter().flatten().copied().min_by(|a, b| (a - time).abs().total_cmp(&(b - time).abs())).unwrap_or(time)
}

pub(super) fn beats(cut: &Cut, shots: &[Shot], music: Result<&Music, &str>) -> (Check, Vec<BeatOffset>) {
    let placed = music.map_err(str::to_owned).and_then(|music| placed_beats(cut, music));
    let (beats, spans) = match placed {
        Ok(placed) => placed,
        Err(reason) => return (not_done("beats", &reason), Vec::new()),
    };
    let (mut offsets, mut findings, mut bare) = (Vec::new(), Vec::new(), 0_usize);
    for shot in shots.iter().filter(|s| s.start > EPS) {
        if !spans.iter().any(|(from, to)| shot.start >= from - ON_BEAT && shot.start <= to + ON_BEAT) {
            bare += 1;
            continue;
        }
        let off = shot.start - nearest(&beats, shot.start);
        offsets.push(BeatOffset { at_s: round(shot.start), off_s: round(off) });
        if off.abs() > ON_BEAT {
            findings.push(at(shot.start, Some(off), &cut.clips[shot.clip]));
        }
    }
    offsets.truncate(OFFSETS);
    let missing = (bare > 0).then(|| format!("{bare} cuts have no music under them."));
    (done("beats", findings, missing), offsets)
}

pub(super) fn gaps(cut: &Cut) -> Check {
    let (mut findings, mut covered) = (Vec::new(), 0.0_f64);
    let hole = |from: f64, to: f64| Finding { at_s: round(from), by: Some(round(to - from)), ..Finding::default() };
    // The clips are in order of their start.
    for clip in cut.clips.iter().filter(|c| c.shown != Shown::No) {
        if clip.start - covered > GAP {
            findings.push(hole(covered, clip.start));
        }
        covered = covered.max(clip.end);
    }
    if cut.duration() - covered > GAP {
        findings.push(hole(covered, cut.duration()));
    }
    done("gaps", findings, None)
}

pub(super) fn repeats(cut: &Cut) -> Check {
    let mut used: HashMap<&str, Vec<&Placed>> = HashMap::new();
    let mut findings = Vec::new();
    for clip in cut.footage() {
        let Some(media) = clip.media.as_deref() else { continue };
        let still = cut.kind_of(clip) == "image";
        let before = used.entry(media).or_default();
        let again = before.iter().find_map(|first| {
            // Both on screen at once is a picture in a picture, not the same moment shown again.
            let together = clip.start < first.end - EPS;
            let shared = if still {
                if (clip.start - first.end).abs() < EPS { 0.0 } else { clip.end - clip.start }
            } else {
                clip.source_out.min(first.source_out) - clip.source_in.max(first.source_in)
            };
            (!together && shared > REPEAT).then_some((first, shared))
        });
        if let Some((first, shared)) = again {
            let mut finding = at(clip.start, Some(shared), clip);
            finding.clips.insert(0, first.id.clone());
            findings.push(finding);
        }
        before.push(clip);
    }
    done("repeats", findings, None)
}

pub(super) fn near_copies(cut: &Cut, known: &Known) -> Check {
    let mut stacks: BTreeMap<&str, Vec<&Placed>> = BTreeMap::new();
    let mut unknown = Vec::new();
    for clip in cut.footage() {
        let Some(media) = clip.media.as_deref() else { continue };
        match known.stacks.get(media) {
            None => unknown.push(media),
            Some(None) => {}
            Some(Some(stack)) => {
                let members = stacks.entry(stack).or_default();
                if !members.iter().any(|c| c.media == clip.media) {
                    members.push(clip);
                }
            }
        }
    }
    let findings = stacks.values().filter(|members| members.len() > 1).map(|members| Finding {
        at_s: round(members.iter().map(|c| c.start).fold(f64::INFINITY, f64::min)),
        clips: members.iter().map(|c| c.id.clone()).collect(),
        media: members.iter().filter_map(|c| c.media.clone()).collect(),
        ..Finding::default()
    });
    done("near_copies", findings.collect(), lacking("The library's stacks are not known for", &unknown))
}

/// Cuts that fall inside a span (a word, a laugh) of what is heard. The halves of a split are no cut.
fn cut_short(
    name: &'static str,
    cut: &Cut,
    spans: &HashMap<String, Vec<(f64, f64)>>,
    into: f64,
    music: Option<&str>,
    missing: &str,
) -> Check {
    let heard: Vec<&Placed> = cut.clips.iter().filter(|c| c.audible && c.media.as_deref() != music).collect();
    // The halves of a split, found by the moment they meet.
    let tick = |time: f64| (time * 100.0).round().to_bits();
    let mut starts: HashMap<u64, Vec<&Placed>> = HashMap::new();
    let mut ends: HashMap<u64, Vec<&Placed>> = HashMap::new();
    for clip in &heard {
        starts.entry(tick(clip.start)).or_default().push(clip);
        ends.entry(tick(clip.end)).or_default().push(clip);
    }
    let (mut findings, mut unknown) = (Vec::new(), Vec::new());
    for clip in &heard {
        let Some(media) = clip.media.as_deref() else { continue };
        let Some(spans) = spans.get(media) else {
            unknown.push(media);
            continue;
        };
        let (first, last) = clip.edges();
        let split_before = ends.get(&tick(clip.start)).is_some_and(|all| all.iter().any(|a| a.runs_into(clip)));
        let goes_on = starts.get(&tick(clip.end)).is_some_and(|all| all.iter().any(|b| clip.runs_into(b)));
        for (edge, moment, source, carried) in
            [("start", clip.start, first, split_before), ("end", clip.end, last, goes_on)]
        {
            if !carried && spans.iter().any(|(from, to)| source > from + into && source < to - into) {
                findings.push(Finding { edge: Some(edge), ..at(moment, None, clip) });
            }
        }
    }
    done(name, findings, lacking(missing, &unknown))
}

pub(super) fn words(cut: &Cut, known: &Known, music: Option<&str>) -> Check {
    cut_short("words", cut, &known.words, INTO_WORD, music, "No transcript with word times for")
}

pub(super) fn laughs(cut: &Cut, known: &Known, music: Option<&str>) -> Check {
    cut_short("laughs", cut, &known.laughs, INTO_LAUGH, music, "Laughter has not been looked for in")
}

/// Footage whose sound is far above that of the clips before and after it, by one measure of the file.
fn over_neighbours(name: &'static str, cut: &Cut, measured: &HashMap<String, f64>, missing: &str) -> Check {
    let mut heard: Vec<&Placed> = cut.clips.iter().filter(|c| c.audible && cut.kind_of(c) == "video").collect();
    heard.dedup_by(|next, first| first.runs_into(next) && (first.gain - next.gain).abs() < 0.01);
    let mut unknown = Vec::new();
    let levels: Vec<Option<f64>> = heard
        .iter()
        .map(|clip| {
            let media = clip.media.as_deref()?;
            let level = measured.get(media).map(|level| level + 20.0 * clip.gain.log10());
            if level.is_none() {
                unknown.push(media);
            }
            level
        })
        .collect();
    let findings = levels.iter().enumerate().filter_map(|(i, level)| {
        let level = (*level)?;
        let around = [i.checked_sub(1), Some(i + 1)];
        let around: Vec<f64> = around.into_iter().flatten().filter_map(|n| levels.get(n).copied().flatten()).collect();
        let [first, rest @ ..] = around.as_slice() else { return None };
        let usual = rest.iter().fold(*first, |mean, next| f64::midpoint(mean, *next));
        let over = level - usual;
        (over >= STANDS_OUT).then(|| at(heard[i].start, Some(over), heard[i]))
    });
    let findings: Vec<Finding> = findings.collect();
    done(name, findings, lacking(missing, &unknown))
}

pub(super) fn loud(cut: &Cut, known: &Known) -> Check {
    over_neighbours("loud", cut, &known.loudness, "No loudness was measured for")
}

pub(super) fn noisy(cut: &Cut, known: &Known) -> Check {
    over_neighbours("noisy", cut, &known.noise, "No noise level was measured for")
}

pub(super) fn length(cut: &Cut, target_s: Option<f64>) -> Check {
    let Some(target) = target_s else { return not_done("length", "No target length was given.") };
    let past = cut.duration() - target;
    let slack = (target * LENGTH_SLACK).max(1.0);
    let finding = Finding { at_s: round(cut.duration()), by: Some(round(past)), ..Finding::default() };
    done("length", if past.abs() > slack { vec![finding] } else { Vec::new() }, None)
}

pub(super) fn short_shots(cut: &Cut, shots: &[Shot]) -> Check {
    let short = shots.iter().filter(|s| s.end - s.start < SHORTEST_SHOT - EPS);
    let findings = short.map(|s| at(s.start, Some(s.end - s.start), &cut.clips[s.clip]));
    done("short_shots", findings.collect(), None)
}
