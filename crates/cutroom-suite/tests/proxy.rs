//! The clients that send a key use a proxy named in the environment for an address on the internet, and never for one
//! at home (`docs/design/06_next_steps.md` §2).

use std::process::Command;

use cutroom_suite::cues::TranscribeBackend;
use cutroom_suite::{OpClient, OpConfig, ingest};
use wiremock::matchers::method;
use wiremock::{Mock, MockServer, ResponseTemplate};

/// Set in the second run of this test, which has the proxy variables.
const CHILD: &str = "CUTROOM_TEST_BEHIND_A_PROXY";

/// A server that refuses whatever it is asked: the recorded requests are what counts.
async fn server() -> MockServer {
    let server = MockServer::start().await;
    for verb in ["GET", "POST"] {
        Mock::given(method(verb)).respond_with(ResponseTemplate::new(404)).mount(&server).await;
    }
    server
}

/// One call of each client to `address`.
#[expect(clippy::unwrap_used, reason = "a test fixture")]
async fn call_all(address: &str) {
    let key = Some("op_key".to_owned());
    let op = OpClient::new(&OpConfig { base_url: address.to_owned(), api_key: key }).unwrap();
    let _ = op.get_json::<serde_json::Value>("/curation/projects", &[]).await;
    let cues = TranscribeBackend::new(address, "otst_token").unwrap();
    let _ = cues.read(uuid::Uuid::nil()).await;
    let _ = ingest::ingest_folder(address, "op_key", "family", "/films", "a-key-long-enough").await;
}

/// The environment of a running test cannot be changed safely, so the test starts itself again with a proxy named.
#[tokio::test]
async fn keyed_clients_use_a_proxy_for_the_internet_only() {
    if std::env::var_os(CHILD).is_none() {
        let proxy = server().await;
        let uri = proxy.uri();
        let status = tokio::task::spawn_blocking(move || {
            Command::new(std::env::current_exe().unwrap())
                .args(["--exact", "keyed_clients_use_a_proxy_for_the_internet_only", "--nocapture"])
                .envs([(CHILD, "1"), ("HTTP_PROXY", uri.as_str()), ("http_proxy", uri.as_str())])
                .env_remove("NO_PROXY")
                .env_remove("no_proxy")
                .status()
                .unwrap()
        })
        .await
        .unwrap();
        assert!(status.success(), "a call to an address at home did not reach it");
        let seen = proxy.received_requests().await.unwrap();
        assert_eq!(seen.len(), 3, "only the calls to the internet go to the proxy: {seen:?}");
        return;
    }
    let home = server().await;
    call_all(&home.uri()).await;
    assert_eq!(home.received_requests().await.unwrap().len(), 3, "every call reaches the server itself");
    call_all("http://service.example").await;
}
