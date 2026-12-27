//! The JSON the settings page reads and sends on `/api/assistant`. No key or token is ever in a view: only whether
//! one is saved (`key_set`, `token_set`).
//!
//! `GET /api/assistant` → [`AssistantView`]. `PATCH /api/assistant` takes an [`AssistantPatch`] and answers the new
//! [`AssistantView`]. `POST /api/assistant/check` takes a [`CheckRequest`] and answers a [`ProviderCheck`].
//! `POST /api/assistant/claude-login` takes a [`super::LoginAction`] and answers `LoginView | null`.

use std::collections::BTreeMap;

use cutroom_core::Secret;
use serde::{Deserialize, Deserializer, Serialize};
use utoipa::ToSchema;

use super::config::{AgentId, ClaudeAuth, HaikuCompaction, ModelChoice, ModelInput};
use super::detect::{CliId, SignInKind};
use super::login::LoginView;
use super::privacy::DefaultReason;

/// Everything the settings page shows about the assistant's models.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, ToSchema)]
pub struct AssistantView {
    /// Claude Code: the subscription sign-in, a subscription token, or the API key.
    pub claude: ClaudeView,
    /// The Anthropic API key Claude Code uses when `claude.uses` is `api_key`.
    pub anthropic: KeyView,
    /// `OpenRouter`, run through Claude Code.
    pub openrouter: OpenRouterView,
    /// A model on the owner's own hardware with an Anthropic-style API (for example vLLM), offered to the assistant
    /// as LM Studio.
    pub local: LocalView,
    /// An Ollama server.
    pub ollama: OllamaView,
    /// Any other server or gateway that speaks Anthropic's API.
    pub custom: CustomView,
    /// The agent programs found on this computer, with versions.
    pub clis: Vec<CliView>,
    /// The model new requests use when nobody picks one.
    pub default_model: DefaultView,
    /// True in the desktop app: Claude Code uses the owner's own sign-in, and their own programs are found.
    pub desktop: bool,
}

/// Claude Code's state.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, ToSchema)]
pub struct ClaudeView {
    /// Claude Code was found.
    pub installed: bool,
    /// Its version.
    pub version: Option<String>,
    /// `claude auth status` says it is signed in (with the subscription sign-in or the saved token).
    pub signed_in: bool,
    /// How it is signed in, when it is.
    pub signed_in_with: Option<SignInKind>,
    /// The subscription's plan as Claude Code names it (`pro`, `max`, ...).
    pub plan: Option<String>,
    /// What the assistant runs Claude Code with: the subscription, or the API key.
    pub uses: ClaudeAuth,
    /// A subscription token from `claude setup-token` is saved.
    pub token_set: bool,
    /// Sessions are compacted once they hold this many tokens; `None` leaves it to Claude Code.
    pub compact_tokens: Option<u32>,
    /// When Haiku 5.5 sessions are compacted.
    pub haiku_compaction: HaikuCompaction,
    /// The sign-in under way or last finished, if any.
    pub login: Option<LoginView>,
}

/// A provider that takes only a key.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, ToSchema)]
pub struct KeyView {
    /// A key is in use: the saved one, or the server's environment's.
    pub key_set: bool,
    /// The key in use comes from `ANTHROPIC_API_KEY` on the server, not from a save here.
    pub from_env: bool,
}

/// `OpenRouter`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, ToSchema)]
pub struct OpenRouterView {
    /// A key is saved.
    pub key_set: bool,
    /// Offered to the assistant.
    pub enabled: bool,
}

/// The local model.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, ToSchema)]
pub struct LocalView {
    /// Its address, without `/v1`.
    pub url: Option<String>,
    /// The model id to use; `None` leaves the choice to the chat.
    pub model: Option<String>,
    /// What a model without inputs of its own takes: always `text`, `image` when it can look at frames, `audio` when
    /// it can hear.
    pub inputs: Vec<ModelInput>,
    /// Offered to the assistant.
    pub enabled: bool,
    /// The context of a model without a size of its own, in tokens. `None` is unknown: Claude Code then assumes
    /// 1000000 for a model id it doesn't recognise.
    pub context_tokens: Option<u32>,
    /// Sessions are compacted once they hold this many tokens; `None` leaves it to Claude Code.
    pub compact_tokens: Option<u32>,
    /// The models with settings of their own, by id.
    pub models: BTreeMap<String, LocalModelSettings>,
}

/// What one model of the local server has of its own; what it leaves out is the server's.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(default)]
pub struct LocalModelSettings {
    /// The context the server gives this model, in tokens.
    pub context_tokens: Option<u32>,
    /// What this model takes, whatever the server lists.
    pub inputs: Option<Vec<ModelInput>>,
}

/// A change to one model's own settings.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct LocalModelPatch {
    /// The context the server gives this model, in tokens; 0 removes it.
    pub context_tokens: Option<u32>,
    /// What this model takes; `text` is always added, and an empty list removes it.
    pub inputs: Option<Vec<ModelInput>>,
}

/// Ollama.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, ToSchema)]
pub struct OllamaView {
    /// Its address; `None` means Ollama's own default on this computer.
    pub url: Option<String>,
    /// Offered to the assistant.
    pub enabled: bool,
}

/// A custom Anthropic-style endpoint.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, ToSchema)]
pub struct CustomView {
    /// Its address.
    pub url: Option<String>,
    /// A key is saved.
    pub key_set: bool,
    /// Offered to the assistant.
    pub enabled: bool,
}

/// One agent program.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, ToSchema)]
pub struct CliView {
    /// Which program.
    pub id: CliId,
    /// Found on this computer.
    pub installed: bool,
    /// Its version.
    pub version: Option<String>,
    /// Shipped in the Docker image (only Claude Code is).
    pub bundled: bool,
}

/// The default model and why it is the default.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, ToSchema)]
pub struct DefaultView {
    /// The model new requests use; `None` when nothing is set up.
    pub choice: Option<ModelChoice>,
    /// Why: the owner picked it, a local model is set, only a cloud model is set up, or nothing is.
    pub reason: DefaultReason,
    /// The owner's own pick, if any (it wins over every rule).
    pub owner_choice: Option<ModelChoice>,
    /// Whether `choice` runs on the owner's own hardware.
    pub local: bool,
    /// The agents set up and ready to be picked, local ones first.
    pub options: Vec<DefaultOption>,
}

/// An agent the owner can pick as the default.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, ToSchema)]
pub struct DefaultOption {
    /// The agent.
    pub agent: AgentId,
    /// It runs on the owner's own hardware or network.
    pub local: bool,
    /// The model the settings name for it, if any (the local model's id).
    pub model: Option<String>,
}

/// A change to the providers. Every part is optional; a key is sent to set it and `""` removes it. An address or
/// key that is set turns its provider on unless `enabled` says otherwise; an address that is removed turns it off.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct AssistantPatch {
    /// Claude Code.
    pub claude: Option<ClaudePatch>,
    /// The Anthropic API key.
    pub anthropic: Option<KeyPatch>,
    /// `OpenRouter`.
    pub openrouter: Option<KeyedPatch>,
    /// The local model.
    pub local: Option<LocalPatch>,
    /// Ollama.
    pub ollama: Option<UrlPatch>,
    /// The custom endpoint.
    pub custom: Option<CustomPatch>,
    /// The owner's default model; `null` clears the pick so the privacy rule chooses again.
    #[serde(default, deserialize_with = "present")]
    #[schema(value_type = Option<ModelChoice>)]
    pub default_model: Option<Option<ModelChoice>>,
}

/// A change to Claude Code's settings.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct ClaudePatch {
    /// Run with the subscription or with the API key.
    pub uses: Option<ClaudeAuth>,
    /// A subscription token from `claude setup-token`; `""` removes it.
    pub token: Option<String>,
    /// Compact a session once it holds this many tokens, at least 100000; 0 leaves it to Claude Code.
    pub compact_tokens: Option<u32>,
    /// When to compact Haiku 5.5 sessions; other models keep `compact_tokens`.
    pub haiku_compaction: Option<HaikuCompaction>,
}

/// A change to a key.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct KeyPatch {
    /// The key; `""` removes it.
    pub key: Option<String>,
}

/// A change to a provider with a key and a switch.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct KeyedPatch {
    /// The key; `""` removes it.
    pub key: Option<String>,
    /// Offer it to the assistant.
    pub enabled: Option<bool>,
}

/// A change to a provider with an address and a switch.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct UrlPatch {
    /// The address; `""` removes it.
    pub url: Option<String>,
    /// Offer it to the assistant.
    pub enabled: Option<bool>,
}

/// A change to the local model.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct LocalPatch {
    /// The address; `""` removes it.
    pub url: Option<String>,
    /// The model id; `""` leaves the choice to the chat.
    pub model: Option<String>,
    /// What a model without inputs of its own takes; `text` is always added.
    pub inputs: Option<Vec<ModelInput>>,
    /// Offer it to the assistant.
    pub enabled: Option<bool>,
    /// The context of a model without a size of its own, in tokens; 0 removes it. A new address removes it, and every
    /// model's own settings.
    pub context_tokens: Option<u32>,
    /// Compact a session once it holds this many tokens, at least 100000; 0 leaves it to Claude Code.
    pub compact_tokens: Option<u32>,
    /// Changes to single models' own settings, by model id.
    pub models: Option<BTreeMap<String, LocalModelPatch>>,
}

/// A change to the custom endpoint.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct CustomPatch {
    /// The address; `""` removes it.
    pub url: Option<String>,
    /// The key; `""` removes it.
    pub key: Option<String>,
    /// Offer it to the assistant.
    pub enabled: Option<bool>,
}

/// Which provider to test.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum ProviderId {
    /// Claude Code's sign-in (`claude auth status`).
    Claude,
    /// The Anthropic API key.
    Anthropic,
    /// `OpenRouter`.
    Openrouter,
    /// The local model.
    Local,
    /// Ollama.
    Ollama,
    /// The custom endpoint.
    Custom,
}

/// `POST /api/assistant/check`: a provider and the values typed on its card, tested without saving them. A value
/// left out is the saved one; `""` means none.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct CheckRequest {
    /// The provider to test.
    pub provider: ProviderId,
    /// The address as typed (local model, Ollama and custom endpoint).
    #[serde(default)]
    pub url: Option<String>,
    /// The key as typed (Anthropic, `OpenRouter` and custom endpoint). Without one, a saved key is used only for the
    /// address it was saved with.
    #[serde(default)]
    #[schema(value_type = Option<String>)]
    pub key: Option<Secret>,
}

impl From<ProviderId> for CheckRequest {
    /// A test of what is saved.
    fn from(provider: ProviderId) -> Self {
        Self { provider, url: None, key: None }
    }
}

/// What a test of one provider found.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, ToSchema)]
pub struct ProviderCheck {
    /// The provider tested.
    pub provider: ProviderId,
    /// It is set up (an address or a key is saved, or Claude Code is installed).
    pub configured: bool,
    /// It answered.
    pub reachable: bool,
    /// It took the key or sign-in; `None` when it has none to take.
    pub signed_in: Option<bool>,
    /// The models it offers (at most [`super::check::MAX_MODELS`]).
    pub models: Vec<ModelInfo>,
    /// What went wrong, in plain words.
    pub message: Option<String>,
}

/// One model a provider offers.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, ToSchema)]
pub struct ModelInfo {
    /// The id the assistant is given.
    pub id: String,
    /// A display name, when the provider has one.
    pub label: Option<String>,
    /// What it takes, when the provider says.
    pub inputs: Vec<ModelInput>,
    /// The context the server gives it, in tokens, when it says (vLLM's `max_model_len`); `None` is unknown.
    pub context_tokens: Option<u32>,
}

/// A field that is present, `null` included, is `Some`; absent is `None` (through `#[serde(default)]`).
fn present<'de, D, T>(deserializer: D) -> Result<Option<T>, D::Error>
where
    D: Deserializer<'de>,
    T: Deserialize<'de>,
{
    T::deserialize(deserializer).map(Some)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_model_tells_absent_from_null() {
        let absent: AssistantPatch = serde_json::from_str("{}").unwrap();
        assert_eq!(absent.default_model, None);
        let cleared: AssistantPatch = serde_json::from_str(r#"{"default_model":null}"#).unwrap();
        assert_eq!(cleared.default_model, Some(None));
        let picked: AssistantPatch =
            serde_json::from_str(r#"{"default_model":{"agent":"claude","model":"opus"}}"#).unwrap();
        assert_eq!(
            picked.default_model,
            Some(Some(ModelChoice { agent: AgentId::Claude, model: Some("opus".into()) }))
        );
    }

    #[test]
    fn unknown_fields_are_refused() {
        assert!(serde_json::from_str::<AssistantPatch>(r#"{"anthropic":{"apiKey":"x"}}"#).is_err());
    }

    #[test]
    fn the_first_settings_page_patch_still_reads() {
        let patch: AssistantPatch =
            serde_json::from_str(r#"{"local":{"url":"http://gpu:8000","inputs":["text","image"]}}"#).unwrap();
        let local = patch.local.unwrap();
        assert_eq!(local.url.as_deref(), Some("http://gpu:8000"));
        assert_eq!(local.inputs, Some(vec![ModelInput::Text, ModelInput::Image]));
    }
}
