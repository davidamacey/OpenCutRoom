use serde_json::{Value, json};

use super::*;

/// A minute at 120 bpm in four: a two-second bar from 0.5 s on, and level `db` for each half second.
fn song_of(db: impl Fn(usize) -> f64) -> Song {
    let downbeats: Vec<f64> = (0..30).map(|i| 0.5 + 2.0 * f64::from(i)).collect();
    let levels: Vec<f64> = (0..120).map(db).collect();
    let reading = json!({
        "from": 0, "to": 60, "beats": [], "downbeats": downbeats, "tempo": { "bpm": 120 },
        "levels": { "stepSeconds": 0.5, "db": levels },
    });
    serde_json::from_value(reading).unwrap()
}

fn song() -> Song {
    song_of(|_| -20.0)
}

/// Where a fit in two parts leaves the song and where it lands.
fn jump(fit: &Fit) -> (f64, f64) {
    assert_eq!(fit.parts.len(), 2, "{fit:?}");
    (fit.parts[0].1, fit.parts[1].0)
}

fn is_downbeat(at: f64) -> bool {
    ((at - 0.5) / 2.0).fract().abs() < 1e-9
}

#[test]
fn a_join_falls_on_bars_and_the_length_is_within_half_a_bar() {
    for tenths in (80..=590).step_by(7) {
        let target = f64::from(tenths) / 10.0;
        let fit = song().fit(0.0, target).unwrap();
        assert!((fit.length() - target).abs() <= 1.0 + MEET, "{target}: {fit:?}");
        assert_eq!((fit.parts[0].0, fit.parts.last().unwrap().1), (0.0, 60.0), "the intro and the ending stay");
        for pair in fit.parts.windows(2) {
            assert!(is_downbeat(pair[0].1) && is_downbeat(pair[1].0), "{target}: {fit:?}");
            assert!(pair[1].0 > pair[0].1, "nothing is played twice: {fit:?}");
        }
    }
}

#[test]
fn a_whole_phrase_goes_and_four_bars_stay_at_either_end() {
    let fit = song().fit(0.0, 29.0).unwrap();
    let (leave, land) = jump(&fit);
    assert!((land - leave - 32.0).abs() < 1e-9, "sixteen bars, not fifteen: {fit:?}");
    assert!(leave >= 6.0 && 60.0 - land >= 7.0, "{fit:?}");
}

#[test]
fn the_jump_goes_between_bars_that_are_as_loud_as_each_other() {
    // Quiet for 20.5 s, loud until 44.5 s, quiet again: a jump out of the quiet lands in the quiet.
    let song = song_of(|i| if (41..89).contains(&i) { -8.0 } else { -30.0 });
    let fit = song.fit(0.0, 30.0).unwrap();
    let (leave, land) = jump(&fit);
    let loud = |at: f64| (20.5..44.5).contains(&at);
    assert_eq!(loud(leave), loud(land), "{fit:?}");
}

#[test]
fn what_cannot_be_fitted_says_why() {
    let message = |result: Result<Fit, Unfit>| result.unwrap_err().to_string();
    let short = message(song().fit(0.0, 75.0));
    assert!(short.contains("too short") && short.contains("1:00.0") && short.contains("1:15.0"), "{short}");
    assert!(message(song().fit(20.0, 45.0)).contains("0:40.0"), "counted from where the song starts");
    assert!(message(song().fit(0.0, 1.0)).contains("cannot be cut down to 0:01.0"));
    let unclear: Song = serde_json::from_value(json!({ "from": 0, "to": 60, "meter": { "unclear": "x" } })).unwrap();
    assert_eq!(unclear.fit(0.0, 30.0), Err(Unfit::NoBars));
    assert_eq!(unclear.fit(0.0, 60.0).unwrap().parts, [(0.0, 60.0)], "a whole song needs no bars");
}

fn timeline(music: &[Value]) -> Value {
    json!({ "tracks": [
        { "id": "v1", "kind": "video", "name": "Video", "clips": [
            { "id": "c1", "kind": "media", "mediaId": "m1", "timelineIn": 0, "sourceIn": 5, "sourceOut": 20, "speed": 0.5 },
            { "id": "c2", "kind": "color", "timelineIn": 30, "timelineOut": 32, "color": "#000" },
            { "id": "c3", "kind": "color", "timelineIn": 32, "timelineOut": 90, "color": "#000", "enabled": false },
        ]},
        { "id": "a1", "kind": "audio", "name": "Music", "clips": music },
    ]})
}

fn placed() -> Value {
    json!({ "id": "s1", "kind": "media", "mediaId": "mu", "timelineIn": 1, "sourceIn": 0, "sourceOut": 31, "volume": 0.4,
        "audioFadeIn": 0.5, "audioFadeOut": 2, "link": "l", "volumeKeyframes": [{ "time": 10, "db": -12 }] })
}

fn ids() -> impl FnMut() -> String {
    let mut n = 0;
    move || {
        n += 1;
        format!("n{n}")
    }
}

#[test]
fn a_placed_song_is_cut_in_two_with_a_crossfade_on_the_bar() {
    let timeline = timeline(&[placed()]);
    let place = Place::of_clip(&timeline, "s1").unwrap();
    let fit = Fit { parts: vec![(0.0, 8.5), (40.5, 60.0)] };
    let ops = place.ops(&timeline, &fit, ids()).unwrap();
    assert_eq!(ops[0]["patch"], json!({ "sourceIn": 0.0, "sourceOut": 8.53, "audioFadeOut": FADE_S }));
    let second = &ops[1]["clip"];
    assert_eq!((&ops[1]["trackId"], &second["mediaId"], &second["volume"]), (&json!("a1"), &json!("mu"), &json!(0.4)));
    let number = |key: &str| second[key].as_f64().unwrap();
    // The downbeat it lands on plays 8.5 s after the song's start at 1 s, with 0.03 s of the crossfade before it.
    assert!((number("timelineIn") - 9.47).abs() < 1e-9 && (number("sourceIn") - 40.47).abs() < 1e-9, "{second}");
    assert_eq!((number("audioFadeIn"), number("audioFadeOut")), (FADE_S, 2.0));
    let key = second["volumeKeyframes"][0]["time"].as_f64().unwrap();
    assert!((key + number("timelineIn") - 11.0).abs() < 1e-9, "the dip stays where it was in the video");
    assert!(second.get("link").is_none());
}

#[test]
fn a_compound_clip_is_no_song() {
    let mut nest = placed();
    nest["mediaId"] = json!("compound_a");
    assert!(matches!(Place::of_clip(&timeline(&[nest]), "s1"), Err(Unfit::Clip(_))));
}

#[test]
fn a_fitted_song_can_be_fitted_again_from_either_part() {
    let first = timeline(&[placed()]);
    let fit = Fit { parts: vec![(0.0, 8.5), (40.5, 60.0)] };
    let ops = Place::of_clip(&first, "s1").unwrap().ops(&first, &fit, ids()).unwrap();
    let mut left = placed();
    for (key, value) in ops[0]["patch"].as_object().unwrap() {
        left[key] = value.clone();
    }
    let fitted = timeline(&[left, ops[1]["clip"].clone()]);
    for id in ["s1", "n1"] {
        let place = Place::of_clip(&fitted, id).unwrap();
        assert_eq!((place.at, place.source_in, place.fade_out), (1.0, 0.0, 2.0));
        let again = place.ops(&fitted, &Fit { parts: vec![(0.0, 60.0)] }, ids()).unwrap();
        assert_eq!(again[0], json!({ "op": "removeClip", "clipId": "n1" }));
        assert_eq!(again[1]["patch"], json!({ "sourceIn": 0.0, "sourceOut": 60.0, "audioFadeOut": 2.0 }));
        assert_eq!(again.len(), 2);
    }
}

#[test]
fn a_song_not_placed_yet_goes_on_the_music_track_where_that_is_free() {
    let fit = Fit { parts: vec![(0.0, 8.5), (40.5, 60.0)] };
    let empty = timeline(&[]);
    let ops = Place::new("mu", 0.0).ops(&empty, &fit, ids()).unwrap();
    assert_eq!((ops.len(), &ops[0]["trackId"], &ops[1]["trackId"]), (2, &json!("a1"), &json!("a1")));
    let taken = timeline(&[placed()]);
    let ops = Place::new("mu", 0.0).ops(&taken, &fit, ids()).unwrap();
    assert_eq!((&ops[0]["op"], &ops[0]["track"]["name"]), (&json!("addTrack"), &json!("Music")));
    assert_eq!(ops[1]["trackId"], ops[0]["track"]["id"]);
}

#[test]
fn a_song_that_cannot_be_cut_is_refused() {
    let whole = Fit { parts: vec![(0.0, 31.0)] };
    let same = timeline(&[placed()]);
    assert_eq!(Place::of_clip(&same, "s1").unwrap().ops(&same, &whole, ids()), Err(Unfit::Already));
    let mut next = placed();
    next["id"] = json!("s2");
    next["timelineIn"] = json!(33);
    let two = timeline(&[placed(), next]);
    let long = Fit { parts: vec![(0.0, 40.0)] };
    let refused = Place::of_clip(&two, "s1").unwrap().ops(&two, &long, ids()).unwrap_err();
    assert!(refused.to_string().contains("in the way"));
    let mut fast = placed();
    fast["speed"] = json!(1.5);
    assert!(Place::of_clip(&timeline(&[fast]), "s1").unwrap_err().to_string().contains("normal speed"));
    assert!(Place::of_clip(&same, "c1").unwrap_err().to_string().contains("sound track"));
    assert!(Place::of_clip(&same, "gone").is_err());
}

#[test]
fn the_picture_ends_with_its_last_clip_that_is_on() {
    let mut cut = timeline(&[placed()]);
    assert!((picture_end(&cut) - 32.0).abs() < 1e-9);
    let look = json!({ "id": "g", "kind": "adjustment", "timelineIn": 0, "timelineOut": 50, "effects": [] });
    cut["tracks"].as_array_mut().unwrap().push(json!({ "id": "v2", "kind": "video", "clips": [look] }));
    assert!((picture_end(&cut) - 32.0).abs() < 1e-9, "an adjustment clip shows nothing past the pictures under it");
}
