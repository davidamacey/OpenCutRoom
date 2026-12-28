//! Connectors to the Open* suite.
//!
//! `OpenProcessor`: list libraries, albums, memories, moments and named people; pull picked originals into an
//! engine project; turn a memory's timeline or picked video moments into a timeline proposal. Privacy rules
//! (plan and CLAUDE.md): place names only, never coordinates; only people a person has named; footage moves only
//! when the owner picks it.
//!
//! The HTTP routes are [`router`], generic over [`SuiteState`], which the server implements.

pub mod audio;
pub mod cues;
mod error;
pub mod facts;
pub mod http;
pub mod ingest;
pub mod masks;
pub mod measure;
pub mod memory_job;
pub mod music;
mod net;
pub mod op;
pub mod overview;
mod played;
pub mod privacy;
pub mod pull;
mod sheet;
pub mod shots;
pub mod smooth;
mod timeline;
pub mod voice;

pub use error::SuiteError;
pub use facts::{FactsContext, FactsResult, run_facts};
pub use http::{PullAccepted, PullJob, SuiteLink, SuiteState, router};
pub use measure::{EngineReads, Tools};
pub use op::{OpClient, OpConfig};
pub use pull::{
    FailedItem, MomentRange, Progress, PullContext, PullEngine, PullRequest, PullResult, PulledItem, run_pull,
};
