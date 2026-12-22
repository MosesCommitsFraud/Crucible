//! What the user set for new threads and new projects, and the times a thread can be put off to. The daemon keeps it, so
//! that it holds for every window.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::action::ProjectAction;
use crate::ids::{ProfileId, ProjectId};
use crate::model::{Extras, Mode, Project};
use crate::profiles::{BrowserProfile, Cookies};

/// A model, who runs it and what it was told.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Chosen {
    pub account: String,
    pub model: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub effort: Option<String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub extras: Extras,
}

/// How new threads start. What is left open is as it is for all projects, and there as Crucible does it.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Start {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub model: Option<Chosen>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mode: Option<Mode>,
    /// In a worktree of their own.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub apart: Option<bool>,
    /// Agents may use the browser. For all projects, the group of tools says it instead.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub browser: Option<bool>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Day {
    Today,
    Tomorrow,
    Monday,
    Tuesday,
    Wednesday,
    Thursday,
    Friday,
    Saturday,
    Sunday,
}

/// A time that is offered for a thread to come back.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Later {
    /// So many minutes from then on.
    After(u32),
    /// A day of the week is the next one after today. The time is in minutes since midnight, on the user's clock.
    At(Day, u16),
}

impl Later {
    /// How many can be offered.
    pub const MOST: usize = 8;
    /// A month, in minutes.
    pub const LONGEST: u32 = 30 * 24 * 60;

    /// The nearest one there can be.
    fn sound(self) -> Self {
        match self {
            Self::After(minutes) => Self::After(minutes.clamp(1, Self::LONGEST)),
            Self::At(day, at) => Self::At(day, at.min(24 * 60 - 1)),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Defaults {
    pub start: Start,
    /// What single projects do differently.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub projects: BTreeMap<ProjectId, Start>,
    /// Takes over in new threads when the account of the usual model has used up its limit.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fallback: Option<Chosen>,
    pub later: Vec<Later>,
    /// Where one looks for new projects first. Empty is the home folder.
    pub folder: String,
    /// Copies of repositories go into folders named after their host and owner.
    pub by_host: bool,
    /// The profiles of the browser the user made.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub profiles: Vec<BrowserProfile>,
    /// The one of them that agents and new browsers use instead of [`Cookies::Usual`].
    #[serde(skip_serializing_if = "Option::is_none")]
    pub profile: Option<ProfileId>,
    pub videos: Videos,
    /// Those of every project that has none of its own.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub actions: Vec<ProjectAction>,
}

/// How the videos look that agents make of the browser.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Videos {
    /// 60 pictures a second instead of 30.
    pub smooth: bool,
    /// The keys that are pressed are shown, except in fields for passwords.
    pub keys: bool,
    /// So are presses of the mouse.
    pub presses: bool,
}

impl Videos {
    pub fn rate(self) -> u32 {
        if self.smooth { 60 } else { 30 }
    }
}

impl Default for Defaults {
    fn default() -> Self {
        const EVENING: u16 = 18 * 60;
        const MORNING: u16 = 9 * 60;
        Self {
            start: Start::default(),
            projects: BTreeMap::new(),
            fallback: None,
            later: vec![
                Later::After(60),
                Later::After(180),
                Later::At(Day::Today, EVENING),
                Later::At(Day::Tomorrow, MORNING),
                Later::At(Day::Monday, MORNING),
            ],
            folder: String::new(),
            by_host: false,
            profiles: Vec::new(),
            profile: None,
            videos: Videos::default(),
            actions: Vec::new(),
        }
    }
}

impl Defaults {
    /// How new threads of a project start.
    pub fn start(&self, project: Option<ProjectId>) -> Start {
        let own = project.and_then(|it| self.projects.get(&it)).cloned().unwrap_or_default();
        let all = self.start.clone();
        Start {
            model: own.model.or(all.model),
            mode: own.mode.or(all.mode),
            apart: own.apart.or(all.apart),
            browser: own.browser.or(all.browser),
        }
    }

    /// What can be run in a project.
    pub fn actions_of<'a>(&'a self, project: &'a Project) -> &'a [ProjectAction] {
        if project.has_own_actions() { &project.actions } else { &self.actions }
    }

    /// The profile that agents and new browsers use.
    pub fn usual_profile(&self) -> Cookies {
        let known = |id: &ProfileId| self.profiles.iter().any(|it| it.id == *id);
        self.profile.filter(known).map_or(Cookies::Usual, Cookies::Named)
    }

    /// Without what no window offers, whoever sent it.
    pub fn sound(mut self) -> Self {
        self.later.truncate(Later::MOST);
        self.later = self.later.into_iter().map(Later::sound).collect();
        self.projects.retain(|_, it| *it != Start::default());
        if !ProjectAction::are_usable(&self.actions) {
            self.actions.clear();
        }
        self.profiles = self.profiles.into_iter().filter_map(BrowserProfile::sound).collect();
        self.profiles.truncate(BrowserProfile::MOST);
        self.profile = self.profile.filter(|id| self.profiles.iter().any(|it| it.id == *id));
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_project_only_changes_what_it_says() {
        let project = ProjectId::new();
        let start = Start { model: None, mode: Some(Mode::Full), apart: Some(true), browser: None };
        let mut all = Defaults { start, ..Defaults::default() };
        all.projects.insert(project, Start { apart: Some(false), ..Start::default() });
        let own = all.start(Some(project));
        assert_eq!((own.mode, own.apart), (Some(Mode::Full), Some(false)));
        assert_eq!(all.start(None), all.start);
        assert_eq!(all.start(Some(ProjectId::new())), all.start);
    }

    #[test]
    fn what_cannot_be_is_brought_back_to_what_can() {
        let mut odd = Defaults { later: vec![Later::After(0); 20], ..Defaults::default() };
        odd.later[1] = Later::At(Day::Friday, 5_000);
        odd.projects.insert(ProjectId::new(), Start::default());
        let sound = odd.sound();
        assert_eq!(sound.later.len(), Later::MOST);
        assert_eq!(sound.later[..2], [Later::After(1), Later::At(Day::Friday, 24 * 60 - 1)]);
        assert!(sound.projects.is_empty());
        let profile = |name: &str| BrowserProfile { id: ProfileId::new(), name: name.into() };
        let profiles = vec![profile(" Work \u{7}"), profile("  "), profile(&"x".repeat(99))];
        let gone = Some(profiles[1].id);
        let odd = Defaults { profiles, profile: gone, ..Defaults::default() }.sound();
        assert_eq!(odd.profiles[0].name, "Work");
        assert_eq!(odd.profiles[1].name.len(), BrowserProfile::LONGEST);
        assert_eq!((odd.profiles.len(), odd.usual_profile()), (2, Cookies::Usual));
        assert_eq!(Defaults::default().sound(), Defaults::default());
    }

    #[test]
    fn it_reads_what_it_wrote_and_what_is_missing() {
        assert_eq!(serde_json::from_str::<Defaults>("{}").unwrap(), Defaults::default());
        let mut all = Defaults { folder: "~/code".into(), ..Defaults::default() };
        all.projects.insert(ProjectId::new(), Start { mode: Some(Mode::ReadOnly), ..Start::default() });
        let written = serde_json::to_string(&all).unwrap();
        assert_eq!(serde_json::from_str::<Defaults>(&written).unwrap(), all);
    }
}
