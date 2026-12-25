//! Dictation: records the microphone and turns it into text on this computer.
//!
//! The engine is the prebuilt one of transcribe.cpp, the model Cohere Transcribe 2. Both are downloaded when they are
//! first asked for ([`store`]), and nothing else goes to the network. The engine runs in a process of its own
//! ([`worker`], started and watched by [`client`]), so that a crash in it or in a graphics driver never takes the
//! window down. What was recorded stays in memory and is neither written to disk nor logged.

pub mod catalog;
pub mod client;
mod fillers;
pub mod microphone;
mod native;
mod resample;
mod speech;
pub mod store;
pub mod worker;

pub use speech::join;

/// The reason given when Windows lacks what programs in C++ need.
pub const NO_RUNTIME: &str = "MSVCP140.dll is missing";
/// What the model hears, in samples a second.
pub const RATE: usize = 16_000;

/// The longest recording.
pub const LONGEST: std::time::Duration = std::time::Duration::from_secs(5 * 60);

/// Threads for the engine: half the cores, so that the window and everything else stay quick.
pub fn threads() -> usize {
    let cores = std::thread::available_parallelism().map_or(2, usize::from);
    (cores / 2).max(2).min(cores)
}
