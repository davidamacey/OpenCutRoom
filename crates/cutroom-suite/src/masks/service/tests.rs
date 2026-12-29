//! The adapter against a stand-in for a mask service that answers the contract's examples.

use std::path::PathBuf;
use std::time::Duration;

use futures_util::StreamExt;
use serde_json::Value;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

use super::*;
use crate::masks::{FindRequest, FollowRequest, MaskFrame};

fn example(name: &str) -> String {
    std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/masks").join(name)).unwrap()
}

fn answer(name: &str) -> ResponseTemplate {
    ResponseTemplate::new(200).set_body_raw(example(name), "application/json")
}

async fn serving(verb: &str, route: &str, response: ResponseTemplate) -> (MockServer, MaskService) {
    let server = MockServer::start().await;
    Mock::given(method(verb)).and(path(route)).respond_with(response).mount(&server).await;
    let service = MaskService::new(&format!("{}/", server.uri())).unwrap();
    (server, service)
}

/// The text of what the service was sent.
async fn sent(server: &MockServer) -> String {
    let requests = server.received_requests().await.unwrap();
    String::from_utf8_lossy(&requests[0].body).into_owned()
}

fn video() -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("holiday of the smiths.mp4");
    std::fs::write(&file, "the whole video").unwrap();
    (dir, file)
}

fn asked() -> FollowRequest {
    serde_json::from_str(&example("follow_request.json")).unwrap()
}

/// What a follow answers when the service sends `lines`.
async fn follow_answered(lines: String) -> Vec<Result<MaskFrame, MaskError>> {
    let response = ResponseTemplate::new(200).set_body_raw(lines, "application/x-ndjson");
    let (_server, service) = serving("POST", "/v1/masks/follow", response).await;
    let (_dir, file) = video();
    let FollowRequest { range, subjects } = asked();
    service.follow(&file, range, &subjects).await.unwrap().collect().await
}

#[tokio::test]
async fn what_the_service_can_do_is_read() {
    let (_server, service) = serving("GET", "/v1/masks", answer("abilities.json")).await;
    let abilities = service.abilities().await.unwrap();
    assert_eq!(
        serde_json::to_value(abilities).unwrap(),
        serde_json::from_str::<Value>(&example("abilities.json")).unwrap()
    );
}

#[tokio::test]
async fn a_find_sends_the_subjects_and_the_picture_and_reads_the_masks() {
    let (server, service) = serving("POST", "/v1/masks/find", answer("find_answer.json")).await;
    let request: FindRequest = serde_json::from_str(&example("find_request.json")).unwrap();
    let objects = service.find(b"\x89PNG\r\n\x1a\nPICTURE", &request.subjects).await.unwrap();
    assert_eq!(
        objects.iter().map(|o| (o.object, o.seen.is_some())).collect::<Vec<_>>(),
        [(1, true), (2, true), (3, false)]
    );
    let body = sent(&server).await;
    assert!(body.contains("name=\"request\"") && body.contains("\"text\":\"the dog\""), "{body}");
    assert!(body.contains("name=\"frame\"") && body.contains("image/png") && body.contains("PICTURE"), "{body}");
}

#[tokio::test]
async fn an_answer_that_is_not_about_the_subjects_asked_is_refused() {
    let (_server, service) = serving("POST", "/v1/masks/find", answer("find_answer.json")).await;
    let request: FindRequest = serde_json::from_str(&example("find_request.json")).unwrap();
    let refused = service.find(b"x", &request.subjects[..2]).await.unwrap_err();
    assert!(matches!(refused, MaskError::BadAnswer(_)), "{refused}");
}

#[tokio::test]
async fn a_follow_sends_the_video_and_answers_its_frames_in_order() {
    let response = ResponseTemplate::new(200).set_body_raw(example("follow_answer.ndjson"), "application/x-ndjson");
    let (server, service) = serving("POST", "/v1/masks/follow", response).await;
    let (_dir, file) = video();
    let FollowRequest { range, subjects } = asked();
    let frames: Vec<_> = service.follow(&file, range, &subjects).await.unwrap().collect().await;
    let times: Vec<u64> = frames.into_iter().map(|f| f.unwrap().time_us).collect();
    assert_eq!(times, [1_000_000, 1_033_367, 1_100_100, 1_133_467]);
    let body = sent(&server).await;
    assert!(body.contains("\"start_us\":1000000") && body.contains("\"quality\":\"better\""), "{body}");
    assert!(body.contains("name=\"file\"") && body.contains("the whole video"), "{body}");
    assert!(!body.contains("smiths"), "the file's name stays here: {body}");
}

#[tokio::test]
async fn a_cut_short_or_broken_stream_ends_in_an_error_and_is_never_taken_for_the_whole() {
    let cut = follow_answered(example("follow_cut_short.ndjson")).await;
    assert_eq!(cut.len(), 3);
    assert!(
        matches!(&cut[2], Err(MaskError::CutShort { at_us: 1_100_100, reason }) if reason.contains("read further")),
        "{:?}",
        cut[2]
    );
    let whole = example("follow_answer.ndjson");
    let lines: Vec<&str> = whole.lines().collect();
    for (what, answer) in [
        ("no end", lines[..4].join("\n")),
        ("half a line", whole[..whole.len() / 2].to_owned()),
        ("a count that is wrong", whole.replace("\"frames\":4", "\"frames\":5")),
        ("frames out of order", format!("{}\n{}\n{}\n", lines[1], lines[0], lines[4].replace('4', "2"))),
        ("another object", whole.replace("\"object\":1", "\"object\":2")),
        ("another size", whole.replacen("\"height\":4,\"width\":8", "\"height\":8,\"width\":4", 2)),
        ("not the contract", "{\"type\":\"progress\"}\n".to_owned()),
    ] {
        let frames = follow_answered(answer).await;
        let last = frames.last().unwrap();
        assert!(matches!(last, Err(MaskError::BadAnswer(_))), "{what}: {last:?}");
        assert_eq!(frames.iter().filter(|f| f.is_err()).count(), 1, "{what} ends at its error");
    }
}

#[tokio::test]
async fn a_busy_or_unwilling_service_says_so() {
    let busy = ResponseTemplate::new(429)
        .insert_header("Retry-After", "20")
        .set_body_raw(example("busy.json"), "application/json");
    let (_server, service) = serving("POST", "/v1/masks/follow", busy).await;
    let (_dir, file) = video();
    let FollowRequest { range, subjects } = asked();
    let refused = service.follow(&file, range, &subjects).await.err().unwrap();
    assert!(matches!(refused, MaskError::Busy { retry_after_s: 20 }), "{refused}");

    for (status, code, expected) in [
        (400, "bad_request", "bad_request"),
        (409, "not_able", "masks_unavailable"),
        (500, "internal", "masks_bad_answer"),
    ] {
        let body = format!("{{\"error\":{{\"code\":\"{code}\",\"message\":\"No\\u001b[31m words.\"}}}}");
        let (_server, service) =
            serving("GET", "/v1/masks", ResponseTemplate::new(status).set_body_raw(body, "application/json")).await;
        let refused = service.abilities().await.unwrap_err();
        assert_eq!(refused.status_and_code().1, expected, "{refused}");
        assert!(refused.to_string().contains("No [31m words."), "{refused}");
    }
    let nobody = MaskService::new("http://127.0.0.1:1").unwrap();
    assert!(matches!(nobody.abilities().await.unwrap_err(), MaskError::Transport(_)));
    assert!(matches!(MaskService::new("file:///etc"), Err(MaskError::NotConfigured)));
}

/// A service that answers one frame and then nothing more, and says when the connection is closed.
async fn stalling() -> (String, tokio::sync::oneshot::Receiver<()>) {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    let (closed, seen) = tokio::sync::oneshot::channel();
    tokio::spawn(async move {
        let (mut socket, _) = listener.accept().await.unwrap();
        let line = format!("{}\n", example("follow_answer.ndjson").lines().next().unwrap());
        let head = "HTTP/1.1 200 OK\r\ntransfer-encoding: chunked\r\n\r\n";
        let chunk = format!("{head}{:x}\r\n{line}\r\n", line.len());
        let mut read = vec![0; 1024];
        // The request ends with its closing boundary.
        let mut request = Vec::new();
        while !String::from_utf8_lossy(&request).contains("the whole video") {
            let n = socket.read(&mut read).await.unwrap();
            request.extend_from_slice(&read[..n]);
        }
        socket.write_all(chunk.as_bytes()).await.unwrap();
        while socket.read(&mut read).await.is_ok_and(|n| n > 0) {}
        closed.send(()).ok();
    });
    (url, seen)
}

#[tokio::test]
async fn dropping_a_follow_closes_the_connection_and_a_quiet_one_is_given_up() {
    let (_dir, file) = video();
    let FollowRequest { range, subjects } = asked();
    let (url, closed) = stalling().await;
    let service = MaskService::new(&url).unwrap();
    let mut frames = service.follow(&file, range, &subjects).await.unwrap();
    assert!(frames.next().await.unwrap().is_ok());
    drop(frames);
    tokio::time::timeout(Duration::from_secs(1), closed).await.expect("the connection stayed open").unwrap();

    let (url, _closed) = stalling().await;
    let mut service = MaskService::new(&url).unwrap();
    service.idle = Duration::from_millis(200);
    let frames: Vec<_> = service.follow(&file, range, &subjects).await.unwrap().collect().await;
    assert!(matches!(frames.last(), Some(Err(MaskError::Transport(_)))), "{frames:?}");
}
