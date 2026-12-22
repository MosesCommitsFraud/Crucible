//! What an agent works toward on its own, and the message that says so.

use serde::{Deserialize, Serialize};

/// Sets, stops or resumes what an agent works toward, where its provider can do that.
pub const GOAL: &str = "/goal";
/// The answer to it in a thread that has none.
pub const NO_GOAL: &str = "No goal is set.";

/// What an agent works toward until it is reached, over as many answers as that takes.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Goal {
    pub objective: String,
    pub state: GoalState,
    /// What it took so far, as far as the provider says so.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tokens: Option<u64>,
    /// How many tokens it may take.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub budget: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub seconds: Option<u64>,
    /// How often the provider looked whether it is reached.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub checks: Option<u64>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GoalState {
    Active,
    Paused,
    /// The agent cannot go on without the user.
    Blocked,
    UsageLimited,
    BudgetLimited,
    Complete,
    #[serde(other)]
    Unknown,
}

/// What a message wants of the goal.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum GoalWish {
    Show,
    Clear,
    Pause,
    Resume,
    Set(String),
}

impl GoalWish {
    pub fn read(text: &str) -> Option<Self> {
        let rest = text.trim().strip_prefix(GOAL)?;
        if rest.starts_with(|it: char| !it.is_whitespace()) {
            return None;
        }
        let said = rest.trim();
        Some(match said.to_lowercase().as_str() {
            // It cannot be changed, and the word is no goal.
            "" | "edit" => Self::Show,
            "clear" => Self::Clear,
            "pause" => Self::Pause,
            "resume" => Self::Resume,
            _ => Self::Set(said.to_owned()),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_message_that_begins_with_the_command_is_about_the_goal() {
        let read = GoalWish::read;
        assert_eq!(read(" /goal \n"), Some(GoalWish::Show));
        assert_eq!(read("/goal Clear"), Some(GoalWish::Clear));
        assert_eq!(read("/goal pause"), Some(GoalWish::Pause));
        assert_eq!(read("/goal resume"), Some(GoalWish::Resume));
        assert_eq!(read("/goal make all\ntests pass"), Some(GoalWish::Set("make all\ntests pass".into())));
        assert_eq!(read("/goals"), None);
        assert_eq!(read("what is /goal"), None);
    }
}
