//! The `OpenProcessor` HTTP client. Shapes and limits: the suite contract §1 (read from `OpenProcessor`'s source).

mod client;
pub(crate) mod pictures;
mod read;
pub mod wire;
pub mod write;

pub use client::{OpClient, OpConfig};
pub use read::{Filter, Original, Page, Quality};
