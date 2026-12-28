//! The routes and the follow job against stand-ins for Scarlet and for a mask service that answers the contract's
//! shapes, over a real video that `ffmpeg` makes.

use std::process::Command as Program;
use std::sync::Arc;
use std::time::{Duration, Instant};

use axum::body::{Body, to_bytes};
use axum::http::{Request, StatusCode, header};
use cutroom_core::{JobState, Settings};
use serde_json::{Value, json};
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

use crate::app_tests::{API_TOKEN, Harness, harness};
use crate::wire::edit_room::{EditRoom, Scarlet};

const FIND: &str = "/api/projects/p1/masks/find";
const FOLLOW: &str = "/api/projects/p1/masks/follow";

async fn ask(h: &Harness, verb: &str, route: &str, body: &Value) -> (StatusCode, Option<String>, Value) {
    let request = Request::builder()
        .method(verb)
        .uri(route)
        .header(header::AUTHORIZATION, format!("Bearer {API_TOKEN}"))
        .header(header::CONTENT_TYPE, "application/json")
        .body(if body.is_null() { Body::empty() } else { Body::from(body.to_string()) })
        .unwrap();
    let response = h.call(request).await;
    let status = response.status();
    let retry = response.headers().get(header::RETRY_AFTER).map(|v| v.to_str().unwrap().to_owned());
    let bytes = to_bytes(response.into_body(), 64 * 1024).await.unwrap();
    (status, retry, serde_json::from_slice(&bytes).unwrap_or(Value::Null))
}

fn prompt() -> Value {
    json!({ "points": [{ "x": 0.5, "y": 0.5, "keep": true }] })
}

fn requests() -> [(&'static str, Value); 2] {
    [
        (FIND, json!({ "media_id": "m1", "time_us": 250_000, "subjects": [{ "object": 1, "prompt": prompt() }] })),
        (
            FOLLOW,
            json!({ "clip_id": "c1", "use": "effects",
                "subjects": [{ "object": 1, "prompts": [{ "time_us": 250_000, "prompt": prompt() }] }] }),
        ),
    ]
}

fn set_address(h: &Harness, url: &str) {
    h.state.settings.set(Settings { masks_url: Some(url.to_owned()), ..Settings::default() });
}

/// The whole 16 by 8 picture of the test's video.
fn seen() -> Value {
    json!({ "object": 1, "seen": { "score": 0.9, "box": { "x1": 0.0, "y1": 0.0, "x2": 1.0, "y2": 1.0 },
        "mask": { "height": 8, "width": 16, "counts": [0, 128] } } })
}

/// Frames of the video at these microseconds, then the end.
fn lines(times: &[u64]) -> String {
    let mut lines: Vec<String> = times
        .iter()
        .map(|time_us| json!({ "type": "frame", "time_us": time_us, "objects": [seen()] }).to_string())
        .collect();
    lines.push(json!({ "type": "done", "frames": times.len(), "cut_short": null }).to_string());
    lines.join("\n") + "\n"
}

/// A mask service that takes clicks, and answers a follow with `follow`.
async fn service(follow: ResponseTemplate) -> MockServer {
    let server = MockServer::start().await;
    let abilities = json!({ "model": "made-up", "find": true, "follow": true, "prompts": ["points"],
        "qualities": ["fast", "better"], "max_objects": 4, "max_range_us": 60_000_000 });
    for (verb, route, answer) in [
        ("GET", "/v1/masks", ResponseTemplate::new(200).set_body_json(abilities)),
        ("POST", "/v1/masks/find", ResponseTemplate::new(200).set_body_json(json!({ "objects": [seen()] }))),
        ("POST", "/v1/masks/follow", follow),
    ] {
        Mock::given(method(verb)).and(path(route)).respond_with(answer).mount(&server).await;
    }
    server
}

fn stream(body: String) -> ResponseTemplate {
    ResponseTemplate::new(200).set_body_raw(body, "application/x-ndjson")
}

/// What was sent to follow, as text.
async fn follows(server: &MockServer) -> Vec<String> {
    let requests = server.received_requests().await.unwrap();
    requests
        .iter()
        .filter(|r| r.url.path() == "/v1/masks/follow")
        .map(|r| String::from_utf8_lossy(&r.body).into_owned())
        .collect()
}

/// A project whose one clip shows 0.2 to 0.6 s of a second of 10 pictures, and has a mask already.
async fn room(server: &MockServer) -> EditRoom {
    let had = json!({ "mediaId": "old", "sourceStart": 0.0, "use": "cutout", "invert": true, "feather": 0.02,
        "grow": -0.01 });
    let clip = json!({ "id": "c1", "kind": "media", "mediaId": "m1", "timelineIn": 0, "sourceIn": 0.2,
        "sourceOut": 0.6, "subjectMask": had });
    let tracks = json!([{ "id": "v1", "kind": "video", "name": "Video", "clips": [clip] }]);
    let room = EditRoom::new(Scarlet { tracks, ..Scarlet::default() }).await;
    let file = room.harness.state.config.data_dir.join("run.mp4");
    let made = Program::new("ffmpeg")
        .args(["-v", "error", "-f", "lavfi", "-i", "testsrc=s=16x8:r=10:d=1", "-pix_fmt", "yuv420p"])
        .arg(&file)
        .status()
        .expect("these tests need ffmpeg on PATH");
    assert!(made.success());
    room.scarlet.lock().unwrap().media = vec![json!({ "id": "m1", "name": "run.mp4", "kind": "video",
        "storage": "linked", "path": file, "fps": 10, "duration": 1 })];
    set_address(&room.harness, &server.uri());
    room
}

/// The files left of a job's work, and of what is kept.
fn left(room: &EditRoom) -> (usize, usize) {
    let data = Arc::clone(&room.harness.state.config);
    let count = |folder: &str| std::fs::read_dir(data.data_dir.join(folder)).map_or(0, Iterator::count);
    (count("voice/work"), count("masks"))
}

#[tokio::test]
async fn without_an_address_every_route_says_the_feature_is_off_and_why() {
    let h = harness(false).await;
    let (status, _, answer) = ask(&h, "GET", "/api/masks", &Value::Null).await;
    assert_eq!((status, &answer["ready"], &answer["abilities"]), (StatusCode::OK, &json!(false), &Value::Null));
    let reason = answer["reason"].as_str().unwrap().to_owned();
    assert!(reason.contains("Add its address in Settings"), "{reason}");
    for (route, body) in requests() {
        let (status, _, answer) = ask(&h, "POST", route, &body).await;
        assert_eq!(status, StatusCode::CONFLICT, "{route}: {answer}");
        assert_eq!(answer["error"], json!({ "code": "masks_not_configured", "message": reason }), "{route}");
    }
}

#[tokio::test]
async fn a_service_that_does_not_answer_is_said_to_be_so() {
    let h = harness(false).await;
    set_address(&h, "http://127.0.0.1:1");
    let (_, _, answer) = ask(&h, "GET", "/api/masks", &Value::Null).await;
    assert_eq!((&answer["ready"], &answer["reason"]), (&json!(false), &json!("The mask service did not answer.")));
    let (status, _, answer) = ask(&h, "POST", FOLLOW, &requests()[1].1).await;
    assert_eq!((status, &answer["error"]["code"]), (StatusCode::BAD_GATEWAY, &json!("masks_unreachable")));
}

#[tokio::test]
async fn a_wrong_request_is_refused_as_one() {
    let h = harness(false).await;
    for (route, body) in requests() {
        for (field, value) in [
            ("subjects", json!([])),
            ("media_id", json!("../m1")),
            ("clip_id", json!("../c1")),
            ("branch", json!(" ")),
            ("use", json!("blur")),
            ("nope", json!(1)),
        ] {
            let mut wrong = body.clone();
            wrong[field] = value;
            let (status, _, answer) = ask(&h, "POST", route, &wrong).await;
            assert_eq!(
                (status, &answer["error"]["code"]),
                (StatusCode::BAD_REQUEST, &json!("bad_request")),
                "{route} {field}"
            );
        }
    }
    let (route, mut long) = requests()[1].clone();
    (long["start_us"], long["end_us"]) = (json!(0), json!(60_000_001));
    assert_eq!(ask(&h, "POST", route, &long).await.0, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn a_find_answers_the_masks_of_the_frame_shown_then_and_changes_nothing() {
    let server = service(stream(lines(&[]))).await;
    let room = room(&server).await;
    let (status, _, answer) = ask(&room.harness, "GET", "/api/masks", &Value::Null).await;
    assert_eq!((status, &answer["ready"], &answer["reason"]), (StatusCode::OK, &json!(true), &Value::Null));
    assert_eq!(answer["abilities"]["model"], json!("made-up"));
    let (status, found) = room.post(FIND, requests()[0].1.clone()).await;
    assert_eq!(status, StatusCode::OK, "{found}");
    assert_eq!(found, json!({ "time_us": 200_000, "objects": [seen()] }));
    let elsewhere = json!({ "media_id": "m1", "time_us": 0, "subjects": [{ "object": 1, "prompt": prompt() }] });
    room.scarlet.lock().unwrap().media[0]["kind"] = json!("audio");
    let (status, refused) = room.post(FIND, elsewhere).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{refused}");
    let scarlet = room.scarlet.lock().unwrap();
    assert!(scarlet.changes.is_empty() && scarlet.uploads.is_empty());
}

#[tokio::test]
async fn a_busy_service_answers_429_with_when_to_ask_again() {
    let server = MockServer::start().await;
    let busy = ResponseTemplate::new(429).insert_header("Retry-After", "7");
    Mock::given(method("POST")).and(path("/v1/masks/find")).respond_with(busy).mount(&server).await;
    let room = room(&server).await;
    let (status, retry, answer) = ask(&room.harness, "POST", FIND, &requests()[0].1).await;
    assert_eq!((status, retry.as_deref()), (StatusCode::TOO_MANY_REQUESTS, Some("7")), "{answer}");
}

#[tokio::test]
async fn a_follow_adds_the_mask_video_to_a_masks_folder_and_proposes_it_on_the_clip() {
    let server = service(stream(lines(&[200_000, 300_000, 400_000, 500_000]))).await;
    let room = room(&server).await;
    let body = requests()[1].1.clone();
    let job = room.run(FOLLOW, body.clone()).await;
    assert_eq!(job.state, JobState::Succeeded, "{:?}", job.error);
    assert_eq!(job.result.unwrap(), json!({ "media_id": "new", "change_id": "ch1", "start_us": 200_000, "frames": 4 }));
    {
        let scarlet = room.scarlet.lock().unwrap();
        let upload = &scarlet.uploads[0];
        assert!(upload.contains("run (mask).mov") && upload.contains("video"), "{upload}");
        assert_eq!(scarlet.organized, [("new".to_owned(), json!({ "action": "move", "folder": "Masks" }))]);
        let change = &scarlet.changes[0];
        assert!(change.get("autoApprove").is_none(), "the editor reviews it");
        // The new mask, for the use asked for; how its edge was set on the clip before stays.
        let mask = json!({ "mediaId": "new", "sourceStart": 0.2, "use": "effects", "invert": true, "feather": 0.02,
            "grow": -0.01 });
        assert_eq!(change["ops"], json!([{ "op": "updateClip", "clipId": "c1", "patch": { "subjectMask": mask } }]));
    }
    assert_eq!(left(&room), (0, 2));

    // The same asking again: nothing is followed or added a second time.
    let added = json!({ "id": "new", "name": "run (mask).mov", "kind": "video", "path": "media/new.mov" });
    room.scarlet.lock().unwrap().media.push(added);
    let again = room.run(FOLLOW, body).await;
    assert_eq!(again.state, JobState::Succeeded, "{:?}", again.error);
    assert_eq!(follows(&server).await.len(), 1);
    let scarlet = room.scarlet.lock().unwrap();
    assert_eq!((scarlet.uploads.len(), scarlet.changes.len()), (1, 2));
}

/// The page marks 1 ms into a frame, and in slow motion it can mark one frame of the file twice.
#[tokio::test]
async fn one_frame_marked_twice_is_followed_with_both_marks() {
    let server = service(stream(lines(&[200_000, 300_000, 400_000, 500_000]))).await;
    let room = room(&server).await;
    let mark = |x: f64| json!({ "time_us": 201_000, "prompt": { "points": [{ "x": x, "y": 0.5, "keep": true }] } });
    let mut body = requests()[1].1.clone();
    body["subjects"][0]["prompts"] = json!([mark(0.25), mark(0.75)]);
    let job = room.run(FOLLOW, body).await;
    assert_eq!(job.state, JobState::Succeeded, "{:?}", job.error);
    let sent = &follows(&server).await[0];
    let merged =
        "\"prompts\":[{\"time_us\":200000,\"prompt\":{\"points\":[{\"x\":0.25,\"y\":0.5,\"keep\":true},{\"x\":0.75,";
    assert!(sent.contains(merged), "{sent}");
}

#[tokio::test]
async fn a_cut_short_follow_fails_and_nothing_reaches_the_project() {
    let cut = lines(&[200_000, 300_000])
        .replace("\"cut_short\":null", "\"cut_short\":{\"at_us\":400000,\"reason\":\"Out of memory.\"}");
    let server = service(stream(cut)).await;
    let room = room(&server).await;
    let job = room.run(FOLLOW, requests()[1].1.clone()).await;
    assert_eq!(job.state, JobState::Failed);
    assert!(job.error.as_deref().unwrap().contains("followed only up to 0.40 seconds"), "{:?}", job.error);
    let scarlet = room.scarlet.lock().unwrap();
    assert!(scarlet.uploads.is_empty() && scarlet.changes.is_empty());
    assert_eq!(left(&room), (0, 0));
}

#[tokio::test]
async fn cancel_stops_the_follow_within_a_second_and_leaves_nothing() {
    let slow = stream(lines(&[200_000])).set_delay(Duration::from_secs(60));
    let server = service(slow).await;
    let room = room(&server).await;
    let job = room.start(FOLLOW, requests()[1].1.clone()).await;
    let asked = async {
        while follows(&server).await.is_empty() {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    };
    tokio::time::timeout(Duration::from_secs(20), asked).await.expect("the service was not asked");
    let stopped = Instant::now();
    room.harness.state.jobs.cancel(job.id).await.unwrap();
    let ended = room.until(&job, |job| job.state.is_finished()).await;
    assert_eq!(ended.state, JobState::Cancelled);
    assert!(stopped.elapsed() < Duration::from_secs(1), "{:?}", stopped.elapsed());
    assert_eq!(left(&room), (0, 0));
    let scarlet = room.scarlet.lock().unwrap();
    assert!(scarlet.uploads.is_empty() && scarlet.changes.is_empty());
}

#[tokio::test]
async fn what_the_service_cannot_do_is_refused_before_a_job_starts() {
    let server = service(stream(lines(&[]))).await;
    let room = room(&server).await;
    let mut words = requests()[1].1.clone();
    words["subjects"][0]["prompts"][0]["prompt"] = json!({ "text": "the dog" });
    let (status, answer) = room.post(FOLLOW, words).await;
    assert_eq!((status, &answer["error"]["code"]), (StatusCode::CONFLICT, &json!("masks_unavailable")), "{answer}");
    assert!(answer["error"]["message"].as_str().unwrap().contains("words"), "{answer}");
}
