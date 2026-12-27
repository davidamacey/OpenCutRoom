//! The test button: asks a provider for its models with the saved address and key, as Scarlet's host does
//! (`apps/agent/src/providers.ts`, `detect*`), so the settings page can say whether it answers, takes the key, and
//! what it offers. A key goes only in a header, only to its own provider, and redirects are never followed.
//!
//! - Anthropic: `GET /v1/models` with `x-api-key` and `anthropic-version`
//!   (platform.claude.com/docs/en/api/models/list).
//! - `OpenRouter`: `GET /api/v1/models?supported_parameters=tools` (public) and `GET /api/v1/key` with the key.
//! - Local model and custom endpoint: `GET {url}/v1/models` (custom with the key as a bearer token).
//! - Ollama: `GET {url}/api/tags`.

use std::time::Duration;

use cutroom_core::net::Clients;
use reqwest::StatusCode;
use serde_json::Value;

use super::config::{AiConfig, ModelInput, can_send_key};
use super::view::{ModelInfo, ProviderCheck, ProviderId};

/// Most models listed in one check.
pub const MAX_MODELS: usize = 500;
/// Largest answer read from a provider.
const MAX_BODY: usize = 8 * 1024 * 1024;
/// Deadline of one request (Scarlet's probe is 2.5 s; a gateway on the internet gets longer).
pub(crate) const PROBE_TIMEOUT: Duration = Duration::from_secs(8);
/// The Messages API version header (platform.claude.com/docs/en/api/versioning).
const ANTHROPIC_VERSION: &str = "2023-06-01";

/// Where the hosted providers are; tests point these at a fake server.
#[derive(Clone, Debug)]
pub(crate) struct Endpoints {
    pub(crate) anthropic: String,
    pub(crate) openrouter: String,
}

impl Default for Endpoints {
    fn default() -> Self {
        Self { anthropic: "https://api.anthropic.com".into(), openrouter: "https://openrouter.ai/api".into() }
    }
}

/// The clients for checks: a deadline on every request.
pub(crate) fn clients() -> Result<Clients, reqwest::Error> {
    Clients::build(|builder| builder.timeout(PROBE_TIMEOUT).connect_timeout(PROBE_TIMEOUT))
}

struct Reply {
    status: StatusCode,
    body: Value,
}

/// One request; `Err` carries a plain reason when there is no answer.
async fn get(request: reqwest::RequestBuilder) -> Result<Reply, String> {
    let mut response = request.send().await.map_err(|e| {
        if e.is_timeout() {
            "It did not answer in time.".to_owned()
        } else if e.is_connect() {
            "Nothing answers at that address.".to_owned()
        } else {
            "The request failed.".to_owned()
        }
    })?;
    let status = response.status();
    let mut bytes = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(|_| "The answer broke off.".to_owned())? {
        if bytes.len() + chunk.len() > MAX_BODY {
            return Err("The answer is too large.".into());
        }
        bytes.extend_from_slice(&chunk);
    }
    Ok(Reply { status, body: serde_json::from_slice(&bytes).unwrap_or(Value::Null) })
}

fn text(item: &Value, key: &str) -> Option<String> {
    item.get(key).and_then(Value::as_str).map(str::trim).filter(|s| !s.is_empty()).map(str::to_owned)
}

/// Inputs as a provider lists them (`input_modalities`, or `architecture.input_modalities` on `OpenRouter`).
fn listed_inputs(item: &Value) -> Vec<ModelInput> {
    let list = item
        .get("input_modalities")
        .or_else(|| item.get("architecture").and_then(|a| a.get("input_modalities")))
        .and_then(Value::as_array);
    let mut out = Vec::new();
    for kind in list.into_iter().flatten().filter_map(Value::as_str) {
        let input = match kind.trim().to_ascii_lowercase().as_str() {
            "text" => ModelInput::Text,
            "image" => ModelInput::Image,
            "audio" => ModelInput::Audio,
            _ => continue,
        };
        if !out.contains(&input) {
            out.push(input);
        }
    }
    out
}

/// The context a server gives the model: `max_model_len` of vLLM's model card
/// (`vllm/entrypoints/serve/engine/protocol.py`, `ModelCard`). Anything but a whole number above 0 is unknown.
fn listed_context(item: &Value) -> Option<u32> {
    let tokens = item.get("max_model_len").and_then(Value::as_u64)?;
    u32::try_from(tokens).ok().filter(|tokens| *tokens > 0)
}

/// The models in an Anthropic- or `OpenAI`-style list (`data[].id`, `display_name` or `name`), without embedding
/// models, at most [`MAX_MODELS`].
pub(crate) fn model_list(body: &Value) -> Vec<ModelInfo> {
    let items = body.get("data").and_then(Value::as_array).map(Vec::as_slice).unwrap_or_default();
    items
        .iter()
        .filter_map(|item| {
            let id = text(item, "id")?;
            if id.to_ascii_lowercase().contains("embed") {
                return None;
            }
            let label = text(item, "display_name").or_else(|| text(item, "name"));
            Some(ModelInfo { id, label, inputs: listed_inputs(item), context_tokens: listed_context(item) })
        })
        .take(MAX_MODELS)
        .collect()
}

/// Ollama's `api/tags` list (`models[].name`), at most [`MAX_MODELS`].
pub(crate) fn ollama_list(body: &Value) -> Vec<ModelInfo> {
    let items = body.get("models").and_then(Value::as_array).map(Vec::as_slice).unwrap_or_default();
    items
        .iter()
        .filter_map(|item| text(item, "name"))
        .filter(|name| !name.to_ascii_lowercase().contains("embed"))
        .map(|id| ModelInfo { id, label: None, inputs: Vec::new(), context_tokens: None })
        .take(MAX_MODELS)
        .collect()
}

fn unconfigured(provider: ProviderId, message: &str) -> ProviderCheck {
    ProviderCheck {
        provider,
        configured: false,
        reachable: false,
        signed_in: None,
        models: Vec::new(),
        message: Some(message.into()),
    }
}

fn unreachable(provider: ProviderId, message: String) -> ProviderCheck {
    ProviderCheck {
        provider,
        configured: true,
        reachable: false,
        signed_in: None,
        models: Vec::new(),
        message: Some(message),
    }
}

fn refused(status: StatusCode) -> bool {
    status == StatusCode::UNAUTHORIZED || status == StatusCode::FORBIDDEN
}

/// Turns a model-list answer into a check: a refusal is reachable but not signed in.
fn listed(provider: ProviderId, has_key: bool, reply: &Reply, models: Vec<ModelInfo>) -> ProviderCheck {
    let configured = true;
    if refused(reply.status) {
        return ProviderCheck {
            provider,
            configured,
            reachable: true,
            signed_in: Some(false),
            models: Vec::new(),
            message: Some("The key was not accepted.".into()),
        };
    }
    if !reply.status.is_success() {
        return unreachable(provider, format!("It answered {}.", reply.status.as_u16()));
    }
    let message = models.is_empty().then(|| "It answered but lists no models.".to_owned());
    ProviderCheck { provider, configured, reachable: true, signed_in: has_key.then_some(true), models, message }
}

/// Tests one network provider. Claude Code's sign-in is asked through the program instead (`detect`).
pub(crate) async fn check(
    clients: &Clients,
    endpoints: &Endpoints,
    config: &AiConfig,
    provider: ProviderId,
) -> ProviderCheck {
    match provider {
        ProviderId::Anthropic => {
            let Some(key) = config.anthropic_key() else { return unconfigured(provider, "No API key is saved.") };
            let request = clients
                .to(&endpoints.anthropic)
                .get(format!("{}/v1/models?limit=100", endpoints.anthropic))
                .header("x-api-key", key.expose())
                .header("anthropic-version", ANTHROPIC_VERSION);
            match get(request).await {
                Ok(reply) => {
                    let models = model_list(&reply.body);
                    listed(provider, true, &reply, models)
                }
                Err(message) => unreachable(provider, message),
            }
        }
        ProviderId::Openrouter => {
            let Some(key) = &config.openrouter.key else {
                return unconfigured(provider, "No OpenRouter key is saved.");
            };
            let client = clients.to(&endpoints.openrouter);
            let models = client.get(format!("{}/v1/models?supported_parameters=tools", endpoints.openrouter));
            let key_check = client.get(format!("{}/v1/key", endpoints.openrouter)).bearer_auth(key.expose());
            let (models, key_check) = tokio::join!(get(models), get(key_check));
            match (models, key_check) {
                (_, Ok(reply)) if refused(reply.status) => listed(provider, true, &reply, Vec::new()),
                (Ok(reply), _) => {
                    let list = model_list(&reply.body);
                    listed(provider, true, &reply, list)
                }
                (Err(message), _) => unreachable(provider, message),
            }
        }
        ProviderId::Local => {
            let Some(url) = &config.local.url else { return unconfigured(provider, "No address is saved.") };
            match get(clients.to(url).get(format!("{url}/v1/models"))).await {
                Ok(reply) => {
                    let mut models = model_list(&reply.body);
                    // The proxy adds the inputs the owner set to models that list none.
                    for model in &mut models {
                        if model.inputs.is_empty() {
                            model.inputs.clone_from(&config.local.inputs);
                        }
                    }
                    listed(provider, false, &reply, models)
                }
                Err(message) => unreachable(provider, message),
            }
        }
        ProviderId::Ollama => {
            let url =
                config.ollama.url.clone().unwrap_or_else(|| format!("http://127.0.0.1:{}", super::config::OLLAMA_PORT));
            match get(clients.to(&url).get(format!("{url}/api/tags"))).await {
                Ok(reply) => {
                    let models = ollama_list(&reply.body);
                    listed(provider, false, &reply, models)
                }
                Err(message) => unreachable(provider, message),
            }
        }
        ProviderId::Custom => {
            let Some(url) = &config.custom.url else { return unconfigured(provider, "No address is saved.") };
            let mut request = clients.to(url).get(format!("{url}/v1/models"));
            if let Some(key) = &config.custom.key {
                if !can_send_key(url) {
                    return unreachable(provider, "A key goes only to an https:// address or this computer.".into());
                }
                request = request.bearer_auth(key.expose());
            }
            match get(request).await {
                Ok(reply) => {
                    let models = model_list(&reply.body);
                    listed(provider, config.custom.key.is_some(), &reply, models)
                }
                Err(message) => unreachable(provider, message),
            }
        }
        ProviderId::Claude => unconfigured(provider, "Claude Code is checked through the program."),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::providers::config::{ClaudeAuth, Seed};
    use crate::providers::view::{AssistantPatch, ClaudePatch, KeyPatch, KeyedPatch, LocalPatch};
    use axum::Router;
    use axum::http::HeaderMap;
    use axum::routing::get as route;
    use cutroom_core::Secret;
    use serde_json::json;

    async fn serve(app: Router) -> String {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        format!("http://{address}")
    }

    fn fake_anthropic() -> Router {
        Router::new().route(
            "/v1/models",
            route(|headers: HeaderMap| async move {
                if headers.get("x-api-key").and_then(|v| v.to_str().ok()) != Some("good")
                    || headers.get("anthropic-version").is_none()
                {
                    return (StatusCode::UNAUTHORIZED, axum::Json(json!({"error": {}})));
                }
                (StatusCode::OK, axum::Json(json!({"data": [{"id": "claude-opus-4", "display_name": "Opus"}]})))
            }),
        )
    }

    fn config(patch: AssistantPatch) -> AiConfig {
        AiConfig::default().patched(patch).unwrap()
    }

    #[test]
    fn a_models_length_is_what_the_server_says_or_unknown() {
        let body = serde_json::json!({"data": [{"id": "a", "max_model_len": 32_768}, {"id": "b"},
            {"id": "c", "max_model_len": 0}, {"id": "d", "max_model_len": "big", "input_modalities": ["audio"]}]});
        let list = serde_json::to_value(model_list(&body)).unwrap();
        let lengths: Vec<_> = (0..4).map(|i| list[i]["context_tokens"].clone()).collect();
        assert_eq!(serde_json::Value::from(lengths), serde_json::json!([32_768, null, null, null]));
        assert_eq!(list[3]["inputs"], serde_json::json!(["audio"]));
    }

    #[tokio::test]
    async fn an_anthropic_key_is_tried_and_judged() {
        let base = serve(fake_anthropic()).await;
        let endpoints = Endpoints { anthropic: base, openrouter: String::new() };
        let client = clients().unwrap();
        let key = |k: &str| {
            config(AssistantPatch { anthropic: Some(KeyPatch { key: Some(k.into()) }), ..AssistantPatch::default() })
        };

        let good = check(&client, &endpoints, &key("good"), ProviderId::Anthropic).await;
        assert!(good.reachable);
        assert_eq!(good.signed_in, Some(true));
        assert_eq!(good.models[0].id, "claude-opus-4");
        assert_eq!(good.models[0].label.as_deref(), Some("Opus"));

        let bad = check(&client, &endpoints, &key("bad"), ProviderId::Anthropic).await;
        assert!(bad.reachable);
        assert_eq!(bad.signed_in, Some(false));
        assert_eq!(bad.models, []);

        let none = check(&client, &endpoints, &AiConfig::default(), ProviderId::Anthropic).await;
        assert!(!none.configured);
    }

    #[tokio::test]
    async fn saved_settings_without_a_key_use_the_environments() {
        let base = serve(fake_anthropic()).await;
        let endpoints = Endpoints { anthropic: base, openrouter: String::new() };
        let saved = config(AssistantPatch {
            claude: Some(ClaudePatch { uses: Some(ClaudeAuth::ApiKey), ..ClaudePatch::default() }),
            ..AssistantPatch::default()
        });
        let seed = Seed { anthropic_key: Some(Secret::new("good")), ..Seed::default() };
        let config = saved.with_environment(&seed);

        let found = check(&clients().unwrap(), &endpoints, &config, ProviderId::Anthropic).await;
        assert_eq!(found.signed_in, Some(true), "{found:?}");
        assert!(crate::providers::privacy::claude_ready(&config, true, false));
    }

    #[tokio::test]
    async fn an_openrouter_key_goes_only_to_the_key_route() {
        let app = Router::new()
            .route(
                "/v1/models",
                route(|headers: HeaderMap| async move {
                    assert!(headers.get("authorization").is_none(), "the model list is public; no key is sent");
                    axum::Json(json!({"data": [{"id": "qwen/qwen3", "name": "Qwen 3", "architecture": {"input_modalities": ["text", "image"]}}]}))
                }),
            )
            .route(
                "/v1/key",
                route(|headers: HeaderMap| async move {
                    if headers.get("authorization").and_then(|v| v.to_str().ok()) == Some("Bearer good") {
                        StatusCode::OK
                    } else {
                        StatusCode::UNAUTHORIZED
                    }
                }),
            );
        let endpoints = Endpoints { anthropic: String::new(), openrouter: serve(app).await };
        let client = clients().unwrap();
        let key = |k: &str| {
            config(AssistantPatch {
                openrouter: Some(KeyedPatch { key: Some(k.into()), enabled: None }),
                ..AssistantPatch::default()
            })
        };
        let good = check(&client, &endpoints, &key("good"), ProviderId::Openrouter).await;
        assert_eq!(good.signed_in, Some(true));
        assert_eq!(good.models[0].inputs, [ModelInput::Text, ModelInput::Image]);
        let bad = check(&client, &endpoints, &key("bad"), ProviderId::Openrouter).await;
        assert_eq!(bad.signed_in, Some(false));
    }

    #[tokio::test]
    async fn a_local_model_gets_the_owners_inputs_and_a_dead_one_says_so() {
        let app = Router::new().route(
            "/v1/models",
            route(|| async { axum::Json(json!({"object": "list", "data": [{"id": "glimmer"}, {"id": "bge-embed"}]})) }),
        );
        let base = serve(app).await;
        let client = clients().unwrap();
        let local = |url: &str| {
            config(AssistantPatch {
                local: Some(LocalPatch {
                    url: Some(url.into()),
                    inputs: Some(vec![ModelInput::Image]),
                    ..LocalPatch::default()
                }),
                ..AssistantPatch::default()
            })
        };
        let up = check(&client, &Endpoints::default(), &local(&base), ProviderId::Local).await;
        assert!(up.reachable);
        assert_eq!(up.signed_in, None);
        assert_eq!(up.models.len(), 1);
        assert_eq!(up.models[0].inputs, [ModelInput::Text, ModelInput::Image]);

        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let dead = format!("http://{}", listener.local_addr().unwrap());
        drop(listener);
        let down = check(&client, &Endpoints::default(), &local(&dead), ProviderId::Local).await;
        assert!(!down.reachable && down.configured);
        assert!(down.message.is_some());
    }

    #[test]
    fn lists_are_bounded_and_skip_embedding_models() {
        let many: Vec<Value> = (0..MAX_MODELS + 20).map(|i| json!({"id": format!("m{i}")})).collect();
        assert_eq!(model_list(&json!({"data": many})).len(), MAX_MODELS);
        let tags = json!({"models": [{"name": "llama3.1:8b"}, {"name": "nomic-embed-text"}]});
        assert_eq!(ollama_list(&tags).iter().map(|m| m.id.as_str()).collect::<Vec<_>>(), ["llama3.1:8b"]);
        assert_eq!(model_list(&json!({"nothing": true})), []);
    }
}
