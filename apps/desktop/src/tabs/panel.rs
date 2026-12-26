//! Which tabs the panel at the right of a thread has. Every thread has its own.

use std::collections::BTreeSet;

use crucible_diff::Source;
use crucible_proto::{ItemId, ProjectId, TerminalId, ThreadId, TurnId};
use serde::{Deserialize, Serialize};

use super::Name;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Tab {
    /// None is open yet: what there is to open.
    #[default]
    New,
    Changes,
    /// All files, before one of them is open.
    Files,
    /// One of them, or a folder that was gone to.
    File(Name),
    Context,
    /// The browser before it shows a page.
    Browser,
    /// One of its pages. The browser is that of the project, and so are they.
    Page(Name),
    /// One of those that share a view.
    Terminal(TerminalId),
    /// A side chat, or a thread that an agent gave a task.
    Thread(ThreadId),
    /// A subagent that has no thread of its own, by its call.
    Helper(ItemId),
    /// The pull requests and the issues of the project, and one of them.
    Pulls,
    Issues,
    /// Everyone who works for the thread.
    Subagents,
    /// The pull requests and issues the thread is linked to.
    Links,
    Pull(ProjectId, u64),
    Issue(ProjectId, u64),
}

/// Which changes a thread is looked at with. One turn or commit is only looked up.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Extent {
    #[default]
    Thread,
    LastTurn,
    Uncommitted,
}

impl Extent {
    pub fn of(source: &Source) -> Option<Self> {
        match source {
            Source::Thread => Some(Self::Thread),
            Source::LastTurn => Some(Self::LastTurn),
            Source::Uncommitted => Some(Self::Uncommitted),
            Source::Turn { .. } | Source::Commit(_) => None,
        }
    }

    pub fn source(self) -> Source {
        match self {
            Self::Thread => Source::Thread,
            Self::LastTurn => Source::LastTurn,
            Self::Uncommitted => Source::Uncommitted,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Panel {
    pub open: bool,
    /// What the user chose here, unless it is what was chosen last anywhere.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub extent: Option<Extent>,
    pub tabs: Vec<Tab>,
    pub shown: Tab,
    /// Unless it is as wide as at first.
    pub wide: Option<f32>,
    /// It takes the place of the chat.
    pub maximized: bool,
    /// The last turn whose changes were to open by themselves.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub offered: Option<TurnId>,
    /// The last pull request that was to open by itself.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub offered_pull: Option<u64>,
    /// Those who work for the thread and were to be shown by themselves.
    #[serde(skip_serializing_if = "BTreeSet::is_empty")]
    pub offered_helpers: BTreeSet<String>,
}

impl Tab {
    pub fn is_files(self) -> bool {
        matches!(self, Self::Files | Self::File(_))
    }

    pub fn is_browser(self) -> bool {
        matches!(self, Self::Browser | Self::Page(_))
    }
}

impl Panel {
    /// Shows this one, at the end if it was not there.
    pub fn show(&mut self, tab: Tab) {
        if tab != Tab::New && !self.tabs.contains(&tab) {
            self.tabs.push(tab);
        }
        self.shown = tab;
    }

    /// A file outside of the project is only read once the user has asked for it, and not because of a tab that is
    /// still there from the last time.
    pub fn leave_outside(&mut self) {
        let outside = |it: &&Tab| matches!(it, Tab::File(name) if crucible_files::is_outside(name.text()));
        let gone: Vec<_> = self.tabs.iter().chain([&self.shown]).filter(outside).copied().collect();
        self.close(&gone);
    }

    /// The one that takes the place of the shown one is shown then, or else the last. Without any the panel closes.
    pub fn close(&mut self, gone: &[Tab]) {
        let Some(at) = self.at(self.shown) else { return };
        let before = self.tabs[..at].iter().filter(|it| !gone.contains(it)).count();
        self.tabs.retain(|it| !gone.contains(it));
        if self.at(self.shown).is_none() {
            let last = self.tabs.len().saturating_sub(1);
            self.shown = self.tabs.get(before.min(last)).copied().unwrap_or_default();
        }
        self.open &= !self.tabs.is_empty();
    }

    /// The shown one shows something else from now on, which may have a tab already.
    pub fn turn_into(&mut self, tab: Tab) {
        let from = self.shown;
        if tab == from {
            return;
        }
        if self.at(tab).is_some() {
            self.tabs.retain(|it| *it != from);
        } else {
            self.rename(from, tab);
        }
        self.shown = tab;
    }

    /// Another terminal of its view stands for it from now on.
    pub fn rename(&mut self, tab: Tab, name: Tab) {
        let all = self.tabs.iter_mut().chain([&mut self.shown]);
        all.filter(|it| **it == tab).for_each(|it| *it = name);
    }

    pub fn at(&self, tab: Tab) -> Option<usize> {
        self.tabs.iter().position(|it| *it == tab)
    }

    /// From the shown one to this one.
    pub fn up_to(&self, end: Tab) -> &[Tab] {
        match (self.at(self.shown), self.at(end)) {
            (Some(a), Some(b)) => &self.tabs[a.min(b)..=a.max(b)],
            _ => &[],
        }
    }

    /// They go to where this one stands, which makes room at the side they come from.
    pub fn carry(&mut self, moved: &[Tab], to: Tab) {
        let first = self.tabs.iter().position(|it| moved.contains(it));
        let (Some(first), Some(at)) = (first, self.at(to)) else { return };
        if moved.contains(&to) {
            return;
        }
        let (moving, mut rest): (Vec<_>, Vec<_>) = self.tabs.iter().partition(|it| moved.contains(it));
        let place = rest.iter().position(|it| *it == to).unwrap_or_default() + usize::from(first < at);
        rest.splice(place..place, moving);
        self.tabs = rest;
    }

    /// Whether it says anything about its thread.
    pub fn is_worth_keeping(&self) -> bool {
        *self != Self::default()
    }
}

#[cfg(test)]
mod tests {
    use super::{Panel, Tab};

    const ALL: [Tab; 4] = [Tab::Changes, Tab::Files, Tab::Context, Tab::Browser];

    fn panel(shown: Tab) -> Panel {
        Panel { open: true, tabs: ALL.to_vec(), shown, ..Panel::default() }
    }

    #[test]
    fn the_next_tab_takes_the_place_of_a_closed_one() {
        let mut it = panel(Tab::Files);
        it.close(&[Tab::Files]);
        assert_eq!((it.shown, it.tabs.len()), (Tab::Context, 3));
        it.close(&[Tab::Changes]);
        assert_eq!(it.shown, Tab::Context, "it stays with another one gone");
        it.close(&[Tab::Context, Tab::Browser]);
        assert_eq!(it, Panel::default(), "without tabs it closes");

        let mut it = panel(Tab::Browser);
        it.close(&[Tab::Browser]);
        assert_eq!(it.shown, Tab::Context, "after the last there is only the one before");
        it.close(&[Tab::Changes, Tab::Context]);
        assert_eq!((it.shown, it.open), (Tab::Files, true));
    }

    #[test]
    fn tabs_go_past_the_one_they_are_dragged_over() {
        let mut it = panel(Tab::Files);
        it.carry(&[Tab::Changes], Tab::Context);
        assert_eq!(it.tabs, [Tab::Files, Tab::Context, Tab::Changes, Tab::Browser]);
        it.carry(&[Tab::Changes, Tab::Browser], Tab::Files);
        assert_eq!(it.tabs, [Tab::Changes, Tab::Browser, Tab::Files, Tab::Context]);
        it.carry(&[Tab::Changes, Tab::Browser], Tab::Browser);
        assert_eq!(it.tabs, [Tab::Changes, Tab::Browser, Tab::Files, Tab::Context]);
    }

    #[test]
    fn tabs_are_chosen_from_the_shown_one_on() {
        let it = panel(Tab::Context);
        assert_eq!(it.up_to(Tab::Changes), [Tab::Changes, Tab::Files, Tab::Context]);
        assert_eq!(it.up_to(Tab::Browser), [Tab::Context, Tab::Browser]);
        assert!(it.up_to(Tab::New).is_empty());
    }
}
