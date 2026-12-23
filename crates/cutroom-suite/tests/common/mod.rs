//! A fake `OpenProcessor`: wiremock answering with JSON shaped as the suite contract §1 gives it.

use cutroom_suite::{OpClient, OpConfig};
use serde_json::Value;
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

pub const KEY: &str = "op_test1234_key";
pub const LIBRARY: &str = "/curation/projects/family/library";

pub fn client(server: &MockServer) -> OpClient {
    OpClient::new(&OpConfig { base_url: server.uri(), api_key: Some(KEY.to_owned()) }).unwrap()
}

pub async fn get(server: &MockServer, at: &str, answer: ResponseTemplate) {
    Mock::given(method("GET")).and(path(at)).respond_with(answer).mount(server).await;
}

pub fn ok(body: Value) -> ResponseTemplate {
    ResponseTemplate::new(200).set_body_json(body)
}
