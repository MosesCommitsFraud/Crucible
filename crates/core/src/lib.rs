//! Threads, turns and requests as pure state machines: an input goes in, events and effects come out.
//!
//! The daemon stores the events and effects together, applies the events with [`State::apply`] and then
//! carries out the effects. Clients apply the same events to the same [`State`].

mod conversation;
mod decide;
mod provider;
mod state;

pub use conversation::fold;
pub use decide::{Context, Decision, Effect, Input};
pub use provider::{Ended, ProviderEvent};
pub use state::{CLEANED_AFTER, SETTLED_AFTER, State, append};

#[cfg(test)]
mod tests;
