//! The engine's contract, generated at build time from `proto/ot_engine/v1/engine.proto`: the copy of the file at the
//! commit in `proto/engine.pin`. Its header holds the versioning rules and the error model.

#![expect(
    clippy::allow_attributes,
    clippy::allow_attributes_without_reason,
    clippy::pedantic,
    unused_qualifications,
    reason = "the shapes prost and tonic generate"
)]

include!(concat!(env!("OUT_DIR"), "/ot_engine.v1.rs"));
