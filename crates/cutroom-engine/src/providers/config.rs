//! The saved provider settings (`<data>/ai/providers.json`, 0600), the rules a change must meet, and the addresses
//! as Scarlet's agent host reads them.
//!
//! Address rules follow Scarlet's `normalizeHost` (`apps/agent/src/providers.ts` at v0.1.1666): no scheme means http
//! on the provider's default port, `0.0.0.0` is reached on `127.0.0.1`, a trailing `/v1` is dropped (Claude Code adds
//! it), and a user, password, query or fragment is refused (the address ends up on a command line). A custom key goes
//! only over https or to this computer (`canSendCustomKey`), and a model id has Scarlet's `MODEL_ID` form. The custom
//! endpoint's key stays with its address: a change of address without the key removes it.

use cutroom_core::Secret;
use cutroom_core::net::Host;
use reqwest::Url;
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use super::ProviderError;
use super::view::{AssistantPatch, CheckRequest, CustomPatch, KeyPatch, KeyedPatch, LocalPatch, ProviderId, UrlPatch};

/// Longest key or token accepted.
const MAX_KEY: usize = 4096;
/// Longest address accepted.
const MAX_URL: usize = 2048;
/// Longest model id accepted.
const MAX_MODEL: usize = 200;
/// The least compaction size Claude Code takes (`CLAUDE_CODE_AUTO_COMPACT_WINDOW`; Scarlet `contextEnv`).
const LEAST_COMPACT_TOKENS: u32 = 100_000;
/// More than any model holds.
const MOST_TOKENS: u32 = 10_000_000;
/// Ollama's own port (Scarlet `DEFAULT_PORT`).
pub(crate) const OLLAMA_PORT: u16 = 11434;

/// What the assistant runs Claude Code with.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum ClaudeAuth {
    /// The Claude subscription: the in-app sign-in, or a token from `claude setup-token`.
    #[default]
    Subscription,
    /// The Anthropic API key (billed per token).
    ApiKey,
}

/// What a model takes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum ModelInput {
    /// Text.
    Text,
    /// Images (frames from the video).
    Image,
}

/// Scarlet's agent ids (`packages/timeline/src/projectSchema.ts`, `AgentId`), without `api`, which has no runner.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum AgentId {
    /// Claude Code.
    Claude,
    /// `OpenAI` Codex.
    Codex,
    /// Google's `agy`.
    Gemini,
    /// `OpenCode`.
    Opencode,
    /// Ollama, through Claude Code.
    Ollama,
    /// LM Studio, or the local model offered as LM Studio, through Claude Code.
    Lmstudio,
    /// `OpenRouter`, through Claude Code.
    Openrouter,
    /// A custom endpoint, through Claude Code.
    Custom,
}

impl AgentId {
    /// The id as Scarlet writes it.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Claude => "claude",
            Self::Codex => "codex",
            Self::Gemini => "gemini",
            Self::Opencode => "opencode",
            Self::Ollama => "ollama",
            Self::Lmstudio => "lmstudio",
            Self::Openrouter => "openrouter",
            Self::Custom => "custom",
        }
    }
}

/// A model: the agent that runs it and, when chosen, the model id (Scarlet's `ChatModel` without effort).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct ModelChoice {
    /// The agent.
    pub agent: AgentId,
    /// The model id; `None` leaves it to the agent's own default.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct ClaudeConfig {
    pub(crate) uses: ClaudeAuth,
    pub(crate) token: Option<Secret>,
    /// Compact a session once it holds this many tokens. Claude Code knows its own models' context.
    pub(crate) compact_tokens: Option<u32>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct KeyedConfig {
    pub(crate) key: Option<Secret>,
    pub(crate) enabled: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct LocalConfig {
    pub(crate) url: Option<String>,
    pub(crate) model: Option<String>,
    pub(crate) inputs: Vec<ModelInput>,
    pub(crate) enabled: bool,
    /// The context the server gives the model, which Claude Code can't know.
    pub(crate) context_tokens: Option<u32>,
    /// Compact a session sooner than the context makes it.
    pub(crate) compact_tokens: Option<u32>,
}

impl Default for LocalConfig {
    fn default() -> Self {
        let inputs = vec![ModelInput::Text];
        Self { url: None, model: None, inputs, enabled: false, context_tokens: None, compact_tokens: None }
    }
}

impl LocalConfig {
    /// The local model after `patch`, or why the patch can't be taken.
    fn patched(&self, patch: LocalPatch) -> Result<Self, ProviderError> {
        let mut next = self.clone();
        if let Some(url) = patch.url {
            next.url = clean_url(&url, None)?;
            next.enabled = next.url.is_some();
        }
        if let Some(model) = patch.model {
            next.model = clean_model(&model)?;
        }
        if let Some(list) = patch.inputs {
            next.inputs = inputs(list.into_iter().find(|i| *i == ModelInput::Image));
        }
        if let Some(enabled) = patch.enabled {
            next.enabled = enabled;
        }
        // Another server or model holds another amount.
        if (&next.url, &next.model) != (&self.url, &self.model) {
            next.context_tokens = None;
        }
        if let Some(tokens) = patch.context_tokens {
            next.context_tokens = clean_tokens(tokens, 1)?;
        }
        if let Some(tokens) = patch.compact_tokens {
            next.compact_tokens = clean_tokens(tokens, LEAST_COMPACT_TOKENS)?;
        }
        Ok(next)
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct UrlConfig {
    pub(crate) url: Option<String>,
    pub(crate) enabled: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct CustomConfig {
    pub(crate) url: Option<String>,
    pub(crate) key: Option<Secret>,
    pub(crate) enabled: bool,
}

/// Everything saved about the assistant's models, keys included. Never sent to the browser.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct AiConfig {
    pub(crate) claude: ClaudeConfig,
    /// The Anthropic key saved on the settings page. Read the key to use through [`AiConfig::anthropic_key`].
    #[serde(rename = "anthropic_key")]
    pub(crate) saved_anthropic_key: Option<Secret>,
    /// `ANTHROPIC_API_KEY` as this process was started with; never written to the file.
    #[serde(skip)]
    pub(crate) env_anthropic_key: Option<Secret>,
    pub(crate) openrouter: KeyedConfig,
    pub(crate) local: LocalConfig,
    pub(crate) ollama: UrlConfig,
    pub(crate) custom: CustomConfig,
    /// Only ever set by the owner (a PATCH), so a saved default is always the owner's pick.
    pub(crate) default_model: Option<ModelChoice>,
}

/// What cutroom's environment gives the assistant. The local model's address and inputs
/// (`CUTROOM_LOCAL_MODEL_URL`, `CUTROOM_LOCAL_MODEL_INPUTS`) are first values, used until settings are first saved.
/// The Anthropic key is a fallback: it is used whenever no key is saved.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Seed {
    /// The local model's address.
    pub local_url: Option<String>,
    /// What it takes: `text`, `image`.
    pub local_inputs: Vec<String>,
    /// An Anthropic API key from the environment (`ANTHROPIC_API_KEY` in the web build). Until settings are first
    /// saved, it also makes Claude Code run on the key rather than a subscription.
    pub anthropic_key: Option<Secret>,
}

impl AiConfig {
    /// The settings before anything is saved: the local model from the environment, if it is a usable address.
    pub(crate) fn seeded(seed: &Seed) -> Self {
        let mut config = Self::default();
        if let Some(url) = seed.local_url.as_deref().and_then(|u| clean_url(u, None).ok().flatten()) {
            config.local.url = Some(url);
            config.local.enabled = true;
        }
        let images = seed.local_inputs.iter().any(|i| i.trim().eq_ignore_ascii_case("image"));
        config.local.inputs = inputs(images.then_some(ModelInput::Image));
        config = config.with_environment(seed);
        if config.env_anthropic_key.is_some() {
            config.claude.uses = ClaudeAuth::ApiKey;
        }
        config
    }

    /// These settings with what the environment gives besides them: today, the fallback Anthropic key.
    pub(crate) fn with_environment(mut self, seed: &Seed) -> Self {
        self.env_anthropic_key = seed.anthropic_key.as_ref().and_then(|k| clean_key(k.expose()).ok().flatten());
        self
    }

    /// The Anthropic key in use: the saved one, else the environment's. Removing the saved key goes back to the
    /// environment's; to use none, unset the variable or run Claude on the subscription.
    pub(crate) fn anthropic_key(&self) -> Option<&Secret> {
        self.saved_anthropic_key.as_ref().or(self.env_anthropic_key.as_ref())
    }

    /// The settings after `patch`, or why the patch can't be taken. Nothing changes on an error.
    pub(crate) fn patched(&self, patch: AssistantPatch) -> Result<Self, ProviderError> {
        let mut next = self.clone();
        if let Some(claude) = patch.claude {
            if let Some(uses) = claude.uses {
                next.claude.uses = uses;
            }
            if let Some(token) = claude.token {
                next.claude.token = clean_key(&token)?;
            }
            if let Some(tokens) = claude.compact_tokens {
                next.claude.compact_tokens = clean_tokens(tokens, LEAST_COMPACT_TOKENS)?;
            }
        }
        if let Some(key) = patch.anthropic.and_then(|a| a.key) {
            next.saved_anthropic_key = clean_key(&key)?;
        }
        if let Some(openrouter) = patch.openrouter {
            if let Some(key) = openrouter.key {
                next.openrouter.key = clean_key(&key)?;
                next.openrouter.enabled = next.openrouter.key.is_some();
            }
            if let Some(enabled) = openrouter.enabled {
                next.openrouter.enabled = enabled;
            }
        }
        if let Some(local) = patch.local {
            next.local = self.local.patched(local)?;
        }
        if let Some(ollama) = patch.ollama {
            if let Some(url) = ollama.url {
                next.ollama.url = clean_url(&url, Some(OLLAMA_PORT))?;
                next.ollama.enabled = next.ollama.url.is_some();
            }
            if let Some(enabled) = ollama.enabled {
                next.ollama.enabled = enabled;
            }
        }
        if let Some(custom) = patch.custom {
            if let Some(url) = custom.url {
                next.custom.url = clean_url(&url, None)?;
                next.custom.enabled = next.custom.url.is_some();
                // A saved key must not follow a new address: it has to come again with it.
                if next.custom.url != self.custom.url {
                    next.custom.key = None;
                }
            }
            if let Some(key) = custom.key {
                next.custom.key = clean_key(&key)?;
            }
            if let Some(enabled) = custom.enabled {
                next.custom.enabled = enabled;
            }
        }
        if let Some(choice) = patch.default_model {
            next.default_model = match choice {
                Some(ModelChoice { agent, model }) => {
                    Some(ModelChoice { agent, model: model.as_deref().map(clean_model).transpose()?.flatten() })
                }
                None => None,
            };
        }
        next.check()?;
        Ok(next)
    }

    /// The settings a test of typed values runs with: these, with the request's address and key, under the rules of
    /// a save. A saved key never goes to an address it was not saved with.
    pub(crate) fn candidate(&self, request: &CheckRequest) -> Result<Self, ProviderError> {
        let url = request.url.clone();
        let key = request.key.as_ref().map(|k| k.expose().to_owned());
        let mut patch = AssistantPatch::default();
        match request.provider {
            // `claude auth status` only says a token is there, not that it works.
            ProviderId::Claude if key.is_some() => {
                return Err(ProviderError::Invalid(
                    "Claude Code can't check a token before it is used. Save it first.".into(),
                ));
            }
            ProviderId::Claude => {}
            ProviderId::Anthropic => patch.anthropic = Some(KeyPatch { key }),
            ProviderId::Openrouter => patch.openrouter = Some(KeyedPatch { key, enabled: None }),
            ProviderId::Local => patch.local = Some(LocalPatch { url, ..LocalPatch::default() }),
            ProviderId::Ollama => patch.ollama = Some(UrlPatch { url, enabled: None }),
            ProviderId::Custom => {
                if key.is_none()
                    && self.custom.key.is_some()
                    && let Some(typed) = &url
                    && clean_url(typed, None)?.is_some_and(|new| Some(&new) != self.custom.url.as_ref())
                {
                    return Err(ProviderError::Invalid(
                        "Type the key again to test a new address. A saved key is sent only to the address it was \
                         saved with."
                            .into(),
                    ));
                }
                patch.custom = Some(CustomPatch { url, key, enabled: None });
            }
        }
        self.patched(patch)
    }

    /// Rules across fields.
    fn check(&self) -> Result<(), ProviderError> {
        if let (Some(url), Some(_)) = (&self.custom.url, &self.custom.key)
            && !can_send_key(url)
        {
            return Err(ProviderError::Invalid(
                "Use an https:// address to send the custom endpoint's key to another computer.".into(),
            ));
        }
        if self.openrouter.enabled && self.openrouter.key.is_none() {
            return Err(ProviderError::Invalid("Add an OpenRouter key to turn OpenRouter on.".into()));
        }
        if self.local.enabled && self.local.url.is_none() {
            return Err(ProviderError::Invalid("Add the local model's address to turn it on.".into()));
        }
        if self.custom.enabled && self.custom.url.is_none() {
            return Err(ProviderError::Invalid("Add the custom endpoint's address to turn it on.".into()));
        }
        Ok(())
    }
}

/// `text`, plus `extra`.
fn inputs(extra: Option<ModelInput>) -> Vec<ModelInput> {
    let mut list = vec![ModelInput::Text];
    list.extend(extra);
    list
}

/// A number of tokens as typed: `None` for 0 (remove it), else at least `least`.
fn clean_tokens(tokens: u32, least: u32) -> Result<Option<u32>, ProviderError> {
    if tokens == 0 {
        return Ok(None);
    }
    if !(least..=MOST_TOKENS).contains(&tokens) {
        return Err(ProviderError::Invalid(format!("Give {least} to {MOST_TOKENS} tokens, or 0 for none.")));
    }
    Ok(Some(tokens))
}

/// A key as typed: `None` for empty (remove it), else one line of visible ASCII.
pub(crate) fn clean_key(raw: &str) -> Result<Option<Secret>, ProviderError> {
    let key = raw.trim();
    if key.is_empty() {
        return Ok(None);
    }
    if key.len() > MAX_KEY || !key.bytes().all(|b| b.is_ascii_graphic()) {
        return Err(ProviderError::Invalid("A key is one line of letters, digits and symbols.".into()));
    }
    Ok(Some(Secret::new(key)))
}

/// A model id as typed: `None` for empty, else Scarlet's `MODEL_ID` form (`^[a-z0-9][a-z0-9._:/@+\[\]-]*$`, any
/// case), so it is safe on a command line.
pub(crate) fn clean_model(raw: &str) -> Result<Option<String>, ProviderError> {
    let model = raw.trim();
    if model.is_empty() {
        return Ok(None);
    }
    let first = model.bytes().next().is_some_and(|b| b.is_ascii_alphanumeric());
    let rest = model.bytes().all(|b| b.is_ascii_alphanumeric() || b"._:/@+[]-".contains(&b));
    if model.len() > MAX_MODEL || !first || !rest {
        return Err(ProviderError::Invalid(format!("“{model}” is not a model id.")));
    }
    Ok(Some(model.to_owned()))
}

/// An address as typed, in the form the agent host is given; `None` for empty. `default_port` applies when no
/// scheme was typed.
pub(crate) fn clean_url(raw: &str, default_port: Option<u16>) -> Result<Option<String>, ProviderError> {
    let text = raw.trim();
    if text.is_empty() {
        return Ok(None);
    }
    let invalid = || ProviderError::Invalid(format!("“{text}” is not a web address."));
    if text.len() > MAX_URL {
        return Err(invalid());
    }
    let has_scheme = text.split_once("://").is_some_and(|(scheme, _)| {
        scheme.bytes().next().is_some_and(|b| b.is_ascii_alphabetic())
            && scheme.bytes().all(|b| b.is_ascii_alphanumeric() || b"+.-".contains(&b))
    });
    let candidate = if has_scheme {
        text.to_owned()
    } else if text.starts_with(':') {
        format!("http://127.0.0.1{text}")
    } else {
        format!("http://{text}")
    };
    let mut url = Url::parse(&candidate).map_err(|_| invalid())?;
    if !matches!(url.scheme(), "http" | "https") {
        return Err(ProviderError::Invalid("The address must start with http or https.".into()));
    }
    if !url.username().is_empty() || url.password().is_some() {
        return Err(ProviderError::Invalid("Put the key in its own field, not in the address.".into()));
    }
    if url.query().is_some() || url.fragment().is_some() {
        return Err(ProviderError::Invalid("Give the address without ? or # parts.".into()));
    }
    if matches!(url.host_str(), Some("0.0.0.0" | "[::]")) {
        url.set_host(Some("127.0.0.1")).map_err(|_| invalid())?;
    }
    if !has_scheme
        && url.port().is_none()
        && let Some(port) = default_port
    {
        url.set_port(Some(port)).map_err(|()| invalid())?;
    }
    let path = url.path().trim_end_matches('/');
    let path = path.strip_suffix("/v1").or_else(|| path.strip_suffix("/V1")).unwrap_or(path).trim_end_matches('/');
    Ok(Some(format!("{}{path}", url.origin().ascii_serialization())))
}

/// A key may go over plain http only to this computer (Scarlet `canSendCustomKey`).
pub(crate) fn can_send_key(address: &str) -> bool {
    let Ok(url) = Url::parse(address) else { return false };
    match (url.scheme(), Host::of(&url)) {
        ("https", Some(_)) => true,
        ("http", Some(Host::Name(name))) => name == "localhost",
        ("http", Some(Host::Ip(ip))) => ip.is_loopback(),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::providers::view::{CustomPatch, KeyedPatch, LocalPatch, UrlPatch};

    #[test]
    fn addresses_take_the_agent_hosts_form() {
        let ok = |raw: &str, port| clean_url(raw, port).unwrap();
        assert_eq!(ok("http://gpu:8000/v1/", None).as_deref(), Some("http://gpu:8000"));
        assert_eq!(ok("gpu:8000", None).as_deref(), Some("http://gpu:8000"));
        assert_eq!(ok("gpu", Some(OLLAMA_PORT)).as_deref(), Some("http://gpu:11434"));
        assert_eq!(ok("http://gpu", Some(OLLAMA_PORT)).as_deref(), Some("http://gpu"));
        assert_eq!(ok(":1234", None).as_deref(), Some("http://127.0.0.1:1234"));
        assert_eq!(ok("http://0.0.0.0:11434", None).as_deref(), Some("http://127.0.0.1:11434"));
        assert_eq!(ok("https://gw.example.com/anthropic/", None).as_deref(), Some("https://gw.example.com/anthropic"));
        assert_eq!(ok("  ", None), None);
        for bad in ["ftp://x", "http://user:pw@gpu:8000", "http://gpu:8000/?key=1", "http://[nope"] {
            assert!(clean_url(bad, None).is_err(), "{bad}");
        }
    }

    #[test]
    fn keys_and_models_are_one_safe_line() {
        assert!(clean_key("sk-ant-abc").unwrap().is_some());
        assert!(clean_key("").unwrap().is_none());
        assert!(clean_key("two words").is_err());
        assert!(clean_key("line\nbreak").is_err());
        assert_eq!(clean_model("qwen/qwen3:32b").unwrap().as_deref(), Some("qwen/qwen3:32b"));
        assert!(clean_model("-rf").is_err());
        assert!(clean_model("a b").is_err());
        assert!(clean_model("$(id)").is_err());
    }

    #[test]
    fn a_custom_key_goes_only_over_https_or_to_this_computer() {
        assert!(can_send_key("https://gw.example.com"));
        assert!(can_send_key("http://127.0.0.1:4000"));
        assert!(can_send_key("http://localhost:4000"));
        assert!(!can_send_key("http://gpu:8000"));
        let base = AiConfig::default();
        let over_http = AssistantPatch {
            custom: Some(CustomPatch { url: Some("http://gpu:8000".into()), key: Some("k".into()), enabled: None }),
            ..AssistantPatch::default()
        };
        assert!(matches!(base.patched(over_http), Err(ProviderError::Invalid(_))));
    }

    #[test]
    fn setting_an_address_or_key_turns_it_on_and_removing_turns_it_off() {
        let on = AiConfig::default()
            .patched(AssistantPatch {
                local: Some(LocalPatch { url: Some("gpu:8000".into()), ..LocalPatch::default() }),
                ollama: Some(UrlPatch { url: Some("gpu".into()), enabled: None }),
                openrouter: Some(KeyedPatch { key: Some("or-key".into()), enabled: None }),
                ..AssistantPatch::default()
            })
            .unwrap();
        assert!(on.local.enabled && on.ollama.enabled && on.openrouter.enabled);
        let off = on
            .patched(AssistantPatch {
                local: Some(LocalPatch { url: Some(String::new()), ..LocalPatch::default() }),
                openrouter: Some(KeyedPatch { key: Some(String::new()), enabled: None }),
                ..AssistantPatch::default()
            })
            .unwrap();
        assert!(!off.local.enabled && !off.openrouter.enabled && off.ollama.enabled);
    }

    #[test]
    fn a_saved_custom_key_does_not_follow_a_new_address() {
        let custom = |url: Option<&str>, key: Option<&str>| AssistantPatch {
            custom: Some(CustomPatch { url: url.map(Into::into), key: key.map(Into::into), enabled: None }),
            ..AssistantPatch::default()
        };
        let key = |config: &AiConfig| config.custom.key.as_ref().map(|k| k.expose().to_owned());
        let saved = AiConfig::default().patched(custom(Some("https://a.example"), Some("k"))).unwrap();
        let moved = |url| key(&saved.patched(custom(Some(url), None)).unwrap());
        // The same address, however it is typed, keeps the key.
        assert_eq!(moved("https://a.example/v1/").as_deref(), Some("k"));
        assert_eq!(moved("https://b.example"), None);
        assert_eq!(moved(""), None);
        // Also to a plain http address, which a kept key would have refused.
        assert_eq!(moved("http://gpu:8000"), None);
        let with_key = saved.patched(custom(Some("https://b.example"), Some("k2"))).unwrap();
        assert_eq!(key(&with_key).as_deref(), Some("k2"));
        // A key saved before any address was not saved with the first one.
        let loose = AiConfig::default().patched(custom(None, Some("k"))).unwrap();
        assert_eq!(key(&loose.patched(custom(Some("https://b.example"), None)).unwrap()), None);
    }

    #[test]
    fn a_provider_cannot_be_on_without_what_it_needs() {
        let patch = AssistantPatch {
            openrouter: Some(KeyedPatch { key: None, enabled: Some(true) }),
            ..AssistantPatch::default()
        };
        assert!(AiConfig::default().patched(patch).is_err());
    }

    #[test]
    fn text_is_always_an_input() {
        let config = AiConfig::default()
            .patched(AssistantPatch {
                local: Some(LocalPatch {
                    url: Some("gpu:8000".into()),
                    inputs: Some(vec![ModelInput::Image]),
                    ..LocalPatch::default()
                }),
                ..AssistantPatch::default()
            })
            .unwrap();
        assert_eq!(config.local.inputs, [ModelInput::Text, ModelInput::Image]);
    }

    #[test]
    fn the_environment_seeds_the_local_model() {
        let seed = Seed {
            local_url: Some("http://gpu:8000/v1".into()),
            local_inputs: vec!["text".into(), "image".into()],
            anthropic_key: None,
        };
        let config = AiConfig::seeded(&seed);
        assert_eq!(config.local.url.as_deref(), Some("http://gpu:8000"));
        assert!(config.local.enabled);
        assert_eq!(config.local.inputs, [ModelInput::Text, ModelInput::Image]);
        assert_eq!(AiConfig::seeded(&Seed::default()).local, LocalConfig::default());
    }

    #[test]
    fn an_anthropic_key_from_the_environment_runs_claude_on_the_key() {
        let seed = Seed { anthropic_key: Some(Secret::new(" sk-ant-test ")), ..Seed::default() };
        let config = AiConfig::seeded(&seed);
        assert_eq!(config.anthropic_key().map(Secret::expose), Some("sk-ant-test"));
        assert_eq!(config.saved_anthropic_key, None, "a save must not write the environment's key down");
        assert_eq!(config.claude.uses, ClaudeAuth::ApiKey);
        assert!(!format!("{config:?}").contains("sk-ant-test"));
        assert_eq!(AiConfig::seeded(&Seed::default()).claude.uses, ClaudeAuth::Subscription);
    }

    #[test]
    fn keys_never_show_in_debug_output() {
        let config = AiConfig::default()
            .patched(AssistantPatch {
                anthropic: Some(crate::providers::view::KeyPatch { key: Some("sk-ant-secret".into()) }),
                ..AssistantPatch::default()
            })
            .unwrap();
        assert!(!format!("{config:?}").contains("sk-ant-secret"));
    }
}
