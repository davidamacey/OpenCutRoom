//! What the `OpenProcessor` client sends and how it reads errors.

#[cfg(test)]
mod common;

use common::{LIBRARY, client, get, ok};
use cutroom_suite::SuiteError;
use cutroom_suite::op::Page;
use serde_json::json;
use wiremock::matchers::{header, method, path, query_param};
use wiremock::{Mock, MockServer, ResponseTemplate};

#[cfg(test)]
fn page(cursor: Option<&str>, limit: u32) -> Page {
    Page { cursor: cursor.map(str::to_owned), limit }
}

#[tokio::test]
async fn lists_send_the_key_the_cursor_and_a_bounded_limit() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path(format!("{LIBRARY}/albums")))
        .and(header("Authorization", format!("Bearer {}", common::KEY).as_str()))
        .and(query_param("cursor", "c&1=2"))
        .and(query_param("limit", "500"))
        .and(query_param("q", "beach day"))
        .respond_with(ok(json!({"albums": [], "next_cursor": "c2"})))
        .expect(1)
        .mount(&server)
        .await;
    let answer = client(&server).albums("family", "beach day", &page(Some("c&1=2"), 9999)).await.unwrap();
    assert_eq!(answer.next_cursor.as_deref(), Some("c2"));
}

#[tokio::test]
async fn memories_are_read_without_marking_them_seen() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path(format!("{LIBRARY}/memories")))
        .and(query_param("mark_seen", "false"))
        .respond_with(ok(json!({"memories": []})))
        .expect(1)
        .mount(&server)
        .await;
    client(&server).memories("family", &page(None, 50)).await.unwrap();
}

#[tokio::test]
async fn error_answers_keep_their_code_and_a_refused_key_is_not_a_401_here() {
    let server = MockServer::start().await;
    let refused = json!({"detail": {"error": "scope_missing", "message": "The key lacks library.read."}});
    get(&server, &format!("{LIBRARY}/videos"), ResponseTemplate::new(403).set_body_json(refused)).await;
    let error = client(&server).videos("family", &page(None, 50)).await.unwrap_err();
    assert!(error.ends_a_pull());
    let (status, code) = error.status_and_code();
    assert_eq!((status.as_u16(), code), (502, "scope_missing"));

    let text = ResponseTemplate::new(422).set_body_json(json!({"detail": [{"msg": "bad limit"}]}));
    get(&server, &format!("{LIBRARY}/people"), text).await;
    let error = client(&server).people("family", &page(None, 50)).await.unwrap_err();
    assert!(error.to_string().contains("bad limit"), "{error}");
}

#[tokio::test]
async fn a_busy_server_is_asked_once_more() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .respond_with(ResponseTemplate::new(503).insert_header("Retry-After", "0"))
        .up_to_n_times(1)
        .with_priority(1)
        .mount(&server)
        .await;
    get(&server, &format!("{LIBRARY}/videos"), ok(json!({"videos": []}))).await;
    client(&server).videos("family", &page(None, 50)).await.unwrap();
}

#[tokio::test]
async fn an_id_that_would_change_the_path_is_never_sent() {
    let server = MockServer::start().await;
    let error = client(&server).detail("family", "../../account").await.unwrap_err();
    assert!(matches!(error, SuiteError::BadRequest(_)));
    assert!(server.received_requests().await.unwrap().is_empty());
}

/// The answers of the released 0.7.0 (its contract's own examples, shortened) and of 0.8.0, which adds fields.
#[tokio::test]
async fn both_releases_of_the_librarys_analysis_are_read() {
    let old = json!({"image_id": "v", "file_name": "drone.mp4", "duration_s": 245.3,
        "analysis": {"state": "done", "words": "Analyzed.", "progress": 1.0, "windows_done": 5, "windows_total": 5},
        "captions": [{"caption_id": "4b8f3a1e-2c5d-4e6f-9a7b-1d0c3e5f7a92", "cue_count": 2, "label": "English",
            "language": "en", "source": "speech", "source_words": "Speech", "speakers": [], "url": "/x.vtt"}],
        "highlight": {"end_s": 79.0, "reasons": ["A face in view", "Sharp pictures"], "score": 0.82, "start_s": 71.0,
            "words": "The best 8 seconds, from 1:11."},
        "objects": [{"class_name": "dog", "spans": [{"end_s": 20.0, "start_s": 12.0, "words": "0:12 to 0:20"}],
            "words": "A dog, seen 3 times."}],
        "transcript": {"state": "waiting", "words": "Waiting to be transcribed."},
        "trim": {"end_s": 18.5, "revision": 2, "start_s": 3.0, "words": "Keeps 0:03 to 0:18."}});
    let mut new = old.clone();
    new["analysed_with"] = json!({"detector": "yolo26_small_trt", "sample_every_s": 2.0, "stages": ["Objects"]});
    let bare = json!({"image_id": "v", "file_name": "drone.mp4", "analysis": null, "highlight": null, "trim": null});
    for (answer, best) in [(old, Some(0.82)), (new, Some(0.82)), (bare, None)] {
        let server = MockServer::start().await;
        get(&server, &format!("{LIBRARY}/videos/v"), ok(answer)).await;
        let video = client(&server).video("family", "v").await.unwrap();
        assert_eq!(video.highlight.map(|h| h.score), best);
        assert_eq!(video.objects.len(), usize::from(best.is_some()));
    }
}

#[tokio::test]
async fn faces_are_read_to_the_last_page() {
    let server = MockServer::start().await;
    let at = format!("{LIBRARY}/videos/v/face_tracks");
    let track = |state: &str| json!({"end_s": 20.0, "exemplar_face_id": "f", "person_id": "p", "start_s": 12.0, "state": state, "track_no": 3});
    Mock::given(method("GET"))
        .and(path(&at))
        .and(query_param("cursor", "c2"))
        .respond_with(ok(json!({"image_id": "v", "note": "", "tracks": [track("confirmed")], "next_cursor": null})))
        .with_priority(1)
        .mount(&server)
        .await;
    get(&server, &at, ok(json!({"image_id": "v", "tracks": [track("assigned")], "next_cursor": "c2"}))).await;
    let tracks = client(&server).face_tracks("family", "v").await.unwrap();
    assert_eq!(tracks.iter().filter_map(|t| t.state.as_deref()).collect::<Vec<_>>(), ["assigned", "confirmed"]);
}

#[tokio::test]
async fn a_library_with_faces_turned_off_names_nobody() {
    let server = MockServer::start().await;
    let off = ResponseTemplate::new(409).set_body_json(json!({"detail": {"error": "faces_off", "message": "Off."}}));
    get(&server, &format!("{LIBRARY}/people"), off).await;
    assert!(client(&server).visible_people("family").await.unwrap().is_empty());
}
