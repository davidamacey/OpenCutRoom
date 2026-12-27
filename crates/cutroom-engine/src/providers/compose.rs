//! What the assistant host is given: its environment and the `providers`, `models` and `context` parts of `agent.json`.
//!
//! Scarlet's host reads `agent.json` once at start (`apps/agent/src/config.ts`: `providers = {ollama{url,disabled},
//! lmstudio{url,disabled}, openrouter{apiKey,disabled}, custom{url,apiKey,disabled}}`, `models` per agent), and the
//! file beats `OLLAMA_HOST`, `LMSTUDIO_HOST`, `OPENROUTER_API_KEY` and `SCARLET_CUSTOM_*`. Each extra provider runs
//! through Claude Code with only its own address and token (`providerRunEnv`), so the `OpenRouter` and custom keys
//! go in the file (0600) and never in the environment. Claude Code's own credentials are environment variables
//! (code.claude.com/docs/en/env-vars): `ANTHROPIC_API_KEY` is used instead of a subscription even when signed in,
//! `CLAUDE_CODE_OAUTH_TOKEN` is a subscription token from `claude setup-token`, and `CLAUDE_CONFIG_DIR` moves the
//! sign-in out of `~/.claude`. Exactly one of the two credentials is set, never both.

use std::path::Path;

use cutroom_core::Secret;
use serde_json::{Map, Value, json};

use super::ProviderError;
use super::config::{AiConfig, ClaudeAuth, HaikuCompaction, LEAST_COMPACT_TOKENS};
use super::detect::CliEnv;

/// Variables of cutroom's own environment that would route or bill the assistant's models behind the settings'
/// back; the host and the sign-in never inherit them. Give these to the host launcher's `env_remove`.
pub const HOST_ENV_REMOVE: [&str; 16] = [
    "ANTHROPIC_API_KEY",
    "ANTHROPIC_AUTH_TOKEN",
    "ANTHROPIC_BASE_URL",
    "ANTHROPIC_CUSTOM_HEADERS",
    "ANTHROPIC_MODEL",
    "CLAUDE_CODE_OAUTH_TOKEN",
    "CLAUDE_CODE_USE_BEDROCK",
    "CLAUDE_CODE_USE_VERTEX",
    "CLAUDE_CODE_USE_FOUNDRY",
    "ANTHROPIC_BEDROCK_BASE_URL",
    "ANTHROPIC_VERTEX_BASE_URL",
    "OPENROUTER_API_KEY",
    "SCARLET_CUSTOM_URL",
    "SCARLET_CUSTOM_API_KEY",
    "OLLAMA_HOST",
    "LMSTUDIO_HOST",
];

/// Haiku 5.5 as a run names it: Claude Code's alias and the model id (code.claude.com/docs/en/model-config). Its
/// requests cost more per token past 100000 tokens of prompt.
const HAIKU: [&str; 2] = ["haiku", "claude-haiku-5-5"];

/// Where Claude Code keeps its sign-in.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum ClaudeHome<'a> {
    /// The web build: a folder in cutroom's data (`CLAUDE_CONFIG_DIR`).
    Data(&'a Path),
    /// The desktop app: the owner's own (`~/.claude`), as their terminal uses it.
    Own,
}

fn config_dir(home: &ClaudeHome<'_>, out: &mut Vec<(String, String)>) {
    if let ClaudeHome::Data(dir) = home {
        out.push(("CLAUDE_CONFIG_DIR".into(), dir.to_string_lossy().into_owned()));
    }
}

/// The assistant host's extra environment, sorted so an unchanged setting compares equal.
pub(crate) fn host_env(config: &AiConfig, home: &ClaudeHome<'_>) -> Vec<(String, String)> {
    let mut out = vec![("DISABLE_TELEMETRY".to_owned(), "1".to_owned())];
    config_dir(home, &mut out);
    match config.claude.uses {
        ClaudeAuth::ApiKey => {
            if let Some(key) = config.anthropic_key() {
                out.push(("ANTHROPIC_API_KEY".into(), key.expose().to_owned()));
            }
        }
        ClaudeAuth::Subscription => {
            if let Some(token) = &config.claude.token {
                out.push(("CLAUDE_CODE_OAUTH_TOKEN".into(), token.expose().to_owned()));
            }
        }
    }
    out.sort();
    out
}

/// The environment of `claude auth login`: no credential at all, or Claude Code would skip the subscription flow.
pub(crate) fn sign_in_env(home: &ClaudeHome<'_>) -> CliEnv {
    let mut set = vec![("DISABLE_TELEMETRY".to_owned(), "1".to_owned())];
    config_dir(home, &mut set);
    CliEnv { remove: HOST_ENV_REMOVE.to_vec(), set }
}

/// The environment of `claude auth status`: the subscription as the host will use it (a saved token counts), never
/// the API key, so the answer is about the subscription.
pub(crate) fn status_env(config: &AiConfig, home: &ClaudeHome<'_>) -> CliEnv {
    let mut env = sign_in_env(home);
    if let Some(token) = &config.claude.token {
        env.set.push(("CLAUDE_CODE_OAUTH_TOKEN".into(), token.expose().to_owned()));
    }
    env
}

/// The environment for `--version`: nothing secret.
pub(crate) fn plain_env() -> CliEnv {
    CliEnv { remove: HOST_ENV_REMOVE.to_vec(), set: vec![("DISABLE_TELEMETRY".into(), "1".into())] }
}

fn entry(url: Option<&str>, key: Option<&str>, disabled: bool) -> Value {
    let mut out = Map::new();
    if let Some(url) = url {
        out.insert("url".into(), json!(url));
    }
    if let Some(key) = key {
        out.insert("apiKey".into(), json!(key));
    }
    out.insert("disabled".into(), json!(disabled));
    Value::Object(out)
}

/// `agent.json`'s `context`: each agent's sizes, and under it a model's own (Scarlet's `contextEnv`). Claude Code
/// knows how long its own models' context is, so Claude gets only when to compact.
fn context(config: &AiConfig) -> Map<String, Value> {
    let mut out = Map::new();
    let mut claude = Map::new();
    if let Some(tokens) = config.claude.compact_tokens {
        claude.insert("compactTokens".into(), json!(tokens));
    }
    if config.claude.haiku_compaction == HaikuCompaction::PriceStep {
        let step = json!({ "compactTokens": LEAST_COMPACT_TOKENS });
        let haiku: Map<String, Value> = HAIKU.iter().map(|&id| (id.to_owned(), step.clone())).collect();
        claude.insert("models".into(), Value::Object(haiku));
    }
    if !claude.is_empty() {
        out.insert("claude".into(), Value::Object(claude));
    }
    let mut local = Map::new();
    if let Some(tokens) = config.local.compact_tokens {
        local.insert("compactTokens".into(), json!(tokens));
    }
    if let Some(tokens) = config.local.context_tokens {
        local.insert("contextTokens".into(), json!(tokens));
    }
    let own: Map<String, Value> = config
        .local
        .models
        .iter()
        .filter_map(|(id, model)| Some((id.clone(), json!({ "contextTokens": model.context_tokens? }))))
        .collect();
    if !own.is_empty() {
        local.insert("models".into(), Value::Object(own));
    }
    if !local.is_empty() {
        out.insert("lmstudio".into(), Value::Object(local));
    }
    out
}

/// `agent.json` with our `providers`, `models` and `context` in it; the host's own fields (`server`, `token`, `hostId`,
/// `name`, limits) and other agents' models are kept. `local_address` is where the host reaches the local model (the
/// modalities proxy, else the model itself).
pub(crate) fn agent_json(
    existing: Value,
    config: &AiConfig,
    local_address: Option<&str>,
) -> Result<Value, ProviderError> {
    let mut file = match existing {
        Value::Object(map) => map,
        Value::Null => Map::new(),
        _ => return Err(ProviderError::Invalid("agent.json is not a JSON object".into())),
    };
    let local_url = local_address.or(config.local.url.as_deref());
    let providers = json!({
        "ollama": entry(config.ollama.url.as_deref(), None, !config.ollama.enabled),
        "lmstudio": entry(local_url, None, !(config.local.enabled && local_url.is_some())),
        "openrouter": entry(
            None,
            config.openrouter.key.as_ref().map(Secret::expose),
            !(config.openrouter.enabled && config.openrouter.key.is_some()),
        ),
        "custom": entry(
            config.custom.url.as_deref(),
            config.custom.key.as_ref().map(Secret::expose),
            !(config.custom.enabled && config.custom.url.is_some()),
        ),
    });
    file.insert("providers".into(), providers);

    let mut models = match file.remove("models") {
        Some(Value::Object(map)) => map,
        _ => Map::new(),
    };
    match &config.local.model {
        Some(model) => models.insert("lmstudio".into(), json!(model)),
        None => models.remove("lmstudio"),
    };
    if let Some(choice) = &config.default_model
        && let Some(model) = &choice.model
    {
        models.insert(choice.agent.as_str().into(), json!(model));
    }
    file.insert("models".into(), Value::Object(models));
    let context = context(config);
    if context.is_empty() {
        file.remove("context");
    } else {
        file.insert("context".into(), Value::Object(context));
    }
    Ok(Value::Object(file))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::providers::config::{AgentId, ModelChoice};
    use crate::providers::view::{
        AssistantPatch, ClaudePatch, CustomPatch, KeyPatch, KeyedPatch, LocalPatch, UrlPatch,
    };

    fn every_secret() -> AiConfig {
        AiConfig::default()
            .patched(AssistantPatch {
                claude: Some(ClaudePatch { token: Some("sk-ant-oat-token".into()), ..ClaudePatch::default() }),
                anthropic: Some(KeyPatch { key: Some("sk-ant-api-key".into()) }),
                openrouter: Some(KeyedPatch { key: Some("sk-or-key".into()), enabled: None }),
                custom: Some(CustomPatch {
                    url: Some("https://gw.example.com".into()),
                    key: Some("custom-key".into()),
                    enabled: None,
                }),
                local: Some(LocalPatch {
                    url: Some("http://gpu:8000".into()),
                    model: Some("glimmer".into()),
                    ..LocalPatch::default()
                }),
                ollama: Some(UrlPatch { url: Some("gpu".into()), enabled: None }),
                default_model: Some(Some(ModelChoice { agent: AgentId::Claude, model: Some("opus".into()) })),
            })
            .unwrap()
    }

    fn values(env: &[(String, String)]) -> String {
        env.iter().map(|(k, v)| [k.as_str(), "=", v, "\n"].concat()).collect()
    }

    #[test]
    fn the_subscription_gets_its_token_and_never_the_api_key() {
        let env = host_env(&every_secret(), &ClaudeHome::Own);
        let text = values(&env);
        assert!(text.contains("CLAUDE_CODE_OAUTH_TOKEN=sk-ant-oat-token"));
        for other in ["sk-ant-api-key", "sk-or-key", "custom-key", "ANTHROPIC_API_KEY"] {
            assert!(!text.contains(other), "{other} leaked into the host env");
        }
    }

    #[test]
    fn the_api_key_choice_gets_the_key_and_never_the_token() {
        let config = every_secret()
            .patched(AssistantPatch {
                claude: Some(ClaudePatch { uses: Some(ClaudeAuth::ApiKey), ..ClaudePatch::default() }),
                ..AssistantPatch::default()
            })
            .unwrap();
        let text = values(&host_env(&config, &ClaudeHome::Own));
        assert!(text.contains("ANTHROPIC_API_KEY=sk-ant-api-key"));
        for other in ["sk-ant-oat-token", "sk-or-key", "custom-key", "CLAUDE_CODE_OAUTH_TOKEN"] {
            assert!(!text.contains(other), "{other} leaked into the host env");
        }
    }

    #[test]
    fn the_web_build_keeps_the_sign_in_in_its_data() {
        let dir = Path::new("/data/ai/claude");
        let env = host_env(&AiConfig::default(), &ClaudeHome::Data(dir));
        assert!(env.contains(&("CLAUDE_CONFIG_DIR".into(), "/data/ai/claude".into())));
        assert!(!values(&host_env(&AiConfig::default(), &ClaudeHome::Own)).contains("CLAUDE_CONFIG_DIR"));
    }

    #[test]
    fn sign_in_and_status_carry_no_api_key() {
        let config = every_secret();
        let sign_in = sign_in_env(&ClaudeHome::Own);
        assert!(sign_in.remove.contains(&"ANTHROPIC_API_KEY"));
        assert!(sign_in.remove.contains(&"CLAUDE_CODE_OAUTH_TOKEN"));
        assert!(!values(&sign_in.set).contains("sk-"));
        let status = values(&status_env(&config, &ClaudeHome::Own).set);
        assert!(status.contains("sk-ant-oat-token"));
        assert!(!status.contains("sk-ant-api-key"));
    }

    #[test]
    fn each_key_goes_only_to_its_own_provider_in_agent_json() {
        let existing =
            json!({"server": "http://127.0.0.1:4000", "token": "t", "hostId": "h", "models": {"codex": "gpt"}});
        let file = agent_json(existing, &every_secret(), Some("http://127.0.0.1:4002")).unwrap();
        assert_eq!(file["server"], "http://127.0.0.1:4000");
        assert_eq!(file["hostId"], "h");
        let p = &file["providers"];
        assert_eq!(p["openrouter"], json!({"apiKey": "sk-or-key", "disabled": false}));
        assert_eq!(p["custom"], json!({"url": "https://gw.example.com", "apiKey": "custom-key", "disabled": false}));
        assert_eq!(p["lmstudio"], json!({"url": "http://127.0.0.1:4002", "disabled": false}));
        assert_eq!(p["ollama"], json!({"url": "http://gpu:11434", "disabled": false}));
        let text = file.to_string();
        assert!(!text.contains("sk-ant-api-key") && !text.contains("sk-ant-oat-token"));
        assert_eq!(file["models"], json!({"codex": "gpt", "lmstudio": "glimmer", "claude": "opus"}));
    }

    #[test]
    fn nothing_set_up_means_every_provider_off() {
        let file = agent_json(Value::Null, &AiConfig::default(), None).unwrap();
        for id in ["ollama", "lmstudio", "openrouter", "custom"] {
            assert_eq!(file["providers"][id]["disabled"], true, "{id}");
        }
        assert!(file["providers"]["openrouter"].get("apiKey").is_none());
    }

    fn patched(config: &AiConfig, patch: Value) -> AiConfig {
        config.patched(serde_json::from_value(patch).unwrap()).unwrap()
    }

    #[test]
    fn each_provider_gets_its_context_sizes_and_claude_only_when_to_compact() {
        let sizes = json!({"claude": {"compact_tokens": 100_000},
            "local": {"url": "http://gpu:8000", "model": "glimmer", "context_tokens": 32_768}});
        let config = patched(&AiConfig::default(), sizes);
        let stale = json!({"context": {"custom": {"contextTokens": 5}}});
        let file = agent_json(stale, &config, None).unwrap();
        let claude = json!({"compactTokens": 100_000});
        assert_eq!(file["context"], json!({"claude": claude, "lmstudio": {"contextTokens": 32_768}}));
        // The server's size holds whichever model a chat picks.
        let patch = json!({"local": {"model": "", "context_tokens": 200_000, "compact_tokens": 150_000}});
        let file = agent_json(Value::Null, &patched(&config, patch), None).unwrap();
        let local = json!({"contextTokens": 200_000, "compactTokens": 150_000});
        assert_eq!(file["context"], json!({"claude": claude, "lmstudio": local}));
        // A size that is taken away leaves the file.
        let patch = json!({"claude": {"compact_tokens": 0}, "local": {"context_tokens": 0, "compact_tokens": 0}});
        let file = agent_json(file, &patched(&config, patch), None).unwrap();
        assert!(file.get("context").is_none(), "{file}");
    }

    #[test]
    fn each_local_model_has_its_own_limit_and_a_claude_run_has_none() {
        let patch = json!({"local": {"url": "http://gpu:8000", "model": "glimmer",
            "models": {"glimmer": {"context_tokens": 32_768}, "large": {"context_tokens": 131_072}}}});
        let config = patched(&AiConfig::default(), patch);
        let file = agent_json(Value::Null, &config, None).unwrap();
        let models = json!({"glimmer": {"contextTokens": 32_768}, "large": {"contextTokens": 131_072}});
        assert_eq!(file["context"], json!({"lmstudio": {"models": models}}));
        assert!(!values(&host_env(&config, &ClaudeHome::Own)).contains("CLAUDE_CODE_MAX_CONTEXT_TOKENS"));
        // 0 removes a model's own size.
        let patch = json!({"local": {"models": {"large": {"context_tokens": 0}}}});
        let file = agent_json(file, &patched(&config, patch), None).unwrap();
        assert_eq!(file["context"]["lmstudio"]["models"], json!({"glimmer": {"contextTokens": 32_768}}));
    }

    #[test]
    fn haiku_alone_is_compacted_at_the_price_step_when_asked() {
        let config = patched(&AiConfig::default(), json!({"claude": {"haiku_compaction": "price_step"}}));
        let step = json!({"compactTokens": 100_000});
        let haiku = json!({"claude-haiku-5-5": step, "haiku": step});
        let file = agent_json(Value::Null, &config, None).unwrap();
        assert_eq!(file["context"], json!({"claude": {"models": haiku}}));
        // Every other Claude model keeps the size set for all of them.
        let both = patched(&config, json!({"claude": {"compact_tokens": 300_000}}));
        let file = agent_json(Value::Null, &both, None).unwrap();
        assert_eq!(file["context"], json!({"claude": {"compactTokens": 300_000, "models": haiku}}));
        let off = patched(&config, json!({"claude": {"haiku_compaction": "default"}}));
        assert!(agent_json(Value::Null, &off, None).unwrap().get("context").is_none());
    }

    #[test]
    fn sizes_belong_to_their_server_and_compaction_has_a_least() {
        let local = json!({"local": {"url": "http://gpu:8000", "model": "glimmer", "context_tokens": 32_768,
            "models": {"glimmer": {"context_tokens": 16_384}}}});
        let config = patched(&AiConfig::default(), local);
        // Another model on the same server leaves every size as it is.
        let other = patched(&config, json!({"local": {"model": "other"}}));
        assert_eq!(other.local.context_tokens, Some(32_768));
        assert_eq!(
            agent_json(Value::Null, &other, None).unwrap()["context"]["lmstudio"]["models"],
            json!({"glimmer": {"contextTokens": 16_384}})
        );
        // Another server holds another amount.
        let moved = patched(&config, json!({"local": {"url": "http://other:8000"}}));
        assert!(agent_json(Value::Null, &moved, None).unwrap().get("context").is_none());
        for refused in [
            json!({"claude": {"compact_tokens": 99_999}}),
            json!({"local": {"compact_tokens": 50_000}}),
            json!({"local": {"context_tokens": 100_000_000}}),
            json!({"local": {"models": {"glimmer": {"context_tokens": 100_000_000}}}}),
            json!({"local": {"models": {"-rf": {"context_tokens": 4096}}}}),
        ] {
            let patch = serde_json::from_value(refused.clone());
            assert!(patch.is_ok_and(|patch| config.patched(patch).is_err()), "{refused}");
        }
        // Claude Code knows how long its own models' context is.
        let claude = json!({"claude": {"context_tokens": 200_000}});
        assert!(serde_json::from_value::<AssistantPatch>(claude).is_err());
    }

    #[test]
    fn a_local_model_without_a_proxy_is_reached_directly() {
        let config = every_secret();
        let file = agent_json(Value::Null, &config, None).unwrap();
        assert_eq!(file["providers"]["lmstudio"]["url"], "http://gpu:8000");
    }
}
