//! What the forge finds while the user writes: people, labels, and what a text can refer to. Each is asked for once
//! without any words, and again with those that were written once the user pauses.

use std::time::Duration;

use crucible_proto::{Failure, ProjectId, Suggest, Suggested, Time};
use rune::Tx;

use crate::app::App;

pub mod completing;
pub mod popup;

const PAUSE: Time = 200;
/// How long an answer is taken for the newest.
const FRESH: Time = 5 * 60_000;
/// How many answers are kept.
const KEPT: usize = 60;
/// Longer words are none.
const LONGEST: usize = 100;

struct Answer {
    project: ProjectId,
    what: Suggest,
    words: String,
    asked: Time,
    /// The last answer stays while it is asked again.
    found: Option<Result<Suggested, Failure>>,
    asking: bool,
}

#[derive(Default)]
pub struct Suggestions {
    /// The newest last.
    answers: Vec<Answer>,
    due: Option<(Suggest, String, Time)>,
    pub completing: completing::Completing,
}

/// What is known by now.
#[derive(Default)]
pub struct Known<'a> {
    pub all: Vec<&'a Suggested>,
    pub asking: bool,
    pub failed: Option<&'a Failure>,
}

impl Suggestions {
    /// What was found for these words, or for what was written before them, until the forge has answered.
    pub fn known(&self, project: ProjectId, what: Suggest, words: &str) -> Known<'_> {
        let words = cut(words);
        let of = |it: &&Answer| it.project == project && it.what == what;
        let fits = self.answers.iter().filter(of).filter(|it| words.starts_with(&it.words));
        let mut known = Known { asking: true, ..Known::default() };
        for it in fits {
            if it.words == words {
                known.asking = it.asking && it.found.is_none();
            }
            match &it.found {
                Some(Ok(found)) => known.all.push(found),
                Some(Err(failure)) => known.failed = Some(failure),
                None => {}
            }
        }
        known
    }

    fn is_fresh(&self, project: ProjectId, what: Suggest, words: &str, now: Time) -> bool {
        let of = |it: &&Answer| it.project == project && it.what == what && it.words == words;
        self.answers.iter().find(of).is_some_and(|it| it.asking || it.asked + FRESH > now)
    }

    fn begin(&mut self, project: ProjectId, what: Suggest, words: &str, now: Time) {
        let of = |it: &Answer| it.project == project && it.what == what && it.words == words;
        let before = self.answers.iter().position(of).map(|at| self.answers.remove(at));
        let found = before.and_then(|it| it.found);
        self.answers.push(Answer { project, what, words: words.to_owned(), asked: now, found, asking: true });
        if self.answers.len() > KEPT {
            self.answers.remove(0);
        }
    }
}

fn cut(words: &str) -> String {
    words.trim().to_lowercase().chars().take(LONGEST).collect()
}

impl App {
    /// Asks for what the user writes now, in a text or above a list of filters.
    pub fn keep_suggesting(&mut self, now: Time, tx: &mut Tx) {
        let written = self.completes().map(|(project, it)| (vec![project], it.what(), it.words));
        let Some((projects, what, words)) = written.or_else(|| self.filter_looks_for()) else {
            self.suggestions.due = None;
            return;
        };
        let words = cut(&words);
        for project in &projects {
            self.suggest(*project, what, "", now);
        }
        if words.is_empty() || projects.iter().all(|it| self.suggestions.is_fresh(*it, what, &words, now)) {
            self.suggestions.due = None;
            return;
        }
        let same = self.suggestions.due.as_ref().filter(|it| it.0 == what && it.1 == words);
        let due = same.map_or(now + PAUSE, |it| it.2);
        if due > now {
            self.suggestions.due = Some((what, words, due));
            tx.wake_after(Duration::from_millis(due - now));
            return;
        }
        self.suggestions.due = None;
        for project in projects {
            self.suggest(project, what, &words, now);
        }
    }

    fn suggest(&mut self, project: ProjectId, what: Suggest, words: &str, now: Time) {
        let Some(link) = &self.link else { return };
        if !self.suggestions.is_fresh(project, what, words, now) {
            link.suggest(project, what, words.to_owned());
            self.suggestions.begin(project, what, words, now);
        }
    }

    pub fn suggested(
        &mut self,
        project: ProjectId,
        what: Suggest,
        words: &str,
        found: Result<Suggested, Failure>,
    ) {
        self.suggestions.begin(project, what, words, self.now);
        if let Some(it) = self.suggestions.answers.last_mut() {
            (it.found, it.asking) = (Some(found), false);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crucible_proto::Person;

    #[test]
    fn what_was_found_before_stays_until_the_forge_has_answered() {
        let mut app = App::new();
        let (project, what) = (ProjectId::new(), Suggest::People);
        let found = |login: &str| {
            Ok(Suggested {
                people: vec![Person { login: login.into(), ..Person::default() }],
                ..Suggested::default()
            })
        };
        assert!(app.suggestions.known(project, what, "").asking);
        app.suggestions.begin(project, what, "", 0);
        app.suggested(project, what, "", found("mona"));
        let known = app.suggestions.known(project, what, "Mo");
        assert!(known.asking && known.all[0].people[0].login == "mona");
        app.suggestions.begin(project, what, "mo", 0);
        app.suggested(project, what, "mo", found("moritz"));
        let known = app.suggestions.known(project, what, "Mo");
        assert!(!known.asking && known.all.len() == 2);
        // An answer to something else is none.
        assert!(app.suggestions.known(project, Suggest::Labels, "").all.is_empty());
        let now = app.now;
        assert!(app.suggestions.is_fresh(project, what, "mo", now + FRESH - 1));
        assert!(!app.suggestions.is_fresh(project, what, "mo", now + FRESH));
    }
}
