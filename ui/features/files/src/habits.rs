//! How the user likes to see files, whichever they are.

use serde::{Deserialize, Serialize};

use crate::Browser;

/// Kept from one start to the next.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Habits {
    /// No tree beside the open file.
    pub alone: bool,
    /// How wide the tree is, once the user moved its edge.
    pub wide: Option<f32>,
    /// Markdown is shown as it reads, and not as text.
    pub rendered: bool,
}

impl Browser {
    pub fn habits(&self) -> Habits {
        self.habits
    }

    pub fn set_habits(&mut self, habits: Habits) {
        self.habits = habits;
    }

    /// Whether the open file is shown as it reads.
    pub(crate) fn is_rendered(&self) -> bool {
        self.habits.rendered && self.open.as_deref().is_some_and(is_markdown)
    }
}

pub(crate) fn is_markdown(path: &str) -> bool {
    let name = path.rsplit('/').next().unwrap_or(path).to_ascii_lowercase();
    [".md", ".markdown", ".mdx"].iter().any(|it| name.ends_with(it))
}
