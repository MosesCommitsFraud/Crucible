//! Agents that speak the [Agent Client Protocol](https://agentclientprotocol.com) over their own input and
//! output. What differs between them is an [`Agent`].

mod added;
mod agent;
mod antigravity;
mod fx;
mod grok;
mod kiro;
mod options;
mod provider;
#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod replay;
pub mod rights;
pub mod tools;
mod translate;

pub use added::Added;
pub use agent::{Agent, Done, Lacking, News, Reply, Steering, Told, Whose, Wish};
pub use antigravity::KIND as ANTIGRAVITY;
pub use fx::KIND as FX;
pub use grok::KIND as GROK;
pub use kiro::KIND as KIRO;
pub use provider::{Kind, Speaker};
pub use translate::{Translator, checklist};
