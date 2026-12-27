//! The route and its job against a stand-in for Scarlet.

use axum::http::StatusCode;
use cutroom_core::JobState;
use serde_json::{Value, json};

use crate::wire::edit_room::{EditRoom, Scarlet};

const PATH: &str = "/api/projects/p1/audio/fit";

/// Thirty seconds of picture over a minute of music with a bar every two seconds.
async fn room() -> EditRoom {
    let downbeats: Vec<f64> = (0..30).map(|i| 0.5 + 2.0 * f64::from(i)).collect();
    EditRoom::new(Scarlet {
        tracks: json!([
            { "id": "v1", "kind": "video", "name": "Video", "clips": [
                { "id": "c1", "kind": "media", "mediaId": "m1", "timelineIn": 0, "sourceIn": 0, "sourceOut": 30 }] },
            { "id": "a1", "kind": "audio", "name": "Music", "clips": [
                { "id": "s1", "kind": "media", "mediaId": "mu", "timelineIn": 0, "sourceIn": 0, "sourceOut": 60 }] },
        ]),
        media: vec![json!({ "id": "mu", "name": "dawn.mp3", "kind": "audio", "path": "dawn.mp3" })],
        beats: json!({ "from": 0, "to": 60, "downbeats": downbeats }),
        ..Scarlet::default()
    })
    .await
}

#[tokio::test]
async fn a_song_is_fitted_to_the_picture_as_a_change_to_review() {
    let room = room().await;
    let job = room.run(PATH, json!({ "clip_id": "s1" })).await;
    assert_eq!(job.state, JobState::Succeeded, "{:?}", job.error);
    let result = job.result.unwrap();
    let length = result["length_s"].as_f64().unwrap();
    assert!((length - 30.0).abs() <= 1.0, "{result}");
    assert_eq!((&result["change_id"], &result["target_s"]), (&json!("ch1"), &json!(30.0)));
    assert_eq!(result["joins_s"].as_array().unwrap().len(), 1);

    let changes = room.scarlet.lock().unwrap().changes.clone();
    assert_eq!(changes.len(), 1);
    let change = &changes[0];
    assert!(change.get("autoApprove").is_none(), "the editor reviews it");
    let ops: Vec<&str> = change["ops"].as_array().unwrap().iter().map(|o| o["op"].as_str().unwrap()).collect();
    assert_eq!(ops, ["updateClip", "addClip"]);
}

#[tokio::test]
async fn a_song_in_the_project_is_placed_at_the_length_asked_for() {
    let room = room().await;
    let job = room.run(PATH, json!({ "media_id": "mu", "at": 70, "target_s": 20 })).await;
    assert_eq!(job.state, JobState::Succeeded, "{:?}", job.error);
    let ops = room.scarlet.lock().unwrap().changes[0]["ops"].clone();
    assert_eq!((&ops[0]["trackId"], &ops[0]["clip"]["timelineIn"]), (&json!("a1"), &json!(70.0)));
}

#[tokio::test]
async fn too_short_a_song_says_so_and_changes_nothing() {
    let room = room().await;
    let job = room.run(PATH, json!({ "clip_id": "s1", "target_s": 90 })).await;
    assert_eq!(job.state, JobState::Failed);
    assert!(job.error.unwrap().contains("too short"));
    assert_eq!(room.scarlet.lock().unwrap().changes.len(), 0);
}

#[tokio::test]
async fn a_request_that_makes_no_sense_is_refused() {
    let room = room().await;
    let bad: [Value; 6] = [
        json!({}),
        json!({ "clip_id": "s1", "media_id": "mu" }),
        json!({ "clip_id": "../x" }),
        json!({ "clip_id": "s1", "target_s": 0 }),
        json!({ "clip_id": "s1", "at": 2 }),
        json!({ "clip_id": "s1", "autoApprove": true }),
    ];
    for body in bad {
        let (status, answer) = room.post(PATH, body.clone()).await;
        assert!(status == StatusCode::BAD_REQUEST, "{body}: {status} {answer}");
    }
}
