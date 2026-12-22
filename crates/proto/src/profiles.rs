//! Which cookies and logins a browser is used with.

use serde::{Deserialize, Serialize};

use crate::ids::ProfileId;

/// Which logins a browser has.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Cookies {
    /// Every project keeps its own ones.
    #[default]
    Usual,
    /// None, and nothing stays once the browser stops.
    Incognito,
    /// The same ones in all projects.
    Named(ProfileId),
}

/// A profile the user made.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BrowserProfile {
    pub id: ProfileId,
    pub name: String,
}

impl BrowserProfile {
    /// How many there can be.
    pub const MOST: usize = 24;
    /// How many characters a name has at most.
    pub const LONGEST: usize = 48;

    /// Without what no window offers. `None` without a name.
    pub(crate) fn sound(self) -> Option<Self> {
        let name: String = self.name.chars().filter(|it| !it.is_control()).collect();
        let name: String = name.trim().chars().take(Self::LONGEST).collect();
        (!name.is_empty()).then_some(Self { name, ..self })
    }
}
