//! Generation providers with declared capabilities, the Hearth provider, and import of results into a project as takes.
//!
//! The server crate implements [`routes::GenState`] and merges [`routes::router`] under its login layer. Long work is a
//! [`jobs::GenJob`] the server's job system runs with [`jobs::run`].
#![forbid(unsafe_code)]

pub mod engine;
pub mod error;
pub mod gapfill;
pub mod hearth;
pub mod jobs;
pub mod library;
mod prompt;
pub mod provider;
pub mod routes;
pub mod sound;
pub mod takes;
#[cfg(test)]
mod testing;
