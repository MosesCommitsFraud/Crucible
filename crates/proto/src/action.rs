//! What the user keeps for a project to start with one press, such as its tests.

use serde::{Deserialize, Serialize};

/// What it is for, which only says how it looks.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ActionSign {
    Test,
    Lint,
    Configure,
    Build,
    Debug,
    #[default]
    #[serde(other)]
    Play,
}

impl ActionSign {
    pub const ALL: [Self; 6] =
        [Self::Play, Self::Test, Self::Lint, Self::Configure, Self::Build, Self::Debug];
}

/// A command that the user keeps for a project.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ProjectAction {
    /// No other one of the project has it.
    pub name: String,
    pub command: String,
    pub sign: ActionSign,
    /// The keys that start it, as in the file for shortcuts. Without any, the first nine have some by their place.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub keys: String,
    /// The address of what it serves.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub page: String,
    /// That page opens with it.
    pub opens_page: bool,
    /// It runs by itself in every new worktree.
    pub on_worktree: bool,
    /// The agent only begins once that is over.
    pub first: bool,
    /// It runs by itself in the worktree of a thread that is done.
    pub on_settle: bool,
    /// It ends when the thread it runs in is done.
    pub ends: bool,
}

impl ProjectAction {
    pub fn are_usable(all: &[Self]) -> bool {
        all.iter().enumerate().all(|(index, it)| {
            let empty = it.name.trim().is_empty() || it.command.trim().is_empty();
            !empty && all[..index].iter().all(|other| other.name != it.name)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_action_from_before_only_has_a_name_and_a_command() {
        let read: ProjectAction =
            serde_json::from_str(r#"{ "name": "Test", "command": "cargo test" }"#).unwrap();
        assert_eq!(
            read,
            ProjectAction { name: "Test".into(), command: "cargo test".into(), ..Default::default() }
        );
        let newer = r#"{ "name": "a", "command": "b", "sign": "rocket" }"#;
        assert_eq!(serde_json::from_str::<ProjectAction>(newer).unwrap().sign, ActionSign::Play);
    }
}
