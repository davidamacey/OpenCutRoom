//! The examples of `docs/design/13_mask_contract.md` are what the types read and write, and what does not hold to the
//! contract is refused.

use std::path::PathBuf;

use serde::de::DeserializeOwned;
use serde_json::{Value, json};

use super::*;

fn folder() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/masks")
}

fn example(name: &str) -> String {
    std::fs::read_to_string(folder().join(name)).unwrap()
}

/// Reads `text` as a `T` and writes it again: nothing is lost, added or renamed.
fn round_trip<T: Serialize + DeserializeOwned>(text: &str) -> T {
    let read: T = serde_json::from_str(text).map_err(|e| format!("{e}: {text}")).unwrap();
    assert_eq!(serde_json::to_value(&read).unwrap(), serde_json::from_str::<Value>(text).unwrap());
    read
}

fn events(name: &str) -> Vec<FollowEvent> {
    example(name).lines().map(round_trip).collect()
}

/// The box around a mask's pixels, read column by column from the top.
fn around(mask: &Mask) -> MaskBox {
    let (height, width) = (mask.height(), mask.width());
    let (mut at, mut pixels) = (0, Vec::new());
    for (i, run) in mask.counts().iter().enumerate() {
        if i % 2 == 1 {
            pixels.extend((at..at + run).map(|p| (p / height, p % height)));
        }
        at += run;
    }
    let (left, right) = (pixels.iter().map(|p| p.0).min().unwrap(), pixels.iter().map(|p| p.0).max().unwrap());
    let (top, bottom) = (pixels.iter().map(|p| p.1).min().unwrap(), pixels.iter().map(|p| p.1).max().unwrap());
    let part = |edge: u32, side: u32| f64::from(edge) / f64::from(side);
    MaskBox { x1: part(left, width), y1: part(top, height), x2: part(right + 1, width), y2: part(bottom + 1, height) }
}

fn boxes_fit(objects: &[MaskedObject]) {
    for seen in objects.iter().filter_map(|o| o.seen.as_ref()) {
        assert_eq!(around(&seen.mask), seen.area);
    }
}

#[test]
fn every_example_is_read_and_written_as_it_stands() {
    let mut names: Vec<_> =
        std::fs::read_dir(folder()).unwrap().map(|f| f.unwrap().file_name().into_string().unwrap()).collect();
    names.sort();
    for name in &names {
        match name.as_str() {
            "abilities.json" => drop(round_trip::<MaskAbilities>(&example(name))),
            "busy.json" => assert_eq!(round_trip::<Refusal>(&example(name)).error.code, "busy"),
            "find_answer.json" => boxes_fit(&round_trip::<FindAnswer>(&example(name)).objects),
            "find_request.json" => check_subjects(&round_trip::<FindRequest>(&example(name)).subjects).unwrap(),
            "follow_request.json" => round_trip::<FollowRequest>(&example(name)).check().unwrap(),
            "follow_answer.ndjson" | "follow_cut_short.ndjson" | "follow_hidden.ndjson" => {
                for event in events(name) {
                    if let FollowEvent::Frame(frame) = event {
                        boxes_fit(&frame.objects);
                    }
                }
            }
            other => assert_eq!(other, "", "an example no test reads"),
        }
    }
    assert_eq!(names.len(), 8, "{names:?}");
}

#[test]
fn a_follow_ends_with_how_many_frames_there_were_and_whether_that_is_all() {
    for (name, cut_at) in
        [("follow_answer.ndjson", None), ("follow_hidden.ndjson", None), ("follow_cut_short.ndjson", Some(1_100_100))]
    {
        let mut events = events(name);
        let last = events.pop();
        let times: Vec<u64> = events
            .iter()
            .filter_map(|event| match event {
                FollowEvent::Frame(frame) => Some(frame.time_us),
                FollowEvent::Done(_) => None,
            })
            .collect();
        assert_eq!(times.len(), events.len(), "{name} ends once");
        assert!(times.is_sorted_by(|a, b| a < b), "{name}: {times:?}");
        let cut_short = cut_at.map(|at_us| CutShort { at_us, reason: "The file could not be read further.".into() });
        assert_eq!(last, Some(FollowEvent::Done(FollowDone { frames: times.len() as u64, cut_short })), "{name}");
    }
}

#[test]
fn a_mask_that_does_not_cover_its_picture_is_refused() {
    let read = |mask: Value| serde_json::from_value::<Mask>(mask);
    assert!(read(json!({ "height": 4, "width": 8, "counts": [0, 32] })).is_ok());
    for wrong in [
        json!({ "height": 4, "width": 8, "counts": [9, 2, 2, 2, 16] }),
        json!({ "height": 4, "width": 8, "counts": [9, 2, 2, 2, 18] }),
        json!({ "height": 4, "width": 8, "counts": [9, 0, 23] }),
        json!({ "height": 4, "width": 8, "counts": [] }),
        json!({ "height": 0, "width": 8, "counts": [0] }),
        json!({ "height": 4, "width": 16385, "counts": [65540] }),
        json!({ "height": 65536, "width": 65536, "counts": [u32::MAX, 1] }),
        json!({ "height": 4, "width": 8, "counts": "92221" }),
    ] {
        assert!(read(wrong.clone()).is_err(), "{wrong}");
    }
}

#[test]
fn a_request_outside_the_bounds_is_refused_with_a_reason() {
    let request: Value = serde_json::from_str(&example("follow_request.json")).unwrap();
    let click = json!({ "x": 0.5, "y": 0.5, "keep": true });
    let one = |object: u32, time: u64| json!({ "object": object, "prompts": [{ "time_us": time, "prompt": { "points": [click] } }] });
    for (at, value, reason) in [
        ("/range/end_us", json!(1_000_000), "empty"),
        ("/range/end_us", json!(61_000_001), "at most 60 seconds"),
        ("/range/start_us", json!(1_050_000), "inside the range"),
        ("/subjects", json!([]), "1 to 4 subjects"),
        ("/subjects", json!([1, 2, 3, 4, 5].map(|n| one(n, 1_000_000))), "1 to 4 subjects"),
        ("/subjects", json!([one(0, 1_000_000)]), "from 1"),
        ("/subjects", json!([one(2, 1_000_000), one(2, 1_000_000)]), "each once"),
        ("/subjects/0/prompts", json!([]), "1 to 64 frames"),
        ("/subjects/0/prompts/0/time_us", json!(1_100_100), "earliest first"),
        ("/subjects/0/prompts/0/prompt", json!({}), "Click on the subject"),
        ("/subjects/0/prompts/0/prompt/points", json!(vec![click.clone(); 65]), "At most 64 clicks"),
        ("/subjects/0/prompts/0/prompt/points/0/x", json!(1.01), "outside the picture"),
        (
            "/subjects/0/prompts/0/prompt",
            json!({ "box": { "x1": 0.5, "y1": 0.1, "x2": 0.5, "y2": 0.2 } }),
            "box is empty",
        ),
        ("/subjects/0/prompts/0/prompt", json!({ "text": " " }), "1 to 200 characters"),
    ] {
        let mut wrong = request.clone();
        *wrong.pointer_mut(at).unwrap() = value;
        let refused = serde_json::from_value::<FollowRequest>(wrong).unwrap().check().unwrap_err();
        assert_eq!(refused.status_and_code().1, "bad_request", "{at}");
        assert!(refused.to_string().contains(reason), "{at}: {refused}");
    }
}
