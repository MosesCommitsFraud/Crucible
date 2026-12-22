//! What the user set for the threads' own worktrees: where they are made and from what, and when they go. The daemon
//! keeps it, so that it holds for every window.

use std::collections::BTreeMap;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::ids::ProjectId;

/// Whether a new worktree also gets the repositories that are kept inside the project's.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Submodules {
    /// Without those that are in them again.
    Top,
    None,
    #[default]
    #[serde(other)]
    All,
}

/// What keeps a worktree from being removed on its own. Commits that are on no branch always do.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Keep {
    /// Also files that Git ignores, except packages.
    Any,
    /// Only changes in files that Git knows.
    Tracked,
    /// Changes and new files.
    #[default]
    #[serde(other)]
    Changes,
}

/// When worktrees go on their own. Days without a number are never.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Clearing {
    /// With the last thread in it that the user deletes.
    pub deleted: bool,
    /// Once its pull request is merged.
    pub merged: bool,
    /// So many days after somebody last worked in it.
    pub idle: Option<u32>,
    /// So many days after its last thread was settled.
    pub settled: Option<u32>,
    /// If nothing was committed there.
    pub unchanged: bool,
    pub keep: Keep,
}

impl Clearing {
    pub const LONGEST: u32 = 3650;

    pub fn is_on(&self) -> bool {
        self.deleted || self.merged || self.idle.is_some() || self.settled.is_some() || self.unchanged
    }

    fn sound(self) -> Self {
        Self {
            idle: self.idle.map(|it| it.clamp(1, Self::LONGEST)),
            settled: self.settled.map(|it| it.min(Self::LONGEST)),
            ..self
        }
    }
}

/// How a project differs from the others there.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OwnClearing {
    /// Its worktrees stay until the user removes them.
    Never,
    Rules(Clearing),
}

/// What a project does differently. What is left open is as it is for all.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct OwnTrees {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub remote: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub submodules: Option<Submodules>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub clearing: Option<OwnClearing>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Trees {
    /// Where new ones are made. Empty is the daemon's own folder.
    pub folder: String,
    /// Where they were made before. The daemon notes it, since the ones there are still its.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub former: Vec<String>,
    /// New ones start at what the server has of the branch they start from.
    pub remote: bool,
    pub submodules: Submodules,
    pub clearing: Clearing,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub projects: BTreeMap<ProjectId, OwnTrees>,
    /// After how many days pictures from the browser go.
    pub shots: Option<u32>,
    /// And logs that nobody writes to any more.
    pub logs: Option<u32>,
}

impl Default for Trees {
    fn default() -> Self {
        Self {
            folder: String::new(),
            former: Vec::new(),
            remote: true,
            submodules: Submodules::default(),
            clearing: Clearing::default(),
            projects: BTreeMap::new(),
            shots: Some(1),
            logs: None,
        }
    }
}

impl Trees {
    /// How it is for a project.
    pub fn of(&self, project: Option<ProjectId>) -> (bool, Submodules, Clearing) {
        let own = project.and_then(|it| self.projects.get(&it)).copied().unwrap_or_default();
        let clearing = match own.clearing {
            None => self.clearing,
            Some(OwnClearing::Never) => Clearing::default(),
            Some(OwnClearing::Rules(rules)) => rules,
        };
        (own.remote.unwrap_or(self.remote), own.submodules.unwrap_or(self.submodules), clearing)
    }

    /// Whether a folder can be used at all. One that is relative to nothing in particular cannot.
    pub fn is_place(folder: &str) -> bool {
        folder.is_empty()
            || folder == "~"
            || folder.starts_with("~/")
            || folder.starts_with("~\\")
            || Path::new(folder).is_absolute()
    }

    /// What `next` comes to after this, whatever a window says about the places before.
    pub fn followed_by(&self, next: Self) -> Self {
        let days = |it: Option<u32>| it.map(|it| it.clamp(1, Clearing::LONGEST));
        let folder = next.folder.trim().to_owned();
        let mut former = self.former.clone();
        if !self.folder.is_empty() && !former.contains(&self.folder) {
            former.push(self.folder.clone());
        }
        former.retain(|it| *it != folder);
        let mut projects = next.projects;
        for own in projects.values_mut() {
            if let Some(OwnClearing::Rules(rules)) = &mut own.clearing {
                *rules = rules.sound();
            }
        }
        projects.retain(|_, it| *it != OwnTrees::default());
        Self {
            folder,
            former,
            projects,
            clearing: next.clearing.sound(),
            shots: days(next.shots),
            logs: days(next.logs),
            ..next
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_project_only_changes_what_it_says() {
        let (project, other) = (ProjectId::new(), ProjectId::new());
        let clearing = Clearing { merged: true, ..Clearing::default() };
        let mut all = Trees { clearing, ..Trees::default() };
        let own = OwnTrees { remote: Some(false), ..OwnTrees::default() };
        all.projects.insert(project, own);
        assert_eq!(all.of(Some(project)), (false, Submodules::All, clearing));
        assert_eq!(all.of(Some(other)), all.of(None));
        all.projects.insert(other, OwnTrees { clearing: Some(OwnClearing::Never), ..own });
        assert!(!all.of(Some(other)).2.is_on());
    }

    #[test]
    fn earlier_places_are_remembered_and_odd_numbers_brought_back() {
        let first = Trees::default().followed_by(Trees { folder: " /a ".into(), ..Trees::default() });
        assert_eq!((first.folder.as_str(), first.former.len()), ("/a", 0));
        let clearing = Clearing { idle: Some(0), settled: Some(0), ..Clearing::default() };
        let then = first.followed_by(Trees { folder: "/b".into(), clearing, ..Trees::default() });
        assert_eq!(then.former, ["/a"]);
        assert_eq!((then.clearing.idle, then.clearing.settled), (Some(1), Some(0)));
        let back = then.followed_by(Trees { folder: "/a".into(), ..Trees::default() });
        assert_eq!(back.former, ["/b"]);
    }

    #[test]
    fn what_another_version_wrote_is_read_as_far_as_it_is_known() {
        assert_eq!(serde_json::from_str::<Trees>("{}").unwrap(), Trees::default());
        let odd = r#"{ "submodules": "x", "clearing": { "keep": "y", "idle": 3 } }"#;
        let read: Trees = serde_json::from_str(odd).unwrap();
        assert_eq!(read.clearing, Clearing { idle: Some(3), ..Clearing::default() });
        assert_eq!(read.submodules, Submodules::All);
    }

    #[test]
    fn a_place_is_a_whole_path() {
        assert!(Trees::is_place("") && Trees::is_place("~/trees") && !Trees::is_place("trees"));
    }
}
