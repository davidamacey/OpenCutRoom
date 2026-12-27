//! What a service of the suite can do now, ability by ability, with the reason in words for each one it cannot.

use serde::Serialize;

/// One thing a service can do.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, utoipa::ToSchema)]
pub struct AbilityState {
    /// A stable name, such as `words` or `clean`.
    pub name: &'static str,
    /// It can be used now.
    pub ready: bool,
    /// Why it cannot, as a sentence for the user. Set exactly when it is not ready.
    pub reason: Option<String>,
}

impl AbilityState {
    /// An ability that can be used now.
    #[must_use]
    pub fn ready(name: &'static str) -> Self {
        Self { name, ready: true, reason: None }
    }

    /// An ability that is missing, and why.
    #[must_use]
    pub fn missing(name: &'static str, reason: impl Into<String>) -> Self {
        Self { name, ready: false, reason: Some(reason.into()) }
    }
}

/// What a check of a service found.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, utoipa::ToSchema)]
pub struct ServiceState {
    /// It answered at its address.
    pub reached: bool,
    /// Whether it took the key; `None` when that is not known.
    pub key_accepted: Option<bool>,
    /// Its version, when it says one.
    pub version: Option<String>,
    /// Every ability the app uses, in a fixed order.
    pub abilities: Vec<AbilityState>,
}

impl ServiceState {
    /// A service of which nothing is known, for this reason; each of `abilities` is missing.
    #[must_use]
    pub fn unknown(abilities: impl IntoIterator<Item = &'static str>, reason: &str) -> Self {
        let abilities = abilities.into_iter().map(|name| AbilityState::missing(name, reason)).collect();
        Self { reached: false, key_accepted: None, version: None, abilities }
    }
}
