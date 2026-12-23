//! Connectors to the Open* suite.
//!
//! `OpenProcessor`: list libraries, albums, memories, moments and named people. Privacy rules (plan and CLAUDE.md):
//! place names only, never coordinates; only people a person has named.

mod error;
pub mod op;
pub mod privacy;

pub use error::SuiteError;
pub use op::{OpClient, OpConfig};
