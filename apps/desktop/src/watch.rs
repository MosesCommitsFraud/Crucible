//! Threads whose pull request the daemon watches for their agent. What fails in its checks, what reviewers say and
//! conflicts with its base go to the agent, each once, also while no window is open.

use crucible_proto::{Command, ThreadId};

use crate::app::App;

impl App {
    pub fn watches(&self, thread: ThreadId) -> bool {
        self.state.threads.get(&thread).is_some_and(|it| it.watching.is_some())
    }

    pub fn toggle_watch(&mut self, thread: ThreadId) {
        let on = !self.watches(thread);
        self.run(Command::Watch { thread, on });
    }
}
