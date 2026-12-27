//! Which model new requests use when nobody picks one (plan §1 privacy rule): the owner's own pick always; else a
//! local model when one is set, so footage stays on the owner's hardware; a cloud model only when nothing local is
//! set up. A cloud model is never the default while a local one is set, unless the owner picked it.

use serde::Serialize;
use utoipa::ToSchema;

use cutroom_core::net::is_local_address;

use super::config::{AgentId, AiConfig, ClaudeAuth, ModelChoice};
use super::view::DefaultOption;

/// Why the default is what it is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum DefaultReason {
    /// The owner picked it.
    Owner,
    /// A local model is set up.
    Local,
    /// Only a cloud model is set up.
    Cloud,
    /// Nothing is set up.
    None,
}

/// Whether `agent` runs on the owner's own hardware or network with these settings.
pub(crate) fn is_local(agent: AgentId, config: &AiConfig) -> bool {
    match agent {
        AgentId::Lmstudio | AgentId::Ollama => true,
        AgentId::Custom => config.custom.url.as_deref().is_some_and(is_local_address),
        AgentId::Claude | AgentId::Codex | AgentId::Gemini | AgentId::Opencode | AgentId::Openrouter => false,
    }
}

/// The default model and why. `claude_ready` says whether Claude Code is installed and signed in (or has its key).
pub(crate) fn default_model(config: &AiConfig, claude_ready: bool) -> (Option<ModelChoice>, DefaultReason) {
    if let Some(choice) = &config.default_model {
        return (Some(choice.clone()), DefaultReason::Owner);
    }
    if config.local.enabled && config.local.url.is_some() {
        return (
            Some(ModelChoice { agent: AgentId::Lmstudio, model: config.local.model.clone() }),
            DefaultReason::Local,
        );
    }
    if config.ollama.enabled {
        return (Some(ModelChoice { agent: AgentId::Ollama, model: None }), DefaultReason::Local);
    }
    if config.custom.enabled && is_local(AgentId::Custom, config) {
        return (Some(ModelChoice { agent: AgentId::Custom, model: None }), DefaultReason::Local);
    }
    if claude_ready {
        return (Some(ModelChoice { agent: AgentId::Claude, model: None }), DefaultReason::Cloud);
    }
    if config.openrouter.enabled && config.openrouter.key.is_some() {
        return (Some(ModelChoice { agent: AgentId::Openrouter, model: None }), DefaultReason::Cloud);
    }
    if config.custom.enabled && config.custom.url.is_some() {
        return (Some(ModelChoice { agent: AgentId::Custom, model: None }), DefaultReason::Cloud);
    }
    (None, DefaultReason::None)
}

/// The agents set up and ready, local ones first: what the owner can pick as the default.
pub(crate) fn options(config: &AiConfig, claude_ready: bool) -> Vec<DefaultOption> {
    let mut out = Vec::new();
    let mut add = |agent: AgentId, ready: bool, model: Option<String>| {
        if ready {
            out.push(DefaultOption { agent, local: is_local(agent, config), model });
        }
    };
    add(AgentId::Lmstudio, config.local.enabled && config.local.url.is_some(), config.local.model.clone());
    add(AgentId::Ollama, config.ollama.enabled, None);
    add(AgentId::Custom, config.custom.enabled && config.custom.url.is_some(), None);
    add(AgentId::Claude, claude_ready, None);
    add(AgentId::Openrouter, config.openrouter.enabled && config.openrouter.key.is_some(), None);
    out.sort_by_key(|o| !o.local);
    out
}

/// Whether Claude Code can run a request with these settings: signed in to the subscription, or set to the API key
/// and one is saved.
pub(crate) fn claude_ready(config: &AiConfig, installed: bool, signed_in: bool) -> bool {
    installed
        && match config.claude.uses {
            ClaudeAuth::Subscription => signed_in || config.claude.token.is_some(),
            ClaudeAuth::ApiKey => config.anthropic_key().is_some(),
        }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::providers::view::{AssistantPatch, CustomPatch, KeyedPatch, LocalPatch, UrlPatch};

    fn with(patch: AssistantPatch) -> AiConfig {
        AiConfig::default().patched(patch).unwrap()
    }

    fn local() -> AssistantPatch {
        AssistantPatch {
            local: Some(LocalPatch {
                url: Some("http://gpu:8000".into()),
                model: Some("glimmer".into()),
                ..LocalPatch::default()
            }),
            ..AssistantPatch::default()
        }
    }

    #[test]
    fn a_local_model_wins_over_a_signed_in_cloud_model() {
        let (choice, reason) = default_model(&with(local()), true);
        assert_eq!(choice, Some(ModelChoice { agent: AgentId::Lmstudio, model: Some("glimmer".into()) }));
        assert_eq!(reason, DefaultReason::Local);
    }

    #[test]
    fn ollama_counts_as_local() {
        let config = with(AssistantPatch {
            ollama: Some(UrlPatch { url: Some("gpu".into()), enabled: None }),
            openrouter: Some(KeyedPatch { key: Some("k".into()), enabled: None }),
            ..AssistantPatch::default()
        });
        assert_eq!(default_model(&config, true).0.map(|c| c.agent), Some(AgentId::Ollama));
    }

    #[test]
    fn the_owners_cloud_pick_stands_beside_a_local_model() {
        let mut patch = local();
        patch.default_model = Some(Some(ModelChoice { agent: AgentId::Claude, model: Some("opus".into()) }));
        let (choice, reason) = default_model(&with(patch), true);
        assert_eq!(choice.map(|c| c.agent), Some(AgentId::Claude));
        assert_eq!(reason, DefaultReason::Owner);
    }

    #[test]
    fn a_cloud_model_is_the_default_only_when_nothing_local_is_set() {
        assert_eq!(default_model(&AiConfig::default(), true).1, DefaultReason::Cloud);
        assert_eq!(default_model(&AiConfig::default(), false), (None, DefaultReason::None));
        let router = with(AssistantPatch {
            openrouter: Some(KeyedPatch { key: Some("k".into()), enabled: None }),
            ..AssistantPatch::default()
        });
        assert_eq!(default_model(&router, false).0.map(|c| c.agent), Some(AgentId::Openrouter));
    }

    #[test]
    fn a_custom_endpoint_is_local_only_on_this_network() {
        let on_lan = with(AssistantPatch {
            custom: Some(CustomPatch { url: Some("http://gateway:4000".into()), key: None, enabled: None }),
            ..AssistantPatch::default()
        });
        assert_eq!(
            default_model(&on_lan, true),
            (Some(ModelChoice { agent: AgentId::Custom, model: None }), DefaultReason::Local)
        );
        let hosted = with(AssistantPatch {
            custom: Some(CustomPatch { url: Some("https://gw.example.com".into()), key: None, enabled: None }),
            ..AssistantPatch::default()
        });
        assert_eq!(default_model(&hosted, true).0.map(|c| c.agent), Some(AgentId::Claude));
        assert!(!is_local(AgentId::Custom, &hosted));
    }

    #[test]
    fn options_list_what_is_ready_local_first() {
        let mut patch = local();
        patch.openrouter = Some(KeyedPatch { key: Some("k".into()), enabled: None });
        let agents: Vec<_> = options(&with(patch), true).into_iter().map(|o| (o.agent, o.local)).collect();
        assert_eq!(agents, [(AgentId::Lmstudio, true), (AgentId::Claude, false), (AgentId::Openrouter, false)]);
        assert_eq!(options(&AiConfig::default(), false), []);
    }

    #[test]
    fn claude_is_ready_with_what_it_is_set_to_use() {
        let config = AiConfig::default();
        assert!(claude_ready(&config, true, true));
        assert!(!claude_ready(&config, false, true));
        let key_mode = with(AssistantPatch {
            claude: Some(crate::providers::view::ClaudePatch { uses: Some(ClaudeAuth::ApiKey), ..Default::default() }),
            ..AssistantPatch::default()
        });
        assert!(!claude_ready(&key_mode, true, true));
    }
}
