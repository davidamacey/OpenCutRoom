//! The clients that send a key go straight to the configured address: a proxy named in the environment never sees it.

use std::process::Command;

use cutroom_suite::cues::TranscribeBackend;
use cutroom_suite::{OpClient, OpConfig};
use wiremock::matchers::method;
use wiremock::{Mock, MockServer, ResponseTemplate};

/// Set in the second run of this test, which has the proxy variables.
const CHILD: &str = "CUTROOM_TEST_BEHIND_A_PROXY";

/// The environment of a running test cannot be changed safely, so the test starts itself again with a proxy named.
#[tokio::test]
async fn keyed_clients_do_not_use_a_proxy_from_the_environment() {
    if std::env::var_os(CHILD).is_none() {
        let proxy = "http://127.0.0.1:1";
        let status = Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "keyed_clients_do_not_use_a_proxy_from_the_environment", "--nocapture"])
            .envs([(CHILD, "1"), ("HTTP_PROXY", proxy), ("http_proxy", proxy), ("ALL_PROXY", proxy)])
            .env_remove("NO_PROXY")
            .env_remove("no_proxy")
            .status()
            .unwrap();
        assert!(status.success(), "a request went to the proxy");
        return;
    }
    let server = MockServer::start().await;
    Mock::given(method("GET")).respond_with(ResponseTemplate::new(404)).mount(&server).await;
    let key = Some("op_key".to_owned());
    let op = OpClient::new(&OpConfig { base_url: server.uri(), api_key: key }).unwrap();
    let _ = op.get_json::<serde_json::Value>("/curation/projects", &[]).await;
    let cues = TranscribeBackend::new(&server.uri(), "otst_token").unwrap();
    let _ = cues.read(uuid::Uuid::nil()).await;
    assert_eq!(server.received_requests().await.unwrap().len(), 2, "both calls reach the server itself");
}
