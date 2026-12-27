//! Supervises Scarlet's engine and assistant host, a small typed client for the engine routes cutroom calls, and the
//! `cutroom transcribe` adapter.
//!
//! - [`supervisor`]: the engine (`serve --solo`), its ready line and its tokens, restarts and the graceful stop.
//! - [`agent`]: the assistant host (`apps/agent`): connect, start, restart on change.
//! - [`skills`]: the merged skills folder for `SCARLET_SKILLS_SEED`.
//! - [`launch`]: both launch descriptions from `cutroom_core::Config`.
//! - [`client`]: typed calls to the engine routes `cutroom` uses.
//! - [`forward`]: streaming HTTP forwarding for proxies.
//! - [`music_fit`]: a song cut on its bars to a length.
//! - [`exports`]: the film export and Final Cut handoff jobs and their routes.
//! - [`providers`]: the assistant's model providers, Claude sign-in and the privacy default.

#![forbid(unsafe_code)]

pub mod agent;
pub mod client;
pub mod exports;
pub mod forward;
pub mod launch;
pub mod music_fit;
mod process;
pub mod providers;
pub mod reel_check;
pub mod skills;
pub mod supervisor;
pub mod transcribe;

pub use agent::{AgentHandle, AgentLaunch, AgentStatus};
pub use client::{ClientError, EngineClient};
pub use process::Backoff;
pub use supervisor::{EngineHandle, EngineLaunch, EngineReady, EngineStatus};
