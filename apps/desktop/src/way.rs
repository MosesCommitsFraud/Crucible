//! The way back to where the user was, and on again from there.

use crucible_proto::{ProjectId, ThreadId};

use crate::app::App;

/// A page in place of the chat, about more than one project.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Board {
    /// All settled threads.
    Settled,
    /// What agents finished and the user did not review yet.
    Reviews,
    Pulls,
    Issues,
    Inbox,
}

/// What was in front of the user.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Stop {
    Thread(ThreadId),
    /// A new thread that is being written, in a project or in none. If something was in it, that one.
    New(Option<ProjectId>, Option<ThreadId>),
    Board(Board),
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
        match (self.open, self.board) {
            (Some(thread), _) => Stop::Thread(thread),
            (None, Some(board)) => Stop::Board(board),
            (None, None) => Stop::New(self.project(), self.written_draft()),
        }
    }

    fn is_there(&self, stop: Stop) -> bool {
        match stop {
            Stop::Thread(it) => self.state.threads.contains_key(&it),
            Stop::New(_, Some(draft)) => self.is_writing(draft) || self.unsent.get(draft).is_some(),
            Stop::New(project, None) => project.is_none_or(|it| self.state.projects.contains_key(&it)),
            Stop::Board(_) => true,
        }
    }

    /// Is called before something else is opened.
    pub fn note_stop(&mut self) {
        self.recents.visited(self.open);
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

    /// Shows such a page with what it showed before.
    pub fn show_board(&mut self, board: Board) {
        self.new_thread(self.place());
        self.board = Some(board);
        self.look_at_pulls();
        self.look_at_issues();
    }

    /// Back to where the user was before.
    pub fn leave_board(&mut self) {
        if self.can_go_to_last() {
            self.go_to_last();
        } else {
            self.board = None;
        }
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
                Stop::New(_, Some(draft)) => self.open_unsent(draft),
                Stop::New(project, None) => self.new_thread(project),
                Stop::Board(board) => self.show_board(board),
            }
            self.way.walks = false;
        } else {
            self.way = way;
        }
    }
}
