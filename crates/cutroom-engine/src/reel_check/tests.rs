//! Hand-made timelines: one clean, and one for each fault.

use serde_json::{Value, json};

use super::*;

fn clip(id: &str, media: &str, at: f64, from: f64, to: f64) -> Value {
    json!({ "id": id, "kind": "media", "mediaId": media, "timelineIn": at, "sourceIn": from, "sourceOut": to })
}

fn timeline(video: &[Value], audio: &[Value]) -> Value {
    json!({ "tracks": [
        { "id": "v1", "kind": "video", "clips": video },
        { "id": "a1", "kind": "audio", "clips": audio },
    ] })
}

/// Three two-second shots on the beat, with music under them.
fn shots() -> Vec<Value> {
    vec![clip("c1", "m1", 0.0, 1.0, 3.0), clip("c2", "m2", 2.0, 1.0, 3.0), clip("c3", "m3", 4.0, 1.0, 3.0)]
}

fn music_clip() -> Value {
    clip("cm", "mu", 0.0, 0.0, 6.0)
}

fn media() -> Vec<MediaItem> {
    let item = |id: &str, kind: &str| serde_json::from_value(json!({ "id": id, "kind": kind })).unwrap();
    vec![item("m1", "video"), item("m2", "video"), item("m3", "video"), item("mu", "audio"), item("m4", "audio")]
}

fn known() -> Known {
    let mut known = Known::default();
    for id in ["m1", "m2", "m3"] {
        known.stacks.insert(id.into(), None);
        known.words.insert(id.into(), vec![(1.5, 2.0)]);
        known.laughs.insert(id.into(), Vec::new());
        known.loudness.insert(id.into(), -18.0);
        known.noise.insert(id.into(), -50.0);
    }
    known
}

fn beats() -> Music {
    Music { media_id: "mu".into(), beats: Ok((0..=12).map(|i| f64::from(i) * 0.5).collect()) }
}

fn report(timeline: &Value, known: &Known) -> ReelReport {
    Cut::new(timeline, &media()).unwrap().check(known, Ok(&beats()), Some(6.0))
}

fn of<'a>(report: &'a ReelReport, name: &str) -> &'a Check {
    report.checks.iter().find(|c| c.name == name).unwrap_or_else(|| panic_missing(name))
}

#[expect(clippy::panic, reason = "a test helper")]
fn panic_missing(name: &str) -> ! {
    panic!("no check called {name}")
}

/// The one check that found something; all the others passed.
fn only<'a>(report: &'a ReelReport, name: &str) -> &'a Check {
    let others: Vec<_> = report.checks.iter().filter(|c| c.name != name && c.status != Status::Passed).collect();
    assert!(others.is_empty(), "{others:?}");
    let found = of(report, name);
    assert_eq!(found.status, Status::Found, "{found:?}");
    assert_eq!(found.count, found.findings.len());
    found
}

const NAMES: [&str; 10] =
    ["beats", "gaps", "repeats", "near_copies", "words", "laughs", "loud", "noisy", "length", "short_shots"];

#[test]
fn a_clean_cut_passes_every_check() {
    let report = report(&timeline(&shots(), &[music_clip()]), &known());
    let names: Vec<_> = report.checks.iter().map(|c| c.name).collect();
    assert_eq!(names, NAMES);
    for check in &report.checks {
        assert_eq!((check.status, check.count, &check.reason), (Status::Passed, 0, &None), "{check:?}");
    }
    assert_eq!(report.duration_s, 6.0);
    let offsets: Vec<_> = report.beat_offsets.iter().map(|o| (o.at_s, o.off_s)).collect();
    assert_eq!(offsets, [(2.0, 0.0), (4.0, 0.0)]);
}

#[test]
fn a_cut_off_the_beat_says_how_far() {
    let mut video = shots();
    video[0] = clip("c1", "m1", 0.0, 1.0, 3.2);
    video[1] = clip("c2", "m2", 2.2, 1.0, 2.8);
    let report = report(&timeline(&video, &[music_clip()]), &known());
    let found = only(&report, "beats");
    assert_eq!((found.findings[0].at_s, found.findings[0].by), (2.2, Some(0.2)));
    assert_eq!(found.findings[0].clips, ["c2"]);
}

#[test]
fn beats_follow_the_music_clip_through_its_trim_and_speed() {
    // The music starts 1.3 s into its file and plays twice as fast, so its beats fall every 0.25 s from 0.1 s.
    let mut music = clip("cm", "mu", 0.0, 1.0, 13.0);
    music["speed"] = json!(2.0);
    let mut beats = beats();
    beats.beats = Ok((0..30).map(|i| f64::from(i) * 0.5 + 1.2).collect());
    let report = Cut::new(&timeline(&shots(), &[music]), &media()).unwrap().check(&known(), Ok(&beats), Some(6.0));
    assert_eq!(report.beat_offsets[0].at_s, 2.0);
    assert_eq!(report.beat_offsets[0].off_s, -0.1);
}

#[test]
fn a_hole_in_the_picture_is_a_gap() {
    let mut video = shots();
    video[1] = clip("c2", "m2", 2.0, 1.0, 2.5);
    let report = report(&timeline(&video, &[music_clip()]), &known());
    let gaps = of(&report, "gaps");
    assert_eq!((gaps.status, gaps.findings[0].at_s, gaps.findings[0].by), (Status::Found, 3.5, Some(0.5)));
}

#[test]
fn music_past_the_last_picture_is_a_gap() {
    let report = report(&timeline(&shots(), &[clip("cm", "mu", 0.0, 0.0, 7.0)]), &known());
    assert_eq!(of(&report, "gaps").findings[0].by, Some(1.0));
}

#[test]
fn the_same_stretch_used_twice_is_a_repeat() {
    let mut video = shots();
    video[2] = clip("c3", "m1", 4.0, 2.0, 4.0);
    let report = report(&timeline(&video, &[music_clip()]), &known());
    let found = only(&report, "repeats");
    assert_eq!((found.findings[0].at_s, found.findings[0].by), (4.0, Some(1.0)));
    assert_eq!(found.findings[0].clips, ["c1", "c3"]);
}

#[test]
fn another_stretch_of_the_same_file_and_a_split_are_no_repeat_and_a_split_is_no_cut() {
    let video = [
        clip("c1", "m1", 0.0, 1.0, 3.0),
        clip("c2", "m2", 2.0, 1.0, 2.25),
        // The same clip split: no cut at 3.25, and no half-second shot.
        clip("c3", "m2", 3.25, 2.25, 3.0),
        clip("c4", "m1", 4.0, 3.0, 5.0),
    ];
    let mut known = known();
    known.words.insert("m2".into(), vec![(2.0, 2.5)]);
    let report = report(&timeline(&video, &[music_clip()]), &known);
    for name in NAMES {
        assert_eq!(of(&report, name).status, Status::Passed, "{:?}", of(&report, name));
    }
}

#[test]
fn two_files_of_one_stack_are_near_copies() {
    let mut known = known();
    known.stacks.insert("m1".into(), Some("s".into()));
    known.stacks.insert("m3".into(), Some("s".into()));
    let report = report(&timeline(&shots(), &[music_clip()]), &known);
    let found = only(&report, "near_copies");
    assert_eq!((found.findings[0].at_s, &found.findings[0].media), (0.0, &vec!["m1".into(), "m3".into()]));
}

#[test]
fn a_cut_inside_a_word_names_the_end_that_does_it() {
    let mut known = known();
    known.words.insert("m2".into(), vec![(2.8, 3.4)]);
    let report = report(&timeline(&shots(), &[music_clip()]), &known);
    let found = only(&report, "words");
    assert_eq!((found.findings[0].at_s, found.findings[0].edge), (4.0, Some("end")));
    assert_eq!(found.findings[0].clips, ["c2"]);
}

#[test]
fn a_muted_clip_cuts_no_word() {
    let mut known = known();
    known.words.insert("m2".into(), vec![(2.8, 3.4)]);
    let mut video = shots();
    video[1]["volume"] = json!(0.0);
    let report = report(&timeline(&video, &[music_clip()]), &known);
    assert_eq!(of(&report, "words").status, Status::Passed);
}

#[test]
fn a_laugh_that_runs_past_the_cut_is_cut_short() {
    let mut known = known();
    known.laughs.insert("m3".into(), vec![(0.4, 1.8)]);
    let report = report(&timeline(&shots(), &[music_clip()]), &known);
    let found = only(&report, "laughs");
    assert_eq!((found.findings[0].at_s, found.findings[0].edge), (4.0, Some("start")));
}

#[test]
fn source_sound_far_over_its_neighbours_is_loud_or_noisy() {
    let mut loud = known();
    loud.loudness.insert("m2".into(), -8.0);
    let report_loud = report(&timeline(&shots(), &[music_clip()]), &loud);
    let found = only(&report_loud, "loud");
    assert_eq!((found.findings[0].by, &found.findings[0].clips), (Some(10.0), &vec!["c2".into()]));

    let mut noisy = known();
    noisy.noise.insert("m2".into(), -35.0);
    let report_noisy = report(&timeline(&shots(), &[music_clip()]), &noisy);
    assert_eq!(only(&report_noisy, "noisy").findings[0].by, Some(15.0));

    // Turned down to the level of the others, it passes.
    let mut video = shots();
    video[1]["volume"] = json!(0.316);
    let turned = report(&timeline(&video, &[music_clip()]), &loud);
    assert_eq!(of(&turned, "loud").status, Status::Passed, "{:?}", of(&turned, "loud"));
}

#[test]
fn a_length_far_from_the_target_is_found_and_without_a_target_it_is_not_checked() {
    let cut = Cut::new(&timeline(&shots(), &[music_clip()]), &media()).unwrap();
    let long = cut.check(&known(), Ok(&beats()), Some(30.0));
    assert_eq!(only(&long, "length").findings[0].by, Some(-24.0));
    let none = cut.check(&known(), Ok(&beats()), None);
    assert_eq!(of(&none, "length").status, Status::NotDone);
}

#[test]
fn a_shot_under_half_a_second_is_too_short() {
    let video = [clip("c1", "m1", 0.0, 1.0, 3.0), clip("c2", "m2", 2.0, 1.0, 1.25), clip("c3", "m3", 2.25, 1.0, 4.75)];
    let mut known = known();
    known.words.values_mut().for_each(Vec::clear);
    let report = report(&timeline(&video, &[music_clip()]), &known);
    let found = of(&report, "short_shots");
    assert_eq!((found.status, found.findings[0].by), (Status::Found, Some(0.25)));
    assert_eq!(found.findings[0].clips, ["c2"]);
}

#[test]
fn an_overlay_is_no_cut_and_footage_on_a_higher_track_is_one() {
    let mut pip = clip("o", "m2", 1.1, 0.0, 0.2);
    pip["transform"] = json!({ "scale": 0.3 });
    let mut with_pip = timeline(&shots(), &[music_clip()]);
    with_pip["tracks"].as_array_mut().unwrap().push(json!({ "id": "v2", "kind": "video", "clips": [pip] }));
    let report_pip = report(&with_pip, &known());
    assert_eq!(report_pip.beat_offsets.len(), 2);

    let mut with_broll = timeline(&shots(), &[music_clip()]);
    let broll = clip("b", "m2", 0.7, 6.0, 7.0);
    with_broll["tracks"].as_array_mut().unwrap().push(json!({ "id": "v2", "kind": "video", "clips": [broll] }));
    let report_broll = report(&with_broll, &known());
    let cuts: Vec<_> = report_broll.beat_offsets.iter().map(|o| o.at_s).collect();
    assert_eq!(cuts, [0.7, 1.7, 2.0, 4.0]);
}

#[test]
fn a_speed_ramp_places_the_end_of_a_clip() {
    // 1x rising evenly to 3x over 2 s of timeline uses 4 s of the file.
    let mut ramped = clip("c1", "m1", 0.0, 1.0, 5.0);
    ramped["speedKeyframes"] = json!([{ "time": 0, "speed": 1 }, { "time": 2, "speed": 3 }]);
    let video = [ramped, shots()[1].clone(), shots()[2].clone()];
    let report = report(&timeline(&video, &[music_clip()]), &known());
    assert_eq!(of(&report, "gaps").status, Status::Passed, "{:?}", of(&report, "gaps"));
    assert_eq!(report.duration_s, 6.0);
}

#[test]
fn a_check_without_its_facts_is_not_done_and_names_what_is_missing() {
    let unclear = Music { media_id: "mu".into(), beats: Err("The engine found no steady beat.".into()) };
    let cut = Cut::new(&timeline(&shots(), &[music_clip()]), &media()).unwrap();
    let report = cut.check(&Known::default(), Ok(&unclear), Some(6.0));
    for name in ["beats", "near_copies", "words", "laughs", "loud", "noisy"] {
        let check = of(&report, name);
        assert_eq!(check.status, Status::NotDone, "{check:?}");
    }
    assert_eq!(of(&report, "beats").reason.as_deref(), Some("The engine found no steady beat."));
    assert!(of(&report, "words").reason.as_deref().unwrap().contains("m1, m2, m3"));
    assert_eq!(of(&report, "gaps").status, Status::Passed);
}

#[test]
fn facts_for_some_files_only_never_pass_and_still_report_what_they_show() {
    let mut known = known();
    known.words.remove("m3");
    known.stacks.remove("m1");
    known.stacks.insert("m2".into(), Some("s".into()));
    known.stacks.insert("m3".into(), Some("s".into()));
    let report = report(&timeline(&shots(), &[music_clip()]), &known);
    assert_eq!(of(&report, "words").status, Status::NotDone);
    let near = of(&report, "near_copies");
    assert_eq!((near.status, near.count), (Status::Found, 1));
    assert!(near.reason.as_deref().unwrap().contains("m1"));
}

#[test]
fn an_empty_timeline_passes_nothing() {
    let report = report(&timeline(&[], &[]), &known());
    assert_eq!(report.checks.len(), NAMES.len());
    assert!(report.checks.iter().all(|c| c.status == Status::NotDone), "{:?}", report.checks);
}

#[test]
fn a_long_list_of_faults_is_counted_and_cut_short() {
    let video: Vec<Value> = (0..80).map(|i| clip(&format!("c{i}"), "m1", f64::from(i) * 0.25, 1.0, 1.25)).collect();
    let report = report(&timeline(&video, &[]), &known());
    let short = of(&report, "short_shots");
    assert_eq!((short.count, short.findings.len()), (80, 40));
}

#[test]
fn the_music_is_the_one_asked_for_or_the_only_audio_file() {
    let one = Cut::new(&timeline(&shots(), &[music_clip()]), &media()).unwrap();
    assert_eq!(one.music(None).unwrap(), "mu");
    let two = [music_clip(), clip("n", "m4", 1.0, 0.0, 1.0)];
    let two = Cut::new(&timeline(&shots(), &two), &media()).unwrap();
    assert!(two.music(None).unwrap_err().contains("Several"));
    assert_eq!(two.music(Some("m4")).unwrap(), "m4");
    assert!(two.music(Some("nope")).is_err());
    assert!(Cut::new(&timeline(&shots(), &[]), &media()).unwrap().music(None).is_err());
    assert_eq!(one.picture_media(), ["m1", "m2", "m3"]);
    assert_eq!(one.sound_media(Some("mu")), ["m1", "m2", "m3"]);
}
