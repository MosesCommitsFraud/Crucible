//! New threads start on the computer with the most room, among those that have the same repository. The user says for
//! each computer how gladly it is taken.

use crucible_proto::{Load, ProjectId};
use serde::{Deserialize, Serialize};

use crate::app::App;
use crate::handing::Home;
use crate::others::{Reach, Thing};
use crate::toasts::Tone;

/// How gladly a computer is taken, compared with the others.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Liking {
    Prefer,
    #[default]
    Normal,
    Less,
    /// Only when the user chooses it.
    Never,
}

impl Liking {
    pub const ALL: [Self; 4] = [Self::Prefer, Self::Normal, Self::Less, Self::Never];

    fn weight(self) -> f64 {
        match self {
            Self::Prefer => 100.0,
            Self::Normal => 50.0,
            Self::Less => 25.0,
            Self::Never => 0.0,
        }
    }
}

/// A new thread that waits for what the computers say.
pub struct Weighing {
    /// Where it would start otherwise.
    project: ProjectId,
    /// The user asked for it, whatever else they chose before.
    asked: bool,
    /// Those that were not heard yet.
    waiting: Vec<Home>,
    heard: Vec<(Home, Load)>,
}

/// Whether the computer of the new thread is left to Crucible.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Spread {
    /// The user chose one, or there is nothing to choose from.
    #[default]
    No,
    Yes,
    /// It should be, but none of them can take it.
    Nowhere,
}

/// How much room there is. `None` if nothing more fits.
fn room(load: &Load, share: Liking) -> Option<f64> {
    let free = load.memory_total.saturating_sub(load.memory_used) as f64 / load.memory_total.max(1) as f64;
    let idle = 1.0 - f64::from(load.cpu.min(100)) / 100.0;
    let room = share.weight() * f64::from(load.cpus) * idle * free;
    (idle > 0.05 && free > 0.05 && room > 0.0).then_some(room)
}

/// The one with the most room. Of two with the same, the first.
fn roomiest<T>(all: impl Iterator<Item = (T, f64)>) -> Option<T> {
    all.reduce(|best, it| if it.1 > best.1 { it } else { best }).map(|it| it.0)
}

impl App {
    pub fn share_of(&self, home: &Home) -> Liking {
        self.own_of(home).map(|it| it.share).unwrap_or_default()
    }

    pub fn choose_share(&mut self, home: &Home, share: Liking) {
        self.change_own(home, |it| it.share = share);
    }

    /// Leaves it to Crucible after the user chose a computer. What else they chose for the thread stays, but a branch
    /// is one of the computer it was chosen on.
    pub fn balance_again(&mut self) {
        self.choosing_place = None;
        if !self.attached().is_empty() {
            let texts = self.texts(self.language.as_deref());
            let (title, about) = (texts.balance_attached.into(), Some(texts.balance_attached_why.into()));
            return self.say(title, about, Tone::Warning);
        }
        (self.origin, self.on_branch, self.base) = (None, None, None);
        self.weigh_for(true);
    }

    /// The new thread is still on its way to a computer.
    pub fn is_weighing(&self) -> bool {
        self.environments.weighing.as_ref().is_some_and(|it| !it.waiting.is_empty())
    }

    /// Asks how busy the computers are that a new thread could start on, if it is not said where it does. What they
    /// say is taken by [`Self::weighed`].
    pub fn weigh(&mut self) {
        self.weigh_for(false);
    }

    fn weigh_for(&mut self, asked: bool) {
        (self.environments.weighing, self.environments.spread) = (None, Spread::No);
        let Some(project) = self.project() else { return };
        if !self.environments.kept.balanced || self.others.all.is_empty() {
            return;
        }
        self.environments.spread = Spread::Yes;
        let waiting: Vec<Home> =
            self.homes().into_iter().filter(|it| self.reach_of(it) == Reach::Connected).collect();
        if let Some(link) = &self.link {
            for home in &waiting {
                match home {
                    None => link.load(),
                    Some(address) => link.load_of(address),
                }
            }
            // Which projects are the same repository is only known once each was looked at.
            let all = self.state.projects.values().filter(|it| !it.archived).map(|it| it.id);
            all.filter(|it| !self.repositories.contains_key(it)).for_each(|it| link.repository(it));
        }
        self.environments.weighing = Some(Weighing { project, asked, waiting, heard: Vec::new() });
    }

    /// What a computer said about itself, or that it says nothing.
    pub fn weighed(&mut self, home: &Home, load: Option<&Load>) {
        let Some(weighing) = &mut self.environments.weighing else { return };
        let Some(at) = weighing.waiting.iter().position(|it| it == home) else { return };
        weighing.waiting.remove(at);
        weighing.heard.extend(load.map(|it| (home.clone(), it.clone())));
        self.settle_weighing();
    }

    /// Moves the new thread once the computers have answered, unless the user decided something about it meanwhile. It
    /// may move again while it is still open which projects are the same.
    pub fn settle_weighing(&mut self) {
        let Some(weighing) = &self.environments.weighing else { return };
        let decided = !weighing.asked && self.decided();
        if self.open.is_some() || self.project() != Some(weighing.project) || decided {
            (self.environments.weighing, self.environments.spread) = (None, Spread::No);
            return;
        }
        if !weighing.waiting.is_empty() {
            return;
        }
        let best = self.roomiest_project(weighing);
        let spread = if best.is_some() { Spread::Yes } else { Spread::Nowhere };
        let best = best.filter(|it| *it != weighing.project);
        let mut all = self.state.projects.values().filter(|it| !it.archived);
        let known = all.all(|it| self.repositories.contains_key(&it.id));
        if let Some(best) = best {
            if let Some(weighing) = &mut self.environments.weighing {
                weighing.project = best;
            }
            self.choose_project(Some(best));
        }
        self.environments.spread = spread;
        if known {
            self.environments.weighing = None;
        }
    }

    /// Whether the user chose more about the new thread than its project.
    fn decided(&self) -> bool {
        self.wished || self.origin.is_some() || self.base().is_some() || !self.attached().is_empty()
    }

    /// The same project, or the one that is it elsewhere.
    fn roomiest_project(&self, weighing: &Weighing) -> Option<ProjectId> {
        let home = |id: &ProjectId| self.repositories.get(id)?.as_ref()?.home.as_deref();
        let same = home(&weighing.project)?;
        let account = self.account()?.id.clone();
        let alike = self
            .state
            .projects
            .values()
            .filter(|it| !it.archived && home(&it.id).is_some_and(|it| it.eq_ignore_ascii_case(same)));
        roomiest(alike.filter_map(|it| {
            let place = self.home_of(Thing::Project(it.id));
            let (_, load) = weighing.heard.iter().find(|it| it.0 == place)?;
            let able = self.accounts_on(&place).contains(&account);
            Some((it.id, room(load, self.share_of(&place)).filter(|_| able)?))
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn load(cpus: u16, cpu: u8, used: u64) -> Load {
        Load { cpus, cpu, memory_used: used, memory_total: 100, ..Load::default() }
    }

    #[test]
    fn the_computer_with_the_most_room_is_taken() {
        let best = |all: &[(Load, Liking)]| {
            roomiest(all.iter().enumerate().filter_map(|(at, (load, share))| Some((at, room(load, *share)?))))
        };
        assert_eq!(best(&[(load(8, 50, 50), Liking::Normal), (load(32, 10, 20), Liking::Normal)]), Some(1));
        assert_eq!(best(&[(load(8, 0, 0), Liking::Prefer), (load(12, 0, 0), Liking::Normal)]), Some(0));
        assert_eq!(best(&[(load(8, 0, 0), Liking::Normal), (load(8, 0, 0), Liking::Normal)]), Some(0));
        // Full, busy, not to be taken, or from a daemon that does not count its processors.
        for (load, share) in [
            (load(8, 0, 96), Liking::Normal),
            (load(8, 97, 0), Liking::Normal),
            (load(8, 0, 0), Liking::Never),
            (load(0, 0, 0), Liking::Normal),
        ] {
            assert_eq!(best(&[(load, share)]), None);
        }
    }
}
