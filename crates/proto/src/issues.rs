//! What a list of issues is asked for, and what there is to know about one beside what it says.

use serde::{Deserialize, Serialize};

use crate::{PullState, Time};

/// Which issues a list is asked for. Each part narrows it further.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(default)]
pub struct IssueQuery {
    /// Those that are closed, or those that are not. Without it both.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub closed: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub role: Option<IssueRole>,
    /// What the forge looks for in their texts.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub words: String,
    /// They have all of these.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub labels: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub assignee: Option<String>,
    /// What was made last comes first, instead of what was updated last.
    pub newest: bool,
}

impl IssueQuery {
    pub fn open() -> Self {
        Self { closed: Some(false), ..Self::default() }
    }

    /// Those that are open or closed, in the forge's own words.
    pub fn plain(closed: bool, words: &str) -> Self {
        Self { closed: Some(closed), words: words.trim().to_owned(), ..Self::default() }
    }
}

/// What whoever is signed in has to do with them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum IssueRole {
    Assigned,
    Author,
    Mentioned,
}

/// What the user may do with an issue.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct IssueCan {
    pub comment: bool,
    /// Close it and open it again.
    pub close: bool,
    /// Say when closing it that nobody will do it.
    pub reasons: bool,
    /// The same for one that there is already.
    pub duplicate: bool,
    /// Give it another title.
    pub rename: bool,
    /// Give it another description.
    pub describe: bool,
    /// Change its labels and who it is assigned to.
    pub give: bool,
}

/// What every daemon can, also one that does not say so.
impl Default for IssueCan {
    fn default() -> Self {
        Self {
            comment: true,
            close: true,
            reasons: true,
            duplicate: false,
            rename: true,
            describe: false,
            give: false,
        }
    }
}

/// A pull request that has to do with an issue.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct IssuePull {
    pub number: u64,
    pub title: String,
    pub url: String,
    /// Such as `owner/name`.
    pub repository: String,
    pub state: PullState,
    /// Its merge closes the issue.
    pub closes: bool,
}

/// Something that happened to an issue, apart from what was said.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct IssueEvent {
    pub kind: Happened,
    #[serde(default)]
    pub by: String,
    #[serde(default)]
    pub at: Time,
    /// The label, the person, the title or where it was mentioned. Empty if the forge does not say.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub what: String,
    /// The page of what mentioned it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Happened {
    Closed,
    Reopened,
    Labeled,
    Unlabeled,
    Assigned,
    Unassigned,
    Renamed,
    /// Another issue or a pull request mentions it.
    Referenced,
}
