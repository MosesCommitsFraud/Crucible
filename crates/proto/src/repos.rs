//! What the user set for repositories: whether they keep up with the server, and how pull requests are merged. The
//! daemon keeps it, so that it holds for every window.

use std::collections::BTreeMap;

use serde::{Deserialize, Deserializer, Serialize};

use crate::hosts::{HostChoice, HostKind};
use crate::ids::ProjectId;
use crate::model::Merging;

/// How a pull request is merged as long as the user picks nothing else.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MergeWay {
    Merge,
    Squash,
    Rebase,
    /// As the last time in that window.
    #[default]
    #[serde(other)]
    Last,
}

impl MergeWay {
    pub fn fixed(self) -> Option<Merging> {
        match self {
            Self::Last => None,
            Self::Merge => Some(Merging::Merge),
            Self::Squash => Some(Merging::Squash),
            Self::Rebase => Some(Merging::Rebase),
        }
    }
}

/// What a project does differently. What is left open is as it is for all.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct OwnRepos {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pull: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub strip: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub way: Option<MergeWay>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Repos {
    /// The usual branch takes what is new on the server by itself, where nothing here is in its way.
    pub pull: bool,
    /// Lines that name an agent as an author are left out of what a merge writes.
    pub strip: bool,
    pub way: MergeWay,
    /// Which kinds of servers are offered for a new project, where that is not as usual.
    #[serde(skip_serializing_if = "BTreeMap::is_empty", deserialize_with = "known")]
    pub offered: BTreeMap<HostKind, bool>,
    /// What the user chose for single servers of GitHub, by their name.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub hosts: BTreeMap<String, HostChoice>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub projects: BTreeMap<ProjectId, OwnRepos>,
}

/// Without the kinds that Crucible knew once.
fn known<'de, D: Deserializer<'de>>(from: D) -> Result<BTreeMap<HostKind, bool>, D::Error> {
    let all = BTreeMap::<String, bool>::deserialize(from)?;
    let kind = |name: &str| serde_json::from_value(name.into()).ok();
    Ok(all.into_iter().filter_map(|(name, on)| Some((kind(&name)?, on))).collect())
}

impl Default for Repos {
    fn default() -> Self {
        Self {
            pull: false,
            strip: true,
            way: MergeWay::default(),
            offered: BTreeMap::new(),
            hosts: BTreeMap::new(),
            projects: BTreeMap::new(),
        }
    }
}

impl Repos {
    /// How it is for a project.
    pub fn of(&self, project: Option<ProjectId>) -> (bool, bool, MergeWay) {
        let own = project.and_then(|it| self.projects.get(&it)).copied().unwrap_or_default();
        (own.pull.unwrap_or(self.pull), own.strip.unwrap_or(self.strip), own.way.unwrap_or(self.way))
    }

    /// Whether the kind of server is offered where a project is added or published. At first only GitHub is.
    pub fn offers(&self, kind: HostKind) -> bool {
        self.offered.get(&kind).copied().unwrap_or(kind == HostKind::Github)
    }

    /// Without what says nothing of its own.
    pub fn sound(mut self) -> Self {
        self.offered.retain(|kind, it| *it != (*kind == HostKind::Github));
        self.hosts.retain(|_, it| *it != HostChoice::default());
        self.projects.retain(|_, it| *it != OwnRepos::default());
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_project_only_changes_what_it_says() {
        let project = ProjectId::new();
        let mut all = Repos { way: MergeWay::Squash, ..Repos::default() };
        all.projects.insert(project, OwnRepos { pull: Some(true), way: Some(MergeWay::Last), strip: None });
        assert_eq!(all.of(Some(project)), (true, true, MergeWay::Last));
        assert_eq!(all.of(None), (false, true, MergeWay::Squash));
        all.projects.insert(ProjectId::new(), OwnRepos::default());
        assert_eq!(all.sound().projects.len(), 1);
    }

    #[test]
    fn a_way_nobody_knows_is_the_last_one() {
        let read: Repos = serde_json::from_str(r#"{ "way": "octopus" }"#).unwrap();
        assert_eq!(read, Repos::default());
        assert_eq!((read.way.fixed(), MergeWay::Rebase.fixed()), (None, Some(Merging::Rebase)));
    }

    #[test]
    fn a_kind_of_server_from_before_does_not_harm_the_rest() {
        let repos: Repos =
            serde_json::from_str(r#"{"pull":true,"offered":{"bitbucket":true,"gitlab":true}}"#)
                .expect("the rest is as it was");
        assert!(repos.pull && repos.offers(HostKind::Gitlab));
        assert_eq!(repos.offered.len(), 1);
    }
}
