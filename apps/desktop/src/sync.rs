//! How the branch of the project in sight stands to the server's, and bringing the two together. What is new on the
//! server is asked for now and then while the project is in sight.

use std::time::Duration;

use crucible_proto::{ChoresWay, Failure, ProjectId, ThreadId, Time, Tracking};
use rune::Tx;

use crate::app::App;

#[derive(Default)]
pub struct Sync {
    of: Option<ProjectId>,
    pub tracking: Option<Tracking>,
    pub busy: bool,
    /// When the server was last asked.
    fetched: Option<Time>,
}

impl App {
    /// Asks how the project's branch stands, and the server too if that was long ago.
    pub fn look_at_sync(&mut self) {
        let project = self.project();
        if self.open.is_some() {
            return;
        }
        if self.sync.of != project {
            self.sync = Sync { of: project, ..Sync::default() };
        }
        let now = (self.clock)();
        let fetch = self.wants_news(self.sync.fetched).is_some_and(|it| it <= now);
        if let (Some(project), Some(link)) = (project, &self.link) {
            if fetch {
                self.sync.fetched = Some(now);
            }
            link.tracking(project, fetch);
        }
    }

    /// When the server is to be asked again after it was asked `last`, if it ever is.
    fn wants_news(&self, last: Option<Time>) -> Option<Time> {
        let every = Time::from(self.state.terms.chores.fetch) * 1000;
        (every > 0).then(|| last.map_or(0, |it| it + every))
    }

    /// Asks the server about the open thread's branch if that was long ago.
    pub fn ask_for_news(&mut self, thread: ThreadId) {
        let now = (self.clock)();
        let due = self.wants_news(self.fetched.get(&thread).copied()).is_some_and(|it| it <= now);
        if let Some(link) = self.link.as_ref().filter(|_| due && !self.is_beyond()) {
            self.fetched.insert(thread, now);
            self.leaving_asked += 1;
            link.outgoing(thread, self.leaving_asked, true);
        }
    }

    /// Asks again and again while somebody may see it.
    pub fn keep_news(&mut self, now: Time, tx: &mut Tx) {
        let watched = self.focused || self.state.terms.chores.way == ChoresWay::Performance;
        let last = match self.open {
            Some(thread) => self.fetched.get(&thread).copied(),
            None => self.sync.fetched.filter(|_| self.sync.of == self.project()),
        };
        // What was never asked for is not in sight, or has just come there.
        let Some(due) = last.filter(|_| watched).and_then(|it| self.wants_news(Some(it))) else { return };
        if due > now {
            tx.wake_after(Duration::from_millis(due - now));
        } else if let Some(thread) = self.open {
            self.ask_for_news(thread);
        } else {
            self.look_at_sync();
        }
    }

    pub fn tracking_known(
        &mut self,
        project: ProjectId,
        found: Result<Option<Tracking>, Failure>,
        synced: bool,
    ) {
        let here = self.sync.of == Some(project);
        if synced && here {
            self.sync.busy = false;
        }
        match found {
            Ok(tracking) if here => self.sync.tracking = tracking,
            // Only a sync that was asked for says why it failed, whatever is in sight by then.
            Err(failure) if synced => self.problem = Some(failure),
            _ => {}
        }
    }

    /// Whether the project in sight has a branch that is not just as the server has it.
    pub fn can_sync(&self) -> bool {
        let apart = |it: &Tracking| it.upstream.is_none() || it.ahead + it.behind > 0;
        self.open.is_none() && !self.sync.busy && self.sync.tracking.as_ref().is_some_and(apart)
    }

    pub fn sync_project(&mut self) {
        if self.sync.busy {
            return;
        }
        if let (Some(project), Some(link)) = (self.sync.of, &self.link) {
            self.sync.busy = true;
            link.sync(project);
        }
    }
}
