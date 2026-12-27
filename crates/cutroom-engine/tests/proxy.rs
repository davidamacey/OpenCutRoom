//! The provider test never sends a key for an address at home through a proxy named in the environment
//! (`docs/design/06_next_steps.md` §2).

use std::process::Command;

use cutroom_core::Secret;
use cutroom_engine::providers::{CheckRequest, Mode, ProviderId, Providers, ProvidersOptions, Seed};

/// Set in the second run of this test, which has the proxy variables.
const CHILD: &str = "CUTROOM_TEST_BEHIND_A_PROXY";

/// The environment of a running test cannot be changed safely, so the test starts itself again with a proxy named.
#[tokio::test]
async fn testing_a_provider_at_home_does_not_use_a_proxy() {
    if std::env::var_os(CHILD).is_none() {
        let proxy = "http://127.0.0.1:1";
        let status = Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "testing_a_provider_at_home_does_not_use_a_proxy", "--nocapture"])
            .envs([(CHILD, "1"), ("HTTP_PROXY", proxy), ("http_proxy", proxy), ("ALL_PROXY", proxy)])
            .env_remove("NO_PROXY")
            .env_remove("no_proxy")
            .status()
            .unwrap();
        assert!(status.success(), "the request went to the proxy");
        return;
    }
    let app = axum::Router::new().fallback(|| async { r#"{"data":[{"id":"m1"}]}"# });
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(listener, app).await });
    let dir = tempfile::tempdir().unwrap();
    let providers = Providers::open(ProvidersOptions {
        dir: dir.path().join("ai"),
        agent_json: dir.path().join("agent.json"),
        claude_program: dir.path().join("claude"),
        mode: Mode::Web,
        seed: Seed::default(),
        local_proxy: None,
        search_path: Some(dir.path().as_os_str().to_owned()),
        home: None,
    })
    .await
    .unwrap();
    let request = CheckRequest { provider: ProviderId::Custom, url: Some(url), key: Some(Secret::new("typed")) };
    let found = providers.check(request).await.unwrap();
    assert!(found.reachable, "{found:?}");
}
