//! Configuration, typed errors, the store in `SQLite` or `PostgreSQL` (integer keys inside, UUIDs outside, keyset
//! paging) and durable jobs with bounded lanes.
//!
//! - [`Config`] is read once from `CUTROOM_*` variables ([`Config::from_env`]).
//! - [`Store`] owns the app's own data: a bounded pool, migrations, and one repository module per table and database.
//!   All SQL in `OpenCutRoom` lives in [`store`], except `cutroom-tools`' own store (its tool keys; plan §5).
//! - [`Instance`] keeps a second server off the same database.
//! - [`Jobs`] runs long work: a durable row per job, a bounded lane per kind, progress, cancel, and a restart that marks
//!   unfinished jobs failed. See [`jobs`] for the API other crates use to register their job bodies.

#![forbid(unsafe_code)]

pub mod clip;
pub mod config;
pub mod error;
#[cfg(all(unix, any(test, feature = "test-support")))]
pub mod fixtures;
pub mod id;
pub mod instance;
pub mod jobs;
pub mod net;
pub mod page;
pub mod paths;
pub mod place;
#[cfg(feature = "postgres")]
pub mod postgres;
pub mod settings;
pub mod store;
pub mod sweep;
mod time;

pub use config::{Config, DatabaseConfig, EngineProgram, Secret};
pub use error::{Error, Result};
pub use instance::Instance;
pub use jobs::{FailedPolls, Job, JobContext, JobFailure, JobFilter, JobKind, JobState, Jobs, Partial, Progress};
pub use page::{Page, PageRequest};
pub use settings::{Settings, SettingsPatch, SettingsView, SuiteConnection, SuiteService};
pub use store::Store;
pub use time::now_ms;
