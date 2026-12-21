//! All settled threads on a page of their own, to look one up long after.

use crucible_proto::{ItemId, ProjectId, Said, SaidLine, Thread, ThreadId, Time};
use rune::{LocalTime, TextEdit, Tx};
use rune_kit::MenuState;

use crate::app::App;
use crate::others::Thing;
use crate::overview::{self, Shelf, shelf};
use crate::said::Seeker;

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
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Machine {
    #[default]
    Any,
    Here,
    Other(String),
}

#[derive(Default)]
pub struct Settled {
    pub shown: bool,
    pub search: TextEdit,
    pub project: Option<ProjectId>,
    pub machine: Machine,
    pub period: Period,
    /// Which of the filters' menus are open.
    menus: [MenuState; 3],
    /// How many times more were asked for.
    more: usize,
    asked: bool,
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
        if self.settled.shown {
            return;
        }
        self.settled = Settled::default();
        self.return_to_settled();
    }

    /// With what was looked for before.
    pub fn return_to_settled(&mut self) {
        self.new_thread(self.place());
        self.settled.shown = true;
    }

    /// Back to where the user was before.
    pub fn leave_settled(&mut self) {
        if self.can_go_to_last() {
            self.go_to_last();
        } else {
            self.settled.shown = false;
        }
    }

    fn limit_settled(&mut self, change: impl FnOnce(&mut Settled)) {
        change(&mut self.settled);
        (self.settled.more, self.settled.found) = (0, None);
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
        (self.settled.asked, self.settled.found) = (false, Some((words, said)));
        // The user may have typed on.
        self.search_settled();
    }

    /// The answer will not come any more.
    pub fn settled_lost(&mut self) {
        self.settled.asked = false;
        self.search_settled();
    }

    fn open_settled(&mut self, thread: ThreadId, item: Option<ItemId>, tx: &mut Tx) {
        match item {
            Some(item) => self.open_said(thread, item, tx),
            None => self.open(thread),
        }
    }
}
