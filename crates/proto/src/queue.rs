//! Pull requests that the daemon merges one after another.

use serde::{Deserialize, Serialize};

use crate::message::Failure;
use crate::model::{Merging, Pull, Time};

/// Those of a project, in the order in which they are merged. The first that is not merged yet is the one that is
/// worked on, and nothing goes on while it is stopped.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct MergeQueue {
    #[serde(default)]
    pub pulls: Vec<QueuedPull>,
    /// Each gets the newest commits of its base first, also where the server does not ask for that. So its checks run on
    /// what those before it changed.
    #[serde(default)]
    pub fresh: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct QueuedPull {
    pub number: u64,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub branch: String,
    #[serde(default)]
    pub base: String,
    /// The commit that is merged and no other: the one the user saw, or what the queue made of it.
    pub head: String,
    pub how: Merging,
    #[serde(default)]
    pub added: u64,
    #[serde(default)]
    pub removed: u64,
    /// How many commits it has, 0 as long as nobody knows.
    #[serde(default)]
    pub commits: u64,
    #[serde(default)]
    pub step: QueueStep,
    /// Since when it is at this step.
    #[serde(default)]
    pub since: Time,
    /// Why it is stopped.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stop: Option<QueueStop>,
    /// What the server said about that.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub failure: Option<Failure>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum QueueStep {
    /// Others come first.
    #[default]
    Waits,
    /// Its branch gets the newest commits of the base.
    Updates,
    /// Its checks run, or the server still works out whether it can be merged.
    Checks,
    Merges,
    Merged,
    /// The user has to do something. Those behind it wait.
    Stopped,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum QueueStop {
    /// Somebody else changed its branch after the user had seen it.
    Changed,
    Conflicts,
    /// A check failed.
    Checks,
    /// Reviews or something else that the server requires are missing.
    Blocked,
    /// It could not be brought up to date.
    Behind,
    Draft,
    /// It was closed without a merge.
    Closed,
    /// The server did not do it.
    #[serde(other)]
    Refused,
}

/// What a user does with the queue of a project.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum QueueAct {
    /// Puts an open one at the end, as it is seen.
    Add {
        pull: Box<Pull>,
        how: Merging,
        #[serde(default)]
        commits: u64,
    },
    /// Not while it is being merged.
    Remove {
        number: u64,
    },
    /// Puts it at this place among all of them.
    Move {
        number: u64,
        to: usize,
    },
    /// Goes on with one that was stopped, now with this commit.
    Retry {
        number: u64,
        head: String,
    },
    Fresh {
        on: bool,
    },
    /// Forgets those that are merged.
    Clear,
}
