//! The `OpenTranscribe` engine, as every audio feature uses it: one client with one address and one key.
//!
//! - [`EngineConfig`] is how to reach it, from the settings; [`Engine::connect`] reads what it offers, and every call
//!   refuses with the engine's reason what it does not.
//! - Sound goes to the engine through a folder both mount and is removed after the call, however it ends.
//! - [`Engine::listen`] answers for a whole recording: who speaks when and what it sounds like, from one job
//!   ([`facts`]); [`Engine::words`] transcribes as a job, for a named client.
//! - [`check`] says what works now, for the settings page and setup.

mod abilities;
mod client;
mod config;
mod error;
pub mod facts;
mod files;
#[cfg(any(test, feature = "test-support"))]
pub mod fixtures;
mod jobs;
mod media;
pub mod proto;
mod speakers;
mod state;
#[cfg(test)]
mod tests;
mod words;

pub use abilities::Ability;
pub use client::Engine;
pub use config::{EngineConfig, Share};
pub use error::EngineError;
pub use media::{Loudness, Preset, Separation};
pub use speakers::{Recording, Turn};
pub use state::{AbilityState, ServiceState};
pub use words::Listening;

/// Reports progress (0 to 1) and the current step.
pub type Progress<'a> = &'a (dyn Fn(f64, &str) + Send + Sync);

/// What the engine can do now; `config` is `None` when no address is set.
pub async fn check(config: Option<&EngineConfig>) -> ServiceState {
    let connected = match config {
        Some(config) => Engine::connect(config).await,
        None => Err(EngineError::NotConfigured),
    };
    match connected {
        Ok(engine) => engine.state(),
        Err(error) => {
            let refused = matches!(error, EngineError::KeyRefused);
            let reached = refused || matches!(error, EngineError::Failed(_));
            let unknown = ServiceState::unknown(Ability::ALL.map(Ability::name), &error.to_string());
            ServiceState { reached, key_accepted: refused.then_some(false), ..unknown }
        }
    }
}
