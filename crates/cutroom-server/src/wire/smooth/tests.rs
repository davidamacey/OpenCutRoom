//! The route and its job against a stand-in for Scarlet and one for `ffmpeg`.

use std::sync::Arc;

use axum::http::StatusCode;
use cutroom_core::JobState;
use serde_json::json;

use crate::wire::edit_room::{EditRoom, Scarlet};

const PATH: &str = "/api/projects/p1/smooth-motion";

/// A clip at quarter speed, and an `ffmpeg` that is this shell script.
async fn room(ffmpeg: &str) -> EditRoom {
    let mut room = EditRoom::new(Scarlet {
        tracks: json!([{ "id": "v1", "kind": "video", "name": "Video", "clips": [
            { "id": "c1", "kind": "media", "mediaId": "m1", "timelineIn": 0, "sourceIn": 1, "sourceOut": 3,
              "speed": 0.25 }] }]),
        ..Scarlet::default()
    })
    .await;
    let mut config = (*room.harness.state.config).clone();
    config.ffmpeg = config.data_dir.join("ffmpeg");
    cutroom_core::fixtures::write_program(&config.ffmpeg, &format!("#!/bin/sh\n{ffmpeg}\n")).unwrap();
    let file = config.data_dir.join("run.mov");
    std::fs::write(&file, "movie").unwrap();
    room.scarlet.lock().unwrap().media = vec![json!({ "id": "m1", "name": "run.mov", "kind": "video",
        "storage": "linked", "path": file, "fps": 30, "duration": 10, "hasAudio": true })];
    room.harness.state.config = Arc::new(config);
    room
}

fn scratch(room: &EditRoom) -> usize {
    std::fs::read_dir(room.harness.state.config.data_dir.join("voice/work")).unwrap().count()
}

#[tokio::test]
async fn a_slowed_clip_gets_a_smooth_copy_as_a_change_to_review() {
    let room = room("for last; do :; done\nprintf smooth > \"$last\"").await;
    let job = room.run(PATH, json!({ "clip_id": "c1" })).await;
    assert_eq!(job.state, JobState::Succeeded, "{:?}", job.error);
    assert_eq!(job.result.unwrap(), json!({ "media_id": "new", "change_id": "ch1" }));
    let scarlet = room.scarlet.lock().unwrap();
    let upload = &scarlet.uploads[0];
    assert!(upload.contains("run (smooth).mov") && upload.contains("video") && upload.contains("smooth"), "{upload}");
    let change = &scarlet.changes[0];
    assert!(change.get("autoApprove").is_none(), "the editor reviews it");
    let patch = json!({ "mediaId": "new", "sourceIn": 0.0, "sourceOut": 2.0, "audioTrack": 0 });
    assert_eq!(change["ops"], json!([{ "op": "updateClip", "clipId": "c1", "patch": patch }]));
    assert_eq!(scratch(&room), 0);
}

#[tokio::test]
async fn cancel_stops_the_work_and_leaves_nothing_behind() {
    let room = room("for last; do :; done\nprintf half > \"$last\"\necho out_time_us=1000000\nexec sleep 60").await;
    let job = room.start(PATH, json!({ "clip_id": "c1" })).await;
    room.until(&job, |job| job.progress > 0.1).await;
    assert_eq!(scratch(&room), 1);
    room.harness.state.jobs.cancel(job.id).await.unwrap();
    let ended = room.until(&job, |job| job.state.is_finished()).await;
    assert_eq!((ended.state, scratch(&room)), (JobState::Cancelled, 0));
    let scarlet = room.scarlet.lock().unwrap();
    assert!(scarlet.uploads.is_empty() && scarlet.changes.is_empty());
}

#[tokio::test]
async fn a_request_that_makes_no_sense_is_refused() {
    let room = room("exit 1").await;
    for body in [json!({}), json!({ "clip_id": "../x" }), json!({ "clip_id": "c1", "branch": "" })] {
        assert_eq!(room.post(PATH, body.clone()).await.0, StatusCode::BAD_REQUEST, "{body}");
    }
    room.scarlet.lock().unwrap().tracks[0]["clips"][0]["speed"] = json!(1);
    let job = room.run(PATH, json!({ "clip_id": "c1" })).await;
    assert!(job.error.unwrap().contains("Slow the clip down"));
}
