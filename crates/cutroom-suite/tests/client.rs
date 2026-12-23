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
