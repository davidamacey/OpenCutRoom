//! The domain crates, wired to [`AppState`](crate::state::AppState): each submodule implements one crate's state
//! trait and registers its job kinds.

pub mod cues;
#[cfg(test)]
mod edit_room;
pub mod exports;
pub mod generation;
pub mod masks;
pub mod music;
pub mod music_fit;
pub mod op_write;
pub mod overview;
pub mod reel;
pub mod smooth;
pub mod sound;
pub mod suite;
pub mod tools;
pub mod voice;

/// Registers every job kind of every domain crate.
pub fn register_jobs(jobs: &cutroom_core::Jobs) {
    generation::register(jobs);
    suite::register(jobs);
    music::register(jobs);
    music_fit::register(jobs);
    op_write::register(jobs);
    exports::register(jobs);
    voice::register(jobs);
    smooth::register(jobs);
    sound::register(jobs);
    crate::speakers::register(jobs);
    masks::register(jobs);
}
