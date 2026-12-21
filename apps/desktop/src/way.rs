//! The way back to where the user was, and on again from there.

use crucible_proto::{ProjectId, ThreadId};

use crate::app::App;

/// What was in front of the user.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Stop {
    Thread(ThreadId),
    /// A new thread that is being written, in a project or in none.
    New(Option<ProjectId>),
    /// The page of the settled threads.
    Settled,
}

/// How far back it goes.
const LONG: usize = 100;

#[derive(Default)]
pub struct Way {
    behind: Vec<Stop>,
    ahead: Vec<Stop>,
    /// Going along the way does not start a new one.
    walks: bool,
}

impl App {
    fn stop_here(&self) -> Stop {
        match self.open {
            Some(thread) => Stop::Thread(thread),
            None if self.settled.shown => Stop::Settled,
            None => Stop::New(self.project()),
        }
    }

    fn is_there(&self, stop: Stop) -> bool {
        match stop {
            Stop::Thread(it) => self.state.threads.contains_key(&it),
            Stop::New(project) => project.is_none_or(|it| self.state.projects.contains_key(&it)),
            Stop::Settled => true,
        }
    }

    /// Is called before something else is opened.
    pub fn note_stop(&mut self) {
        if self.way.walks {
            return;
        }
        let here = self.stop_here();
        self.way.ahead.clear();
        if self.way.behind.last() != Some(&here) {
            self.way.behind.push(here);
        }
        if self.way.behind.len() > LONG {
            self.way.behind.remove(0);
        }
    }

    /// The last one of them that is another place than this and still exists.
    fn next_stop(&self, stops: &[Stop]) -> Option<usize> {
        let here = self.stop_here();
        stops.iter().rposition(|it| *it != here && self.is_there(*it))
    }

    pub fn can_go_to_last(&self) -> bool {
        self.next_stop(&self.way.behind).is_some()
    }

    pub fn can_go_to_next(&self) -> bool {
        self.next_stop(&self.way.ahead).is_some()
    }

    pub fn go_to_last(&mut self) {
        self.walk(|way| (&mut way.behind, &mut way.ahead));
    }

    pub fn go_to_next(&mut self) {
        self.walk(|way| (&mut way.ahead, &mut way.behind));
    }

    /// Goes to the end of the first list, and leaves this place in the second.
    fn walk(&mut self, lists: fn(&mut Way) -> (&mut Vec<Stop>, &mut Vec<Stop>)) {
        let here = self.stop_here();
        let mut way = std::mem::take(&mut self.way);
        let found = self.next_stop(lists(&mut way).0);
        if let Some(at) = found {
            let (from, to) = lists(&mut way);
            let stop = from[at];
            from.truncate(at);
            to.push(here);
            way.walks = true;
            self.way = way;
            match stop {
                Stop::Thread(thread) => self.go_to(thread),
                Stop::New(project) => self.new_thread(project),
                Stop::Settled => self.return_to_settled(),
            }
            self.way.walks = false;
        } else {
            self.way = way;
        }
    }
}
