//! The Hearth client sends the key straight to the configured address: a proxy named in the environment never sees it.

use std::process::Command;

use cutroom_gen::hearth::{HearthConfig, HearthProvider};
use cutroom_gen::provider::GenerationProvider;

/// Set in the second run of this test, which has the proxy variables.
const CHILD: &str = "CUTROOM_TEST_BEHIND_A_PROXY";

/// The environment of a running test cannot be changed safely, so the test starts itself again with a proxy named.
#[tokio::test]
async fn the_hearth_client_does_not_use_a_proxy_from_the_environment() {
    if std::env::var_os(CHILD).is_none() {
        let proxy = "http://127.0.0.1:1";
        let status = Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "the_hearth_client_does_not_use_a_proxy_from_the_environment", "--nocapture"])
            .envs([(CHILD, "1"), ("HTTP_PROXY", proxy), ("http_proxy", proxy), ("ALL_PROXY", proxy)])
            .env_remove("NO_PROXY")
            .env_remove("no_proxy")
            .status()
            .unwrap();
        assert!(status.success(), "a request went to the proxy");
        return;
    }
    let app = axum::Router::new().fallback(|| async { r#"{"models":[]}"# });
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(listener, app).await });
    let hearth = HearthProvider::new(HearthConfig::new(url, "secret-key")).unwrap();
    hearth.catalog().await.expect("the call reaches the server itself");
}
