//! A guide through the changes of a pull request: a tour that an agent wrote, with the calls that only a person can
//! make.

use serde::{Deserialize, Serialize};

use crate::Time;
use crate::defaults::Chosen;

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Guide {
    /// The last commit of the pull request when it was written.
    pub head: String,
    pub at: Time,
    #[serde(default)]
    pub writer: Option<Chosen>,
    /// In the order they are read.
    pub stops: Vec<Stop>,
}

/// One step of the tour.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Stop {
    pub title: String,
    pub summary: String,
    /// What a person has to judge here.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub attention: Option<Attention>,
    pub excerpts: Vec<Excerpt>,
    /// Files that changed and that it does not show.
    pub files: Vec<Covered>,
    pub notes: Vec<Note>,
    pub questions: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Attention {
    pub kind: Weighs,
    pub note: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Weighs {
    Tradeoff,
    /// What others rely on.
    Contract,
    Product,
    Accessibility,
    #[serde(other)]
    Risk,
}

/// Lines of a file, as the pull request changes them.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Excerpt {
    pub path: String,
    /// The lines are gone, so their numbers are those from before.
    #[serde(default)]
    pub removed: bool,
    pub from: u32,
    pub to: u32,
    #[serde(default)]
    pub caption: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Covered {
    pub path: String,
    #[serde(default)]
    pub note: String,
}

/// Explains a line of an excerpt.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Note {
    pub path: String,
    pub line: u32,
    pub title: String,
    #[serde(default)]
    pub body: String,
}

/// How writing one goes, or how it went wrong.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum GuideRun {
    Running { head: String, since: Time },
    Failed { head: String, at: Time, said: String },
}

/// What there is for a pull request.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct GuideNow {
    pub guide: Option<Guide>,
    pub run: Option<GuideRun>,
}

impl GuideNow {
    pub fn is_running(&self) -> bool {
        matches!(self.run, Some(GuideRun::Running { .. }))
    }
}

impl Stop {
    /// Every file it is about, once.
    pub fn paths(&self) -> Vec<&str> {
        let mut paths: Vec<&str> = Vec::new();
        for path in self.excerpts.iter().map(|it| &it.path).chain(self.files.iter().map(|it| &it.path)) {
            if !paths.contains(&path.as_str()) {
                paths.push(path);
            }
        }
        paths
    }
}
