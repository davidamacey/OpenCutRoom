//! Which part of its file a clip has followed, and the change that gives it the mask.

use serde_json::json;

use super::*;

fn timeline(extra: &Value) -> Value {
    let mut clip =
        json!({ "id": "c", "kind": "media", "mediaId": "m1", "timelineIn": 0, "sourceIn": 2, "sourceOut": 5 });
    clip.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
    let next = json!({ "id": "next", "kind": "media", "mediaId": "m2", "timelineIn": 50, "sourceIn": 0, "sourceOut": 1,
        "transitionIn": { "type": "dissolve", "duration": 0.8 } });
    json!({ "tracks": [{ "id": "v1", "kind": "video", "clips": [next, clip] },
        { "id": "a1", "kind": "audio", "clips": [
            { "id": "s", "kind": "media", "mediaId": "m1", "timelineIn": 0, "sourceIn": 0, "sourceOut": 1 }] }] })
}

fn clip(extra: &Value) -> FollowedClip {
    FollowedClip::find(&timeline(extra), "c").unwrap()
}

#[test]
fn the_part_followed_includes_what_the_transitions_show() {
    assert_eq!(clip(&json!({})).span_us(Some(60.0)), (2_000_000, 5_800_000));
    // The file ends before the next clip's transition does.
    assert_eq!(clip(&json!({})).span_us(Some(5.5)), (2_000_000, 5_500_000));
    assert_eq!(clip(&json!({})).span_us(None), (2_000_000, 5_000_000));
    let fades_in = json!({ "transitionIn": { "type": "dissolve", "duration": 1.0 }, "speed": 0.5 });
    assert_eq!(clip(&fades_in).span_us(Some(60.0)), (1_500_000, 5_400_000));
    // Played backwards, what comes before the clip is what follows it in the file.
    let backwards = json!({ "reverse": true, "transitionIn": { "type": "dissolve", "duration": 1.0 } });
    assert_eq!(clip(&backwards).span_us(Some(60.0)), (1_200_000, 6_000_000));
    // A held picture is one frame.
    assert_eq!(clip(&json!({ "freezeFrame": true })).span_us(Some(60.0)), (2_000_000, 2_000_001));
}

#[test]
fn the_change_gives_the_clip_the_mask_and_keeps_how_its_edge_was_set() {
    let fresh = clip(&json!({})).give("mask-1", 2_002_000, MaskUse::Effects);
    let mask = json!({ "mediaId": "mask-1", "sourceStart": 2.002, "use": "effects" });
    assert_eq!(fresh, json!({ "op": "updateClip", "clipId": "c", "patch": { "subjectMask": mask } }));
    let had = json!({ "subjectMask": { "mediaId": "old", "sourceStart": 1.0, "use": "effects", "invert": true,
        "feather": 0.02, "grow": -0.01 } });
    let again = clip(&had).give("mask-2", 2_000_000, MaskUse::Cutout);
    let mask = json!({ "mediaId": "mask-2", "sourceStart": 2.0, "use": "cutout", "invert": true, "feather": 0.02,
        "grow": -0.01 });
    assert_eq!(again["patch"]["subjectMask"], mask);
}

#[test]
fn only_a_video_clip_is_followed() {
    let refused = |id: &str| FollowedClip::find(&timeline(&json!({})), id).unwrap_err();
    assert!(matches!(refused("s"), MaskError::BadRequest(why) if why.contains("video clip")));
    assert!(matches!(refused("gone"), MaskError::NotFound(_)));
}
