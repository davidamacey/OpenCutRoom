//! The local model's settings: one server, what holds for every model it serves, and what one model has of its own
//! (its context size and inputs). Scarlet's agent host reads a model's own size before the server's
//! (`contextEnv`), and the modalities proxy lists a model's own inputs.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use super::ProviderError;
use super::config::{LEAST_COMPACT_TOKENS, ModelInput, clean_model, clean_tokens, clean_url, inputs};
use super::view::{LocalModelPatch, LocalModelSettings, LocalPatch};

/// Most models with settings of their own.
const MAX_MODELS_SET: usize = 100;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct LocalConfig {
    pub(crate) url: Option<String>,
    pub(crate) model: Option<String>,
    /// What a model without inputs of its own takes.
    pub(crate) inputs: Vec<ModelInput>,
    pub(crate) enabled: bool,
    /// The context of a model without a size of its own, which Claude Code can't know.
    pub(crate) context_tokens: Option<u32>,
    /// Compact a session sooner than the context makes it.
    pub(crate) compact_tokens: Option<u32>,
    /// By model id.
    pub(crate) models: BTreeMap<String, LocalModelSettings>,
}

impl Default for LocalConfig {
    fn default() -> Self {
        Self {
            url: None,
            model: None,
            inputs: vec![ModelInput::Text],
            enabled: false,
            context_tokens: None,
            compact_tokens: None,
            models: BTreeMap::new(),
        }
    }
}

impl LocalConfig {
    /// The local model after `patch`, or why the patch can't be taken.
    pub(super) fn patched(&self, patch: LocalPatch) -> Result<Self, ProviderError> {
        let mut next = self.clone();
        if let Some(url) = patch.url {
            next.url = clean_url(&url, None)?;
            next.enabled = next.url.is_some();
        }
        if let Some(model) = patch.model {
            next.model = clean_model(&model)?;
        }
        if let Some(list) = patch.inputs {
            next.inputs = inputs(&list);
        }
        if let Some(enabled) = patch.enabled {
            next.enabled = enabled;
        }
        // Another server holds other models and other amounts.
        if next.url != self.url {
            next.context_tokens = None;
            next.models.clear();
        }
        if let Some(tokens) = patch.context_tokens {
            next.context_tokens = clean_tokens(tokens, 1)?;
        }
        if let Some(tokens) = patch.compact_tokens {
            next.compact_tokens = clean_tokens(tokens, LEAST_COMPACT_TOKENS)?;
        }
        for (id, change) in patch.models.into_iter().flatten() {
            next.patch_model(&id, change)?;
        }
        if next.models.len() > MAX_MODELS_SET {
            return Err(ProviderError::Invalid(format!("Give at most {MAX_MODELS_SET} models their own settings.")));
        }
        Ok(next)
    }

    fn patch_model(&mut self, id: &str, change: LocalModelPatch) -> Result<(), ProviderError> {
        let id = clean_model(id)?.ok_or_else(|| ProviderError::Invalid("Name the model.".into()))?;
        let mut own = self.models.remove(&id).unwrap_or_default();
        if let Some(tokens) = change.context_tokens {
            own.context_tokens = clean_tokens(tokens, 1)?;
        }
        if let Some(list) = change.inputs {
            own.inputs = (!list.is_empty()).then(|| inputs(&list));
        }
        if own != LocalModelSettings::default() {
            self.models.insert(id, own);
        }
        Ok(())
    }
}
