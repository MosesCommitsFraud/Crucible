//! Which pull requests are looked for.

use serde::{Deserialize, Serialize};

/// Which pull requests of a project are wanted. One that says nothing wants all of them.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(default)]
pub struct PullQuery {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub which: Option<PullWhich>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub role: Option<PullRole>,
    /// What the forge looks for in their texts.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub words: String,
    pub traits: PullTraits,
    /// Also where their branches began and what they became. Their checks, and what only others would show, are left
    /// out then, or the forge would take too long.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub began: bool,
}

impl PullQuery {
    pub fn open() -> Self {
        Self { which: Some(PullWhich::Open), ..Self::default() }
    }

    pub fn ended() -> Self {
        Self { which: Some(PullWhich::Ended), ..Self::default() }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PullWhich {
    /// Those that wait, drafts among them.
    Open,
    /// Those that were merged or closed.
    Ended,
    Merged,
    /// Closed without a merge.
    Closed,
}

/// What whoever is signed in to the forge has to do with them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PullRole {
    Author,
    /// Their review is asked for.
    Reviewer,
}

/// What pull requests have to be like. A forge that cannot look for something leaves it to whoever asks.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(default)]
pub struct PullTraits {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub draft: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub review: Option<ReviewWanted>,
    /// Whether their checks pass or fail.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub passing: Option<bool>,
    /// A login, or `@me`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub author: Option<String>,
    /// They have one of each group.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub labels: Vec<Vec<String>>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub without: Vec<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReviewWanted {
    Approved,
    /// Somebody wants changes first.
    Refused,
    /// Somebody still must decide.
    Needed,
    None,
}

/// Whether a login stands for whoever is signed in.
pub fn is_me(login: &str) -> bool {
    login.trim_start_matches('@').eq_ignore_ascii_case("me")
}
