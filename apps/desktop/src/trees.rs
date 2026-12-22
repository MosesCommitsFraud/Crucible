//! What the user set for the threads' own worktrees, and tidying up right now.

use crucible_proto::{Clearing, Command, Failure, Measured, OwnClearing, OwnTrees, ProjectId, Reason, Trees};
use rune::{TextEdit, Tx};
use rune_kit::NumberFieldState;

use crate::app::App;

/// Something that goes after a number of days, or never.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum After {
    Idle,
    Settled,
    Builds,
    Shots,
    Logs,
    States,
}

/// A rule that was just switched on. It counts once its number is settled, since a wrong one would delete too much.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Draft {
    pub after: After,
    pub days: u32,
    pub changed: bool,
}

impl After {
    /// The number a rule starts with.
    const FIRST: u32 = 8;

    pub fn least(self) -> u32 {
        u32::from(self != Self::Settled)
    }

    pub fn field(self) -> &'static str {
        ["idle-days", "settled-days", "builds-days", "shots-days", "logs-days", "states-days"][self as usize]
    }
}

impl App {
    /// It holds here at once, so that whatever is set next builds on it before the daemon answered.
    pub fn set_trees(&mut self, change: impl FnOnce(&mut Trees)) {
        let mut next = self.state.trees.clone();
        change(&mut next);
        if next != self.state.trees {
            self.state.trees = next.clone();
            self.run(Command::SetTrees { trees: next });
        }
    }

    /// They changed, here or in another window.
    pub fn trees_known(&mut self) {
        if !self.trees_folder.focused {
            self.trees_folder = TextEdit::new(self.state.trees.folder.clone());
        }
    }

    pub fn keep_trees_folder(&mut self) {
        let folder = self.trees_folder.text.trim().to_owned();
        if !Trees::is_place(&folder) {
            self.problem = Some(Reason::NoWholePath.into());
            self.trees_folder = TextEdit::new(self.state.trees.folder.clone());
            return;
        }
        self.set_trees(|it| it.folder = folder);
    }

    /// What the project says whose settings are shown, if one is shown.
    pub fn own_trees(&self) -> Option<OwnTrees> {
        self.scope().map(|it| self.state.trees.projects.get(&it).copied().unwrap_or_default())
    }

    pub fn change_own_trees(&mut self, project: ProjectId, change: impl FnOnce(&mut OwnTrees)) {
        self.set_trees(|it| {
            let mut own = it.projects.remove(&project).unwrap_or_default();
            change(&mut own);
            if own != OwnTrees::default() {
                it.projects.insert(project, own);
            }
        });
    }

    /// The rules of the project shown, or those for all.
    pub fn change_clearing(&mut self, change: impl FnOnce(&mut Clearing)) {
        match self.scope() {
            None => self.set_trees(|it| change(&mut it.clearing)),
            Some(project) => self.change_own_trees(project, |own| {
                if let Some(OwnClearing::Rules(rules)) = &mut own.clearing {
                    change(rules);
                }
            }),
        }
    }

    pub fn goes_after(&self, after: After) -> Option<u32> {
        let (trees, terms) = (&self.state.trees, self.state.terms);
        let clearing = trees.of(self.scope()).2;
        let some = |days: u32| (days > 0).then_some(days);
        match after {
            After::Idle => clearing.idle,
            After::Settled => clearing.settled,
            After::Builds => some(terms.clean),
            After::Shots => trees.shots,
            After::Logs => trees.logs,
            After::States => some(terms.forget),
        }
    }

    pub fn let_go_after(&mut self, after: After, days: Option<u32>) {
        self.draft_days.take_if(|it| it.after == after);
        let days = days.map(|it| it.clamp(after.least(), Clearing::LONGEST));
        if days == self.goes_after(after) {
            return;
        }
        let mut terms = self.state.terms;
        match after {
            After::Idle => self.change_clearing(|it| it.idle = days),
            After::Settled => self.change_clearing(|it| it.settled = days),
            After::Shots => self.set_trees(|it| it.shots = days),
            After::Logs => self.set_trees(|it| it.logs = days),
            After::Builds => {
                terms.clean = days.unwrap_or(0);
                self.set_terms(terms);
            }
            After::States => {
                terms.forget = days.unwrap_or(0);
                self.set_terms(terms);
            }
        }
    }

    pub fn switch_days(&mut self, after: After, on: bool, tx: &mut Tx) {
        if on {
            self.draft_days = Some(Draft { after, days: After::FIRST, changed: false });
            *self.days_field(after) = NumberFieldState::empty();
            tx.focus_when_shown(after.field(), false);
        } else {
            self.let_go_after(after, None);
        }
    }

    pub fn step_days(&mut self, after: After, days: u32) {
        match self.draft_days.as_mut().filter(|it| it.after == after) {
            Some(draft) => (draft.days, draft.changed) = (days, true),
            None => self.let_go_after(after, Some(days)),
        }
    }

    /// Nobody works on the row any more. What was only switched on and never looked at does not count.
    pub fn left_days(&mut self, after: After) {
        if let Some(draft) = self.draft_days.take_if(|it| it.after == after)
            && draft.changed
        {
            self.let_go_after(after, Some(draft.days));
        }
    }

    pub fn days_field(&mut self, after: After) -> &mut NumberFieldState {
        self.days.entry(after).or_insert_with(NumberFieldState::empty)
    }

    /// Whether anything goes on its own that can also go right now.
    pub fn clears_anything(&self) -> bool {
        let trees = &self.state.trees;
        let own = trees.projects.values().any(|it| match it.clearing {
            Some(OwnClearing::Rules(rules)) => rules.is_on(),
            _ => false,
        });
        trees.clearing.is_on() || own || trees.logs.is_some() || self.state.terms.clean > 0
    }

    pub fn clear_now(&mut self) {
        if let Some(link) = &self.link
            && !self.storage.clearing
        {
            self.storage.clearing = true;
            link.clear_storage();
        }
    }

    pub fn storage_cleared(&mut self, result: Result<Measured, Failure>) {
        self.storage.clearing = false;
        self.storage_measured(result);
        self.measure_storage();
    }
}
