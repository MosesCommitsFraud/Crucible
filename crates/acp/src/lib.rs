//! Agents that speak the [Agent Client Protocol](https://agentclientprotocol.com) over their own input and
//! output. What differs between them is in [`Agent`]; the adapter of each starts the program.

pub mod tools;
mod translate;

pub use translate::{Agent, Translator, checklist};
