//! Shows at once what somebody changes in the folder of the open thread, be it in an editor or in a terminal. The daemon
//! watches the folder, and answers a question about it only once there is something to see.

use std::time::Duration;

use crucible_proto::{ThreadId, Time};
use rune::Tx;

use crate::app::{App, Connection};

/// Whoever writes all the time does not have everything read again each time. The daemon remembers it meanwhile.
const REST: Time = 2_000;
/// When to ask again if the daemon could not watch, or is too old to know how.
const AGAIN: Time = 60_000;

#[derive(Default)]
pub struct Stirs {
    /// Whose folder is watched. An answer about another one is an old one.
    asked: Option<ThreadId>,
    /// Which thread is not to be asked about before when.
    rests: Option<(ThreadId, Time)>,
    /// Nothing is watched, for a test that looks at what happens before the window knows of a change.
    #[cfg(test)]
    pub off: bool,
}

impl App {
    /// Has the folder of the open thread watched while its conversation is in front.
    pub fn watch_folder(&mut self, now: Time, tx: &mut Tx) {
        #[cfg(test)]
        if self.stirs.off {
            return;
        }
        let Some(thread) = self.open.filter(|it| self.looks_at_chat() && self.stirs.asked != Some(*it))
        else {
            return;
        };
        let Some(link) = self.link.as_ref().filter(|_| self.connection == Connection::Connected) else {
            return;
        };
        if let Some((_, due)) = self.stirs.rests.filter(|it| it.0 == thread && now < it.1) {
            return tx.wake_after(Duration::from_millis(due - now));
        }
        link.stirred(thread);
        (self.stirs.asked, self.stirs.rests) = (Some(thread), None);
    }

    /// Something changed in the folder of this thread, or it is not watched.
    pub fn stirred(&mut self, thread: ThreadId, watched: bool) {
        if self.stirs.asked.take_if(|it| *it == thread).is_none() {
            return;
        }
        let rest = if watched { REST } else { AGAIN };
        self.stirs.rests = Some((thread, (self.clock)() + rest));
        if !watched || self.open != Some(thread) {
            return;
        }
        self.look_at_own_changes();
        self.look_at_files();
        self.look_at_folder();
        // One with a branch of its own says which.
        let project = self.thread().filter(|it| it.branch.is_none()).and_then(|it| it.project);
        if let (Some(project), Some(link)) = (project, &self.link) {
            link.repository(project);
        }
    }

    /// Answers that were on their way are lost.
    pub fn stirs_lost(&mut self) {
        (self.stirs.asked, self.stirs.rests) = (None, None);
    }
}
