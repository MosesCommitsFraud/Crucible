//! One update of everything: the programs of the agents, this app, and the daemons of the other computers. Each part is
//! updated the same way as alone. When what is said, and how it looks, follows DevBench, see THIRD_PARTY_NOTICES.md.

use std::collections::{BTreeMap, BTreeSet};
use std::time::Duration;

use crucible_proto::{Failure, Time};
use rune::Tx;

pub mod capsule;
pub mod dialog;
pub mod plan;
pub mod run;

use crate::app::{App, Connection};
use crate::handing::Home;
use crate::others::Reach;
use crate::reason::said;
use crate::updates::Stage;
use run::{Kept, Run};

/// How long after the start it is asked for newer programs the first time, and how long until the next time.
const FIRST: Time = 15_000;
const AGAIN: Time = 4 * 60 * 60_000;
/// A computer that does not answer until then has nothing to add.
const PATIENCE: Time = 20_000;

pub struct Everything {
    /// The dialog is open.
    pub asked: bool,
    /// It shows what is left out.
    pub unfolded: bool,
    /// How far each part is, above the sign.
    pub open: bool,
    pub run: Option<Run>,
    /// What the window before this one wanted this one to go on with.
    pub kept: Option<Kept>,
    /// Computers that look for newer programs because the user wants to know, and since when.
    looking: BTreeSet<Home>,
    since: Time,
    /// From when on it is asked for newer programs, and when that was the last time.
    from: Time,
    looked: BTreeMap<Home, Time>,
    /// The second that is drawn.
    drawn: Time,
}

impl Default for Everything {
    fn default() -> Self {
        Self {
            asked: false,
            unfolded: false,
            open: false,
            run: None,
            kept: None,
            looking: BTreeSet::new(),
            since: 0,
            from: Time::MAX,
            looked: BTreeMap::new(),
            drawn: 0,
        }
    }
}

impl App {
    /// Asks for newer programs of the agents from now on.
    pub fn await_programs(&mut self) {
        self.everything.from = (self.clock)() + FIRST;
    }

    pub fn looks_for_programs(&self) -> bool {
        !self.everything.looking.is_empty()
    }

    /// Asks the makers of all programs, on every computer in reach.
    pub fn look_for_programs(&mut self) {
        let now = (self.clock)();
        let Some(link) = &self.link else { return };
        self.everything.since = now;
        for home in reached(self) {
            link.look_at_installs(home.as_deref(), true);
            self.everything.looked.insert(home.clone(), now);
            self.everything.looking.insert(home);
        }
    }

    pub fn programs_known(&mut self, home: &Home) {
        self.everything.looking.remove(home);
    }

    pub fn ask_for_everything(&mut self) {
        (self.everything.asked, self.everything.unfolded) = (true, false);
        self.look_for_programs();
    }

    /// The user agreed to all that the dialog shows.
    pub fn update_everything(&mut self) {
        let texts = self.texts(self.language.as_deref());
        let plan = self.plan(texts);
        self.everything.asked = false;
        if !plan.rows.iter().any(plan::Row::updates) {
            return;
        }
        for row in &plan.rows {
            for it in &row.programs {
                self.install_on(&row.home, &it.provider);
            }
        }
        let now = (self.clock)();
        if plan.app.is_some() && matches!(self.updates.stage, Stage::Offered(_)) {
            self.load_update();
        }
        self.everything.run = Some(Run::new(&plan, now));
    }

    /// The tool that updates a program ended, or it was not even started.
    pub fn program_installed(&mut self, home: &Home, provider: &str, refused: Option<Failure>) {
        let texts = self.texts(self.language.as_deref());
        let now = (self.clock)();
        let broken = self.installs_at(home).iter().find(|it| it.provider == provider);
        let problem = match &refused {
            Some(failure) => Some(said(failure, texts)),
            None => broken.and_then(|it| it.problem.clone()),
        };
        let run = self.everything.run.as_mut();
        if !run.is_some_and(|it| it.installed(home, provider, problem, now)) && refused.is_some() {
            self.problem = refused;
        }
    }

    /// Goes on with everything that is due. Says whether the window has to be drawn again.
    pub fn keep_everything(&mut self, now: Time, tx: &mut Tx) -> bool {
        self.keep_looking(now, tx);
        self.go_on_as_kept(now);
        if self.everything.run.is_none() {
            return false;
        }
        self.go_on_with_everything(now, tx);
        tx.wake_after(Duration::from_millis(1000 - now % 1000));
        std::mem::replace(&mut self.everything.drawn, now / 1000) != now / 1000
    }

    fn keep_looking(&mut self, now: Time, tx: &mut Tx) {
        let everything = &mut self.everything;
        if !everything.looking.is_empty() {
            let left = (everything.since + PATIENCE).saturating_sub(now);
            if left == 0 {
                everything.looking.clear();
            } else {
                tx.wake_after(Duration::from_millis(left));
            }
        }
        if everything.from == Time::MAX {
            return;
        }
        if now < everything.from {
            return tx.wake_after(Duration::from_millis(everything.from - now));
        }
        let Some(link) = &self.link else { return };
        for home in reached(self) {
            if self.everything.looked.get(&home).is_none_or(|it| now.saturating_sub(*it) >= AGAIN) {
                link.look_at_installs(home.as_deref(), false);
                self.everything.looked.insert(home, now);
            }
        }
    }
}

/// The computers that can be asked now, this one first.
fn reached(app: &App) -> Vec<Home> {
    let here = (app.connection == Connection::Connected).then_some(None);
    let others = app.others.all.iter().filter(|it| it.reach == Reach::Connected);
    here.into_iter().chain(others.map(|it| Some(it.address.clone()))).collect()
}

#[cfg(test)]
mod tests;
