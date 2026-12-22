//! What work on a computer waits for. A busy computer is not one that is short of something.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::Time;

/// How short a computer is of something.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Short {
    #[default]
    No,
    Somewhat,
    Badly,
}

/// What a computer can be short of. What ends turns comes before what only slows them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Need {
    Memory,
    Disk,
    Cpu,
    /// Reading from the drives and writing to them.
    Io,
}

impl Need {
    pub const ALL: [Self; 4] = [Self::Memory, Self::Disk, Self::Cpu, Self::Io];
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Strain {
    pub memory: Short,
    pub disk: Short,
    pub cpu: Short,
    pub io: Short,
    /// Since when it is badly short of something the user is to hear about. A new time means that it was over in
    /// between.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub since: BTreeMap<Need, Time>,
}

impl Strain {
    pub fn of(&self, need: Need) -> Short {
        match need {
            Need::Memory => self.memory,
            Need::Disk => self.disk,
            Need::Cpu => self.cpu,
            Need::Io => self.io,
        }
    }

    pub fn is_calm(&self) -> bool {
        *self == Self::default()
    }
}

/// A drive of a computer that is not taken out while it runs.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Drive {
    /// Where it is, such as `C:\` or `/home`.
    pub at: String,
    /// What the user called it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    pub free: u64,
    pub total: u64,
    /// It holds the data of Crucible.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub own: bool,
}
