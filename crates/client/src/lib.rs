//! Connection to the Crucible daemon that survives interruptions.

mod client;
pub mod connection;
mod launch;
#[cfg(windows)]
mod owner;
mod profile;
pub mod transport;

pub use client::{Client, ClientError, Sink, Update, Watching};
pub use launch::launch;
pub use profile::Profile;
