//! All settled threads on a page of their own, to look one up long after.

use crucible_proto::{ProjectId, Said, SaidLine, Thread, ThreadId, Time};
use rune::{LocalTime, TextEdit, Tx};
use rune_kit::MenuState;
use serde::{Deserialize, Serialize};

use crate::app::App;
use crate::others::Thing;
use crate::overview::{self, Shelf, shelf};
use crate::said::Seeker;
use crate::way::Board;

mod page;

pub use page::page;

const DAY: Time = 24 * 60 * 60 * 1000;
/// How many are listed before more are asked for.
const PAGE: usize = 50;

/// How long ago they were settled.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Period {
    #[default]
    Any,
    Last(u16),
    Older(u16),
}

impl Period {
    const ALL: [Self; 5] = [Self::Any, Self::Last(7), Self::Last(30), Self::Last(90), Self::Older(90)];

    fn has(self, at: Time, now: Time) -> bool {
        let since = |days: u16| now.saturating_sub(Time::from(days) * DAY);
        match self {
            Self::Any => true,
            Self::Last(days) => at >= since(days),
            Self::Older(days) => at < since(days),
        }
    }
}

/// On which computer they are.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Machine {
    #[default]
    Any,
    Here,
    Other(String),
}

#[derive(Default)]
pub struct Settled {
    pub search: TextEdit,
    pub project: Option<ProjectId>,
    pub machine: Machine,
    pub period: Period,
    /// Only those with a pull request, or only those without one.
    pub pull: Option<bool>,
    /// Which of the filters' menus are open.
    menus: [MenuState; 4],
    /// How many times more were asked for.
    more: usize,
    pub(crate) asked: bool,
    /// The search under way goes by filters of before.
    outdated: bool,
    /// Where these words were said.
    found: Option<(String, Said)>,
}

/// One line of the page, and where in it the words were said if its name does not have them.
pub struct Hit<'a> {
    pub thread: &'a Thread,
    pub said: Option<&'a SaidLine>,
}

fn at(thread: &Thread) -> Time {
    thread.settled.unwrap_or(thread.updated)
}

/// Those that the filters leave, the last one first.
fn wanted(app: &App) -> Vec<&Thread> {
    let page = &app.settled;
    let on = |it: &Thread| match (&page.machine, app.machine_of(Thing::Thread(it.id))) {
        (Machine::Any, _) | (Machine::Here, None) => true,
        (Machine::Other(wanted), Some(other)) => wanted == other,
        _ => false,
    };
    let wanted = |it: &&Thread| {
        shelf(app, it) == Shelf::Settled
            && page.project.is_none_or(|project| it.project == Some(project))
            && page.period.has(at(it), app.now)
            && page.pull.is_none_or(|with| app.pull_of(it).is_some() == with)
            && on(it)
    };
    let mut threads: Vec<_> = app.state.threads.values().filter(wanted).collect();
    threads.sort_by_key(|it| std::cmp::Reverse(at(it)));
    threads
}

/// What the page lists, and whether there is more. With words, those that are called so come first.
pub fn listed(app: &App) -> (Vec<Hit<'_>>, bool) {
    let (page, all) = (&app.settled, wanted(app));
    let words = page.search.text.trim();
    if words.is_empty() {
        let most = PAGE * (page.more + 1);
        let more = all.len() > most;
        return (all.into_iter().take(most).map(|thread| Hit { thread, said: None }).collect(), more);
    }
    let (named, others): (Vec<_>, Vec<_>) =
        all.into_iter().partition(|it| overview::has_words(app, it, words));
    let said = |thread: ThreadId| {
        let (_, said) = page.found.as_ref().filter(|it| it.0 == words)?;
        said.lines.iter().find(|it| it.thread == thread)
    };
    let hits = named.into_iter().map(|thread| Hit { thread, said: None });
    let hits = hits
        .chain(others.into_iter().filter_map(|thread| Some(Hit { thread, said: Some(said(thread.id)?) })));
    (hits.collect(), false)
}

/// The month something was settled in on the user's clock: the year, and the month from 0 on.
fn month(at: Time) -> (i32, usize) {
    let at = LocalTime::at(i64::try_from(at).unwrap_or(i64::MAX));
    (at.year, (at.month as usize).saturating_sub(1))
}

impl App {
    pub fn show_settled(&mut self) {
        if self.board != Some(Board::Settled) {
            self.settled = Settled::default();
            self.show_board(Board::Settled);
        }
    }

    fn limit_settled(&mut self, change: impl FnOnce(&mut Settled)) {
        change(&mut self.settled);
        (self.settled.more, self.settled.found) = (0, None);
        self.settled.outdated = self.settled.asked;
        self.search_settled();
    }

    /// Asks where the words were said, unless an answer is still on its way.
    fn search_settled(&mut self) {
        let words = self.settled.search.text.trim().to_owned();
        if words.is_empty() {
            self.settled.found = None;
        } else if !self.settled.asked && self.settled.found.as_ref().is_none_or(|it| it.0 != words) {
            let among = wanted(self).into_iter().map(|it| it.id).collect();
            if let Some(link) = &self.link {
                link.search_threads(words, Seeker::Settled, Some(among));
                self.settled.asked = true;
            }
        }
    }

    pub fn settled_found(&mut self, words: String, said: Said) {
        let outdated = std::mem::take(&mut self.settled.outdated);
        (self.settled.asked, self.settled.found) = (false, (!outdated).then_some((words, said)));
        // The user may have typed on.
        self.search_settled();
    }

    /// The answer will not come any more.
    pub fn settled_lost(&mut self) {
        (self.settled.asked, self.settled.outdated) = (false, false);
        self.search_settled();
    }

    fn open_settled(&mut self, thread: ThreadId, said: Option<&SaidLine>, tx: &mut Tx) {
        match said {
            Some(said) => {
                let words = self.settled.search.text.trim().to_owned();
                self.open_said(said, &words, tx);
            }
            None => self.open(thread),
        }
    }
}
