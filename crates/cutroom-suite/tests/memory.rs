//! A memory from a sentence (`cutroom_suite::memory_job`) against a fake library.

use std::sync::Mutex;
use std::time::Duration;

use cutroom_core::Secret;
use cutroom_suite::memory_job::{MemoryContext, MemoryDraft, MemoryLength, MemoryRequest, draft_memory};
use cutroom_suite::op::write::WriteClient;
use cutroom_suite::{OpClient, SuiteError};
use serde_json::{Value, json};
use tokio_util::sync::CancellationToken;
use wiremock::matchers::{header, method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

#[cfg(test)]
mod common;

use common::{KEY, LIBRARY, client, get, ok};

const WRITE_KEY: &str = "op_write_key";

#[cfg(test)]
fn writer(server: &MockServer) -> WriteClient {
    WriteClient::new(Some(&server.uri()), Some(&Secret::new(WRITE_KEY))).unwrap()
}

#[cfg(test)]
fn request() -> MemoryRequest {
    MemoryRequest {
        op_project: "family".into(),
        prompt: "the beach\n  in summer".into(),
        length: MemoryLength::Short,
        request_id: "press-0001".into(),
    }
    .checked()
    .unwrap()
}

fn job(status: &str, result: &Value) -> ResponseTemplate {
    ok(json!({ "id": "j1", "status": status, "result": result, "error_message": null }))
}

#[cfg(test)]
async fn follow(server: &MockServer, id: &str, answer: ResponseTemplate) {
    Mock::given(method("GET"))
        .and(path(format!("/curation/projects/family/jobs/{id}")))
        .and(header("authorization", format!("Bearer {KEY}")))
        .respond_with(answer)
        .mount(server)
        .await;
}

#[cfg(test)]
/// The library takes the words once, with the write key, and answers with `id`.
async fn takes_the_words(server: &MockServer, id: &str, times: u64) {
    Mock::given(method("POST"))
        .and(path(format!("{LIBRARY}/memories/from_prompt")))
        .and(header("authorization", format!("Bearer {WRITE_KEY}")))
        .respond_with(ok(json!({ "id": id, "kind": "library_memory_from_prompt" })))
        .expect(times)
        .mount(server)
        .await;
}

#[cfg(test)]
async fn draft(
    server: &MockServer,
    following: Option<&str>,
    cancel: &CancellationToken,
    seen: &Mutex<Vec<MemoryDraft>>,
) -> Result<MemoryDraft, SuiteError> {
    let (reader, writer): (OpClient, _) = (client(server), writer(server));
    let report = |draft: &MemoryDraft| {
        seen.lock().unwrap().push(draft.clone());
    };
    let ctx =
        MemoryContext { reader: &reader, writer: &writer, poll: Duration::from_millis(10), cancel, report: &report };
    let request = request();
    let asked = draft_memory(ctx, &request, following);
    tokio::time::timeout(Duration::from_secs(20), asked).await.expect("the draft did not end")
}

#[test]
fn there_is_no_writing_without_the_write_key() {
    let key = Secret::new(WRITE_KEY);
    assert!(matches!(WriteClient::new(None, Some(&key)), Err(SuiteError::NotConfigured)));
    assert!(matches!(WriteClient::new(Some("http://op:1"), None), Err(SuiteError::NoWriteKey)));
    assert!(matches!(WriteClient::new(Some("http://op:1"), Some(&Secret::new(""))), Err(SuiteError::NoWriteKey)));
    let shown = format!("{:?}", WriteClient::new(Some("http://op:1"), Some(&key)).unwrap());
    assert!(!shown.contains(WRITE_KEY), "{shown}");
}

#[test]
fn a_sentence_is_one_line_and_bounded() {
    assert_eq!(request().prompt, "the beach in summer");
    let with = |change: fn(&mut MemoryRequest)| {
        let mut request = request();
        change(&mut request);
        request.checked()
    };
    assert!(with(|r| r.prompt = "  \n ".into()).is_err());
    assert!(with(|r| r.prompt = "x".repeat(501)).is_err());
    assert!(with(|r| r.op_project = "../x".into()).is_err());
    assert!(with(|r| r.request_id = "short".into()).is_err());
    assert!(with(|r| r.request_id = "x".repeat(65)).is_err());
}

#[tokio::test]
async fn the_words_are_sent_once_and_the_job_followed_to_the_memory() {
    let server = MockServer::start().await;
    takes_the_words(&server, "j1", 1).await;
    Mock::given(method("GET"))
        .and(path("/curation/projects/family/jobs/j1"))
        .respond_with(job("running", &Value::Null))
        .up_to_n_times(2)
        .mount(&server)
        .await;
    let made = json!({ "created": 1, "memory_id": "m7", "title": "The beach\u{1b}\nin summer", "photos": 12 });
    follow(&server, "j1", job("completed", &made)).await;
    let seen = Mutex::default();
    let draft = draft(&server, None, &CancellationToken::new(), &seen).await.unwrap();
    assert_eq!(draft.memory_id.as_deref(), Some("m7"));
    assert_eq!(draft.title.as_deref(), Some("The beach in summer"));
    assert_eq!(draft.photos, Some(12));
    assert_eq!(draft.note, None);
    assert_eq!(seen.lock().unwrap()[0].op_job_id.as_deref(), Some("j1"), "told as soon as it was sent");
    let sent = server.received_requests().await.unwrap();
    let body: Value = sent[0].body_json().unwrap();
    assert_eq!(body, json!({ "prompt": "the beach in summer", "length": "short" }), "nothing else goes along");
}

#[tokio::test]
async fn a_retry_follows_the_earlier_job_instead_of_sending_again() {
    let server = MockServer::start().await;
    takes_the_words(&server, "j2", 0).await;
    follow(&server, "j1", job("completed", &json!({ "created": 1, "memory_id": "m7" }))).await;
    let draft = draft(&server, Some("j1"), &CancellationToken::new(), &Mutex::default()).await.unwrap();
    assert_eq!(draft.memory_id.as_deref(), Some("m7"));
}

#[tokio::test]
async fn a_retry_of_a_job_the_library_lost_or_failed_sends_the_words_again() {
    let gone = ResponseTemplate::new(404).set_body_json(json!({ "detail": { "error": "job_not_found" } }));
    for earlier in [job("failed", &Value::Null), gone] {
        let server = MockServer::start().await;
        takes_the_words(&server, "j2", 1).await;
        follow(&server, "j1", earlier).await;
        let made = job("completed", &json!({ "created": 1, "memory_id": "m8" }));
        get(&server, "/curation/projects/family/jobs/j2", made).await;
        let draft = draft(&server, Some("j1"), &CancellationToken::new(), &Mutex::default()).await.unwrap();
        assert_eq!(draft.memory_id.as_deref(), Some("m8"));
    }
}

#[tokio::test]
async fn no_memory_says_why() {
    for (skipped, said) in [("too_few_photos", "too few"), ("memories_disabled", "switched off")] {
        let server = MockServer::start().await;
        takes_the_words(&server, "j1", 1).await;
        follow(&server, "j1", job("completed", &json!({ "created": 0, "skipped": skipped }))).await;
        let failed = draft(&server, None, &CancellationToken::new(), &Mutex::default()).await.unwrap_err();
        assert!(failed.to_string().contains(said), "{failed}");
    }
}

#[tokio::test]
async fn cancel_ends_the_wait_and_says_the_words_were_sent() {
    let server = MockServer::start().await;
    takes_the_words(&server, "j1", 1).await;
    follow(&server, "j1", job("running", &Value::Null)).await;
    let cancel = CancellationToken::new();
    let seen = Mutex::default();
    let stop = async {
        tokio::time::sleep(Duration::from_millis(100)).await;
        cancel.cancel();
    };
    let (failed, ()) = tokio::join!(draft(&server, None, &cancel, &seen), stop);
    assert!(matches!(failed, Err(SuiteError::Cancelled)), "{failed:?}");
    let last = seen.lock().unwrap().last().cloned().unwrap();
    assert_eq!(last.op_job_id.as_deref(), Some("j1"));
    assert!(last.note.unwrap().contains("sent"), "says what left");
}
