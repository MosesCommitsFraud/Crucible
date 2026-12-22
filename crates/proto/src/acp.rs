//! Agents that speak the Agent Client Protocol and that the user added: from its registry, or by the command that
//! starts one.

use serde::{Deserialize, Serialize};

/// The provider of all of them.
pub const ACP: &str = "acp";

/// An agent of the registry that can be had on the daemon's computer.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct AcpListed {
    pub id: String,
    pub name: String,
    pub version: String,
    pub description: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub website: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub repository: Option<String>,
    pub form: AcpForm,
    /// Whether the user has added it already.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub added: bool,
}

/// How it gets here.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AcpForm {
    /// Built for this computer.
    #[default]
    Binary,
    /// A package of npm.
    Npx,
    /// A package for Python.
    Uvx,
}

/// Where the user has one from.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "from", rename_all = "snake_case")]
pub enum AcpSource {
    Registry {
        /// Its id there.
        agent: String,
        /// The way to sign in, where it is not the first one the agent handles by itself.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        method: Option<String>,
    },
    /// A program that is here already.
    Local { command: String, arguments: Vec<String> },
}

/// Whether an account the user names so can be told from others in files and settings.
pub fn is_account_id(id: &str) -> bool {
    let letters = |it: char| it.is_ascii_alphanumeric() || it == '-' || it == '_';
    id.starts_with(|it: char| it.is_ascii_alphabetic()) && id.len() <= 64 && id.chars().all(letters)
}
