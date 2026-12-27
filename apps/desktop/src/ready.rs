//! Has the open pull requests and issues of all projects ready before anybody opens them, one after another. Every
//! question to a forge takes about a second, whoever asks it, so the only way not to wait is to have asked before.

use std::collections::HashMap;
use std::time::Duration;

use crucible_proto::{LinkKey, ProjectId, Time};
use rune::Tx;

use crate::app::App;
use crate::overview;

/// How often the lists of all projects are asked for.
const ROUND: Time = 3 * 60_000;
/// Between two pages, so that what the user opens meanwhile is not held up.
const PAUSE: Time = 300;
/// An answer that took so long does not come any more.
const LOST: Time = 30_000;
/// How many pull requests and how many issues, those that changed last. More are kept than that, so that those that
/// were opened stay too.
const MOST: usize = 25;

#[derive(Default)]
pub struct Ready {
    /// When the lists were asked for last.
    round: Option<Time>,
    /// What is on its way, and since when.
    awaited: Option<(LinkKey, Time)>,
    /// When the last answer came.
    came: Time,
    /// What was asked for, and when it had changed last by then. Without that a page that fails is asked for forever.
    asked: HashMap<LinkKey, Time>,
}

impl App {
    pub fn keep_ready(&mut self, now: Time, tx: &mut Tx) {
        if self.link.is_none() {
            return;
        }
        let next = self.ready.round.map_or(0, |it| it + ROUND);
        if next <= now {
            self.ready.round = Some(now);
            for project in self.ready_places() {
                self.ask_for_open_pulls(project);
                self.ask_for_open_issues(project);
            }
        }
        let round = self.ready.round.unwrap_or(now) + ROUND;
        let wait = match self.ready.awaited {
            Some((_, since)) if now < since + LOST => since + LOST,
            _ if now < self.ready.came + PAUSE => self.ready.came + PAUSE,
            _ => {
                self.ready.awaited = None;
                match self.next_ready() {
                    Some((of, changed)) => {
                        self.ready.asked.insert(of, changed);
                        self.ready.awaited = Some((of, now));
                        if let Some(link) = &self.link {
                            if of.issue {
                                link.issue_detail(of.project, of.number);
                            } else {
                                link.pull_detail(of.project, of.number);
                            }
                        }
                        now + LOST
                    }
                    None => round,
                }
            }
        };
        tx.wake_after(Duration::from_millis(wait.min(round).saturating_sub(now).max(PAUSE)));
    }

    /// Something was heard about one, whoever asked.
    pub fn heard_ready(&mut self, of: LinkKey) {
        if self.ready.awaited.is_some_and(|it| it.0 == of) {
            (self.ready.awaited, self.ready.came) = (None, (self.clock)());
        }
    }

    /// Those that have a forge, as far as anybody knows.
    fn ready_places(&self) -> Vec<ProjectId> {
        let all = overview::projects(self).into_iter().map(|it| it.id);
        all.filter(|it| self.no_pulls_of(*it).is_none()).collect()
    }

    /// The one that changed last of those whose page is not known as it is now, and when it changed.
    fn next_ready(&self) -> Option<(LinkKey, Time)> {
        let places = self.ready_places();
        let newest = |mut all: Vec<(LinkKey, Time)>| {
            all.sort_by_key(|it| std::cmp::Reverse((it.1, it.0.number)));
            all.truncate(MOST);
            all
        };
        let pulls = places.iter().flat_map(|project| {
            let waiting = self.pull_list.waiting(*project).unwrap_or_default().iter();
            waiting.map(|it| (LinkKey { project: *project, issue: false, number: it.number }, it.updated))
        });
        let issues = places.iter().flat_map(|project| {
            let open = self.open_issues(*project).iter();
            open.map(|it| {
                let of = LinkKey { project: *project, issue: true, number: it.number };
                (of, it.updated.unwrap_or_default())
            })
        });
        let (pulls, issues) = (newest(pulls.collect()), newest(issues.collect()));
        pulls.into_iter().chain(issues).find(|(of, changed)| {
            let was = self.ready.asked.get(of).is_some_and(|it| it >= changed);
            !was && !self.is_known_as_of(*of, *changed) && !self.views_it(*of)
        })
    }

    fn is_known_as_of(&self, of: LinkKey, changed: Time) -> bool {
        if of.issue {
            let known = self.ahead.issue(of).and_then(|it| it.issue.as_ref());
            known.is_some_and(|it| it.updated.unwrap_or_default() >= changed)
        } else {
            let known = self.ahead.pull(of).and_then(|it| it.pull.as_ref());
            known.is_some_and(|it| it.updated >= changed)
        }
    }

    fn views_it(&self, of: LinkKey) -> bool {
        let viewing = if of.issue { self.issues.viewing } else { self.pulls.viewing };
        viewing == Some((of.project, of.number))
    }
}

#[cfg(test)]
mod tests {
    use crucible_proto::{Pull, PullDetail, PullQuery};

    use super::*;
    use crate::link::{News, PullsAsked, PullsFound};

    #[test]
    fn what_changed_last_is_made_ready_first_and_only_once() {
        let mut app = crate::tests::scene("harbor-pulls-page");
        let project = app.pull_places().next().unwrap();
        let of = |number| LinkKey { project, issue: false, number };
        let list = |app: &mut App, all: &[(u64, Time)]| {
            let pull = |(number, updated): &(u64, Time)| Pull {
                number: *number,
                updated: *updated,
                ..Pull::default()
            };
            let found = PullsFound { pulls: all.iter().map(pull).collect(), more: false };
            app.ask_for_open_pulls(project);
            app.hear(News::Pulls(project, PullsAsked { query: PullQuery::open(), most: 50 }, Ok(found)));
        };
        const LATE: Time = Time::MAX / 2;
        list(&mut app, &[(901, LATE + 1), (902, LATE + 3), (903, LATE + 2)]);
        assert_eq!(app.next_ready(), Some((of(902), LATE + 3)));
        // Its page is known now, as it is.
        let detail = |number, updated| PullDetail {
            pull: Some(Box::new(Pull { number, updated, ..Pull::default() })),
            ..PullDetail::default()
        };
        app.keep_pull_ahead(of(902), detail(902, LATE + 3), 1);
        assert_eq!(app.next_ready().map(|it| it.0), Some(of(903)));
        // One that could not be had is not asked for again, until something changes.
        app.ready.asked.insert(of(903), LATE + 2);
        assert_eq!(app.next_ready().map(|it| it.0), Some(of(901)));
        list(&mut app, &[(901, LATE + 1), (902, LATE + 3), (903, LATE + 4)]);
        assert_eq!(app.next_ready().map(|it| it.0), Some(of(903)));
        // The one in sight is asked for by its page.
        app.pulls.viewing = Some((project, 903));
        assert_eq!(app.next_ready().map(|it| it.0), Some(of(901)));
    }

    #[test]
    fn the_answer_makes_way_for_the_next() {
        let mut app = crate::tests::scene("harbor-pulls-page");
        let project = app.pull_places().next().unwrap();
        let of = |number| LinkKey { project, issue: false, number };
        app.ready.awaited = Some((of(1), 5));
        app.heard_ready(of(2));
        assert!(app.ready.awaited.is_some());
        app.heard_ready(of(1));
        assert!(app.ready.awaited.is_none() && app.ready.came > 0);
    }
}
