//! The tool server: Open `WebUI` and the other suite apps see what `OpenCutRoom` is doing and start basic work, without
//! becoming an editor. See `docs/integrations/openwebui.md`.
//!
//! To mount it, the server implements [`ToolsHost`], keeps one [`Tools`] in its state, and merges two routers:
//! [`router`] outside the login (tool keys guard it) and [`key_router`] inside it (the owner manages keys there).

#![forbid(unsafe_code)]

mod admin;
mod engine;
mod error;
mod host;
mod keys;
mod limit;
mod routes;
mod service;
mod store;
mod text;
mod wire;

#[cfg(test)]
mod fixtures;

pub use admin::{CreateToolKey, ToolKeysApi, key_router};
pub use error::ToolError;
pub use host::{
    EngineEndpoint, FILM_JOB_KIND, FilmQuality, HostError, HostJob, JobState, LibraryFound, LibraryItem, LibrarySearch,
    ModelChoice, PULL_JOB_KIND, Tools, ToolsHost, public_url_from_env,
};
pub use keys::{KEY_PREFIX, KeyStore, MAX_KEYS, NewToolKey, Scope, ToolKey, ToolKeyPage};
pub use routes::{ToolsApi, router};
#[cfg(feature = "postgres")]
pub use store::PART;

#[cfg(test)]
mod tests;
