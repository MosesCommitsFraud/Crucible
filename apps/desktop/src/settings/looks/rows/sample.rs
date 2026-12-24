//! Threads that only show what a row looks like.

use crucible_kit::Texts;
use crucible_proto::{Checks, Project, ProjectIcon, ProjectId, PullState, Time};
use crucible_theme::icons;

use crate::app::App;
use crate::overview::{Status, Wants};
use crate::sidebar::facts::{Facts, Tied};

const MINUTE: Time = 60_000;

#[derive(Clone, Copy)]
enum State {
    Works,
    /// Its subagents work, and it waits for them.
    Waits,
    Asks,
    Approval,
    Failed,
    Done,
    Woke,
    Rests,
}

#[derive(Clone, Copy)]
pub struct Sample {
    title: usize,
    state: State,
    /// Which of the two projects it is in.
    site: bool,
    branch: Option<&'static str>,
    pull: Option<(u64, PullState)>,
    minutes: Time,
    /// It is on another computer, where there are several.
    away: bool,
    helpers: usize,
    pinned: bool,
}

const BRANCHES: [&str; 5] = [
    "crucible/mobile-workflows",
    "fix/deploy-check",
    "feature/settings-rename",
    "perf/build-cache",
    "fix/sidebar-jumps-when-the-window-is-resized-in-split-view",
];

const PLAIN: Sample = Sample {
    title: 0,
    state: State::Rests,
    site: false,
    branch: None,
    pull: None,
    minutes: 0,
    away: false,
    helpers: 0,
    pinned: false,
};

/// One in every state.
const FIRST: [Sample; 8] = [
    Sample {
        state: State::Works,
        branch: Some(BRANCHES[0]),
        pull: Some((18642, PullState::Open)),
        minutes: 4,
        pinned: true,
        ..PLAIN
    },
    Sample {
        title: 3,
        state: State::Asks,
        site: true,
        branch: Some(BRANCHES[2]),
        minutes: 12,
        away: true,
        ..PLAIN
    },
    Sample {
        title: 2,
        state: State::Done,
        branch: Some(BRANCHES[1]),
        pull: Some((18630, PullState::Merged)),
        minutes: 35,
        ..PLAIN
    },
    Sample {
        title: 6,
        state: State::Approval,
        site: true,
        branch: Some(BRANCHES[3]),
        pull: Some((18660, PullState::Draft)),
        minutes: 50,
        away: true,
        ..PLAIN
    },
    Sample { title: 5, state: State::Woke, site: true, minutes: 180, ..PLAIN },
    Sample {
        title: 4,
        state: State::Waits,
        branch: Some(BRANCHES[3]),
        minutes: 9,
        away: true,
        helpers: 2,
        ..PLAIN
    },
    Sample {
        title: 7,
        state: State::Failed,
        branch: Some(BRANCHES[4]),
        pull: Some((18501, PullState::Closed)),
        minutes: 300,
        ..PLAIN
    },
    Sample { title: 1, minutes: 2880, ..PLAIN },
];

/// The first ones, or others that `seed` mixes: the same ones each time.
pub fn samples(seed: Option<u32>) -> Vec<Sample> {
    let Some(seed) = seed else { return FIRST.to_vec() };
    let mut dice = Dice(seed);
    let mut titles: Vec<usize> = (0..FIRST.len()).collect();
    for at in (1..titles.len()).rev() {
        titles.swap(at, dice.below(at + 1));
    }
    titles.into_iter().map(|title| mixed(title, &mut dice)).collect()
}

fn mixed(title: usize, dice: &mut Dice) -> Sample {
    use State::{Approval, Asks, Done, Failed, Rests, Waits, Woke, Works};
    let state = [Works, Waits, Asks, Approval, Failed, Done, Woke, Rests, Rests][dice.below(9)];
    let runs = matches!(state, Works | Waits | Asks | Approval);
    let pull = dice.chance(0.5).then(|| {
        let states = [PullState::Open, PullState::Open, PullState::Merged, PullState::Closed];
        let state = if dice.chance(0.2) { PullState::Draft } else { states[dice.below(4)] };
        (18_000 + dice.below(900) as u64, state)
    });
    Sample {
        title,
        state,
        site: !dice.chance(0.6),
        branch: dice.chance(0.7).then(|| BRANCHES[dice.below(BRANCHES.len())]),
        pull,
        // What runs began minutes ago. Anything else may be days old.
        minutes: if runs { 1 + dice.below(45) } else { 2 + dice.below(4000) } as Time,
        away: dice.chance(0.4),
        helpers: if matches!(state, Waits) { 1 + dice.below(3) } else { 0 },
        pinned: dice.chance(0.15),
    }
}

/// Mulberry32: one seed gives one row of numbers.
struct Dice(u32);

impl Dice {
    fn roll(&mut self) -> f64 {
        self.0 = self.0.wrapping_add(0x6d2b_79f5);
        let it = (self.0 ^ (self.0 >> 15)).wrapping_mul(self.0 | 1);
        let it = it ^ it.wrapping_add((it ^ (it >> 7)).wrapping_mul(it | 61));
        f64::from(it ^ (it >> 14)) / 4_294_967_296.0
    }

    fn below(&mut self, most: usize) -> usize {
        (self.roll() * most as f64) as usize
    }

    fn chance(&mut self, of: f64) -> bool {
        self.roll() < of
    }
}

/// The projects of the samples.
pub fn projects() -> [Project; 2] {
    let project = |name: &str, letters: &str, color: &str| Project {
        id: ProjectId::new(),
        name: name.to_owned(),
        root: String::new(),
        trusted: false,
        folder: None,
        keep_builds: false,
        tracked: Vec::new(),
        actions: Vec::new(),
        own_actions: false,
        setup: None,
        icon: Some(ProjectIcon::Letters { text: letters.to_owned(), color: color.to_owned() }),
        pinned: false,
        archived: false,
    };
    [project("crucible", "CR", "blue"), project("website", "WS", "emerald")]
}

impl Sample {
    pub fn facts<'a>(
        &self,
        app: &'a App,
        projects: &'a [Project; 2],
        (several, chosen): (bool, bool),
        texts: &Texts,
    ) -> Facts<'a> {
        let since = app.now.saturating_sub(self.minutes * MINUTE);
        let machine = if several && self.away {
            (&icons::LAPTOP, texts.row_other_machine.to_owned())
        } else {
            (app.picture_of(&None), app.name_of(&None))
        };
        let status = match self.state {
            State::Works | State::Waits => Status::Working(since),
            State::Asks => Status::Question,
            State::Approval => Status::Permission,
            State::Failed => Status::Failed,
            State::Done | State::Woke | State::Rests => Status::Idle(since),
        };
        Facts {
            title: title(self.title, texts),
            thread: None,
            pinned: self.pinned,
            unread: matches!(self.state, State::Done),
            wants: Wants::of(status, matches!(self.state, State::Done | State::Woke)),
            asks: matches!(self.state, State::Approval).then_some("cargo publish".into()),
            branch: self.branch,
            project: Some(&projects[usize::from(self.site)]),
            away: None,
            goal: false,
            status,
            unsent: false,
            woke: matches!(self.state, State::Woke),
            lit: chosen,
            machine,
            far: several && self.away,
            since,
            step: matches!(self.state, State::Works).then_some("cargo test"),
            terminals: false,
            helpers: self.helpers,
            expects: false,
            pulls: self.pull.map(|(number, state)| tied(number, state)).into_iter().collect(),
            ended: 0,
            issues: Vec::new(),
            account: app.accounts.first(),
            now: app.now,
        }
    }
}

fn tied(number: u64, state: PullState) -> Tied {
    Tied { number, title: String::new(), state, checks: Checks::default(), linked: None }
}

pub fn title(at: usize, texts: &Texts) -> &'static str {
    [
        texts.row_sample_mobile,
        texts.row_sample_question,
        texts.row_sample_check,
        texts.row_sample_sections,
        texts.row_sample_cache,
        texts.row_sample_copy,
        texts.row_sample_editor,
        texts.row_sample_jumps,
    ][at]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_mix_has_each_title_once_and_stays_the_same() {
        let titles = |seed| samples(Some(seed)).iter().map(|it| it.title).collect::<Vec<_>>();
        let mut all = titles(7);
        assert_eq!(all, titles(7));
        assert_ne!(all, titles(8));
        all.sort_unstable();
        assert_eq!(all, (0..FIRST.len()).collect::<Vec<_>>());
    }
}
