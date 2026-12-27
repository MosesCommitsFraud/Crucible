//! Threads, turns and requests as pure state machines: an input goes in, events and effects come out.
//!
//! The daemon stores the events and effects together, applies the events with [`State::apply`] and then
//! carries out the effects. Clients apply the same events to the same [`State`].

mod conversation;
mod decide;
mod parts;
mod provider;
mod state;

pub use conversation::{cut, fold, shorten, shorten_item};
pub use decide::{Context, Decision, Effect, Goals, Input, can_go_on};
pub use parts::{Parts, join};
pub use provider::{Ended, ProviderEvent};
pub use state::{CutShort, Resting, State, append};

#[cfg(test)]
mod tests;
