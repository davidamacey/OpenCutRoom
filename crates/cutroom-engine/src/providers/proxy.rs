//! The modalities proxy: a loopback address the assistant host reaches the local model through, offered to it as LM
//! Studio. It forwards every request to [`Providers::local_model`] as it is set now, and adds `input_modalities` to
//! each model of `GET /v1/models` that lists none, so a vLLM model that takes pictures is offered the picture tools
//! (the owner's web host did the same: Scarlet `feat/web-host`, `webhost/serve.mjs`, `SCARLET_LOCAL_INPUTS`).

use axum::Router;
use axum::body::Body;
use axum::extract::{Request, State};
use axum::http::{Method, StatusCode, header};
use axum::response::{IntoResponse, Response};
use cutroom_core::net::Clients;
use serde_json::Value;

use super::{LocalModelTarget, ModelInput, Providers};
use crate::forward;

/// Largest model list read to rewrite.
const LIST_MAX: usize = 4 * 1024 * 1024;

#[derive(Clone)]
struct Proxy {
    providers: Providers,
    http: Clients,
}

/// The proxy's routes; serve them on a loopback listener and give its address as `ProvidersOptions::local_proxy`.
/// `http` should bound silence, not length (a model's answer streams for minutes).
pub fn model_proxy(providers: Providers, http: Clients) -> Router {
    Router::new().fallback(forward_request).with_state(Proxy { providers, http })
}

fn inputs(target: &LocalModelTarget) -> Value {
    Value::from(
        target
            .inputs
            .iter()
            .map(|i| match i {
                ModelInput::Text => "text",
                ModelInput::Image => "image",
            })
            .collect::<Vec<_>>(),
    )
}

/// The model list with `input_modalities` filled in where the server left it out.
fn with_inputs(mut list: Value, target: &LocalModelTarget) -> Value {
    if let Some(models) = list.get_mut("data").and_then(Value::as_array_mut) {
        for model in models.iter_mut().filter_map(Value::as_object_mut) {
            model.entry("input_modalities").or_insert_with(|| inputs(target));
        }
    }
    list
}

async fn forward_request(State(proxy): State<Proxy>, request: Request) -> Response {
    let Some(target) = proxy.providers.local_model() else {
        return (StatusCode::SERVICE_UNAVAILABLE, "No local model is set up.").into_response();
    };
    let path = request.uri().path_and_query().map_or("/", |p| p.as_str()).to_owned();
    let list = request.method() == Method::GET && request.uri().path() == "/v1/models";
    let (parts, body) = request.into_parts();
    let headers = forward::request_headers(&parts.headers, &[]);
    let url = format!("{}{path}", target.url.trim_end_matches('/'));
    let reply = match forward::send(proxy.http.to(&target.url), parts.method, &url, headers, body).await {
        Ok(reply) => reply,
        Err(error) => {
            tracing::warn!(%error, "the local model did not answer");
            return StatusCode::BAD_GATEWAY.into_response();
        }
    };
    if !list || reply.status() != StatusCode::OK {
        return forward::response(reply);
    }
    // Bounded while it is read: a list past the limit is dropped, however long it goes on.
    let Ok(bytes) = axum::body::to_bytes(Body::from_stream(reply.bytes_stream()), LIST_MAX).await else {
        return StatusCode::BAD_GATEWAY.into_response();
    };
    match serde_json::from_slice::<Value>(&bytes) {
        Ok(models) => {
            ([(header::CONTENT_TYPE, "application/json")], Body::from(with_inputs(models, &target).to_string()))
                .into_response()
        }
        Err(_) => ([(header::CONTENT_TYPE, "application/json")], Body::from(bytes)).into_response(),
    }
}

#[cfg(test)]
mod tests {
    use futures_util::StreamExt;
    use serde_json::json;

    use super::super::{Mode, ProvidersOptions, Seed};
    use super::*;

    async fn serve(app: Router) -> String {
        let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
        let address = format!("http://{}", listener.local_addr().unwrap());
        tokio::spawn(async move { axum::serve(listener, app).await });
        address
    }

    #[tokio::test]
    async fn a_model_list_past_the_limit_is_refused_before_it_ends() {
        // A list that passes the limit and then never ends.
        let model = Router::new().fallback(|| async {
            let head = futures_util::stream::iter([Ok::<_, std::io::Error>(vec![b' '; LIST_MAX + 1])]);
            Body::from_stream(head.chain(futures_util::stream::pending()))
        });
        let dir = tempfile::tempdir().unwrap();
        let providers = Providers::open(ProvidersOptions {
            dir: dir.path().join("ai"),
            agent_json: dir.path().join("agent.json"),
            claude_program: dir.path().join("claude"),
            mode: Mode::Web,
            seed: Seed { local_url: Some(serve(model).await), local_inputs: vec!["text".into()], anthropic_key: None },
            local_proxy: None,
            search_path: Some(dir.path().as_os_str().to_owned()),
            home: None,
        })
        .await
        .unwrap();
        let http = Clients::build(|builder| builder).unwrap();
        let proxy = serve(model_proxy(providers, http.clone())).await;
        let asked =
            http.direct().get(format!("{proxy}/v1/models")).timeout(std::time::Duration::from_secs(20)).send().await;
        assert_eq!(asked.expect("an answer before the list ends").status(), StatusCode::BAD_GATEWAY);
    }

    #[test]
    fn models_without_inputs_get_the_configured_ones() {
        let target =
            LocalModelTarget { url: "http://gpu:8000".into(), inputs: vec![ModelInput::Text, ModelInput::Image] };
        let list = json!({"data": [{"id": "glimmer"}, {"id": "own", "input_modalities": ["text"]}]});
        let out = with_inputs(list, &target);
        assert_eq!(out["data"][0]["input_modalities"], json!(["text", "image"]));
        assert_eq!(out["data"][1]["input_modalities"], json!(["text"]));
        assert_eq!(with_inputs(json!({"error": "x"}), &target), json!({"error": "x"}));
    }
}
