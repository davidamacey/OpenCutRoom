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
use serde_json::{Value, json};

use super::{LocalModelTarget, Providers};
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

/// The model list with `input_modalities` as the owner set them for a model, else as the server lists them, else the
/// server-wide ones.
fn with_inputs(mut list: Value, target: &LocalModelTarget) -> Value {
    if let Some(models) = list.get_mut("data").and_then(Value::as_array_mut) {
        for model in models.iter_mut().filter_map(Value::as_object_mut) {
            let id = model.get("id").and_then(Value::as_str);
            match id.and_then(|id| target.models.get(id)).and_then(|own| own.inputs.as_ref()) {
                Some(own) => {
                    model.insert("input_modalities".into(), json!(own));
                }
                None => {
                    model.entry("input_modalities").or_insert_with(|| json!(target.inputs));
                }
            }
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
    use super::super::{Mode, ModelInput, ProvidersOptions, Seed};
    use super::*;
    use futures_util::StreamExt;

    async fn serve(app: Router) -> String {
        let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
        let address = format!("http://{}", listener.local_addr().unwrap());
        tokio::spawn(async move { axum::serve(listener, app).await });
        address
    }

    /// A proxy in front of `model`, with `patch` saved for the local model.
    async fn proxied(dir: &std::path::Path, model: Router, patch: Value) -> (String, Clients) {
        let providers = Providers::open(ProvidersOptions {
            dir: dir.join("ai"),
            agent_json: dir.join("agent.json"),
            claude_program: dir.join("claude"),
            mode: Mode::Web,
            seed: Seed { local_url: Some(serve(model).await), local_inputs: vec!["text".into()], anthropic_key: None },
            local_proxy: None,
            search_path: Some(dir.as_os_str().to_owned()),
            home: None,
        })
        .await
        .unwrap();
        providers.update(serde_json::from_value(patch).unwrap()).await.unwrap();
        let http = Clients::build(|builder| builder).unwrap();
        (serve(model_proxy(providers, http.clone())).await, http)
    }

    #[tokio::test]
    async fn a_models_own_inputs_win_over_the_list_and_the_servers() {
        let model = Router::new().fallback(|| async {
            r#"{"data":[{"id":"plain"},{"id":"eyes"},{"id":"own","input_modalities":["text","image"]}]}"#
        });
        let dir = tempfile::tempdir().unwrap();
        let patch = json!({"local": {"models": {"eyes": {"inputs": ["image"]}, "own": {"inputs": ["text"]}}}});
        let (proxy, http) = proxied(dir.path(), model, patch).await;
        let list: Value = http.direct().get(format!("{proxy}/v1/models")).send().await.unwrap().json().await.unwrap();
        let inputs: Vec<&Value> = (0..3).map(|i| &list["data"][i]["input_modalities"]).collect();
        assert_eq!(inputs, [&json!(["text"]), &json!(["text", "image"]), &json!(["text"])]);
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
            LocalModelTarget { inputs: vec![ModelInput::Text, ModelInput::Image], ..LocalModelTarget::default() };
        let list = json!({"data": [{"id": "glimmer"}, {"id": "own", "input_modalities": ["text"]}]});
        let out = with_inputs(list, &target);
        assert_eq!(out["data"][0]["input_modalities"], json!(["text", "image"]));
        assert_eq!(out["data"][1]["input_modalities"], json!(["text"]));
        assert_eq!(with_inputs(json!({"error": "x"}), &target), json!({"error": "x"}));
    }
}
