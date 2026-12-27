//! The Hearth client uses a proxy named in the environment for a gateway on the internet, and never for one at home, so
//! the key of a home gateway never passes it (`docs/design/06_next_steps.md` §2).

use std::process::Command;

use cutroom_gen::hearth::{HearthConfig, HearthProvider};
use cutroom_gen::provider::GenerationProvider;

/// Set in the second run of this test, which has the proxy variables.
const CHILD: &str = "CUTROOM_TEST_BEHIND_A_PROXY";

/// A gateway (or a proxy that answers as one); answers its address.
#[expect(clippy::unwrap_used, reason = "a test fixture")]
async fn gateway() -> String {
    let app = axum::Router::new().fallback(|| async { axum::Json(serde_json::json!({"models": []})) });
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(listener, app).await });
    url
}

/// The environment of a running test cannot be changed safely, so the test starts itself again with a proxy named.
#[tokio::test]
async fn the_hearth_client_uses_a_proxy_for_the_internet_only() {
    if let Some(proxied) = std::env::var_os(CHILD) {
        let url = if proxied == "home" { gateway().await } else { "http://hearth.example".to_owned() };
        let hearth = HearthProvider::new(HearthConfig::new(url, "secret-key")).unwrap();
        hearth.catalog().await.expect("the call is answered");
        return;
    }
    // At home the proxy is dead, so only a direct call is answered. On the internet only the proxy answers.
    for (place, proxy) in [("home", "http://127.0.0.1:1".to_owned()), ("internet", gateway().await)] {
        let status = tokio::task::spawn_blocking(move || {
            Command::new(std::env::current_exe().unwrap())
                .args(["--exact", "the_hearth_client_uses_a_proxy_for_the_internet_only", "--nocapture"])
                .envs([(CHILD, place), ("HTTP_PROXY", proxy.as_str()), ("http_proxy", proxy.as_str())])
                .env_remove("NO_PROXY")
                .env_remove("no_proxy")
                .status()
                .unwrap()
        })
        .await
        .unwrap();
        assert!(status.success(), "{place}");
    }
}
