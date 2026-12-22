//! A thread that branched off tells the one it came from what happened in it.

use crucible_kit::Look;
use crucible_proto::{Command, Thread, ThreadId, ThreadState, TurnState};
use crucible_theme::icons;
use rune::El;

use crate::app::App;
use crate::banner::{plain, told};

impl App {
    /// The thread the open one branched off from, if it can still be told something.
    pub fn branched_from(&self) -> Option<&Thread> {
        let from = self.state.threads.get(&self.thread()?.forked?)?;
        (from.state != ThreadState::Archived).then_some(from)
    }

    /// Whether something was finished in the open thread since it branched off, and nothing runs in it now.
    pub fn can_merge_back(&self) -> bool {
        let Some(since) = self.thread().map(|it| it.created) else { return false };
        let finished = |it: &crucible_proto::Turn| it.started >= since && it.state == TurnState::Finished;
        self.branched_from().is_some() && !self.chat.working() && self.chat.turns().iter().any(finished)
    }

    /// The user goes on in the other one, where the agent reads it with the next message.
    pub fn merge_back(&mut self) {
        let Some((thread, from)) = self.open.zip(self.branched_from().map(|it| it.id)) else { return };
        if self.can_merge_back() {
            self.run(Command::MergeBack { thread });
            self.open(from);
        }
    }
}

/// The threads that branched off from this one, the newest last.
pub fn branches(app: &App, of: ThreadId) -> Vec<ThreadId> {
    let mut found: Vec<&Thread> = app.state.threads.values().filter(|it| it.forked == Some(of)).collect();
    found.retain(|it| it.state != ThreadState::Archived);
    found.sort_by_key(|it| (it.created, it.id));
    found.into_iter().map(|it| it.id).collect()
}

/// Says that the agent has something to read with the next message.
pub fn bar(app: &App, look: &Look) -> Option<El> {
    let merged = app.thread().map(|it| &it.merged).filter(|it| !it.is_empty())?;
    let texts = look.texts;
    let titles: Vec<&str> = merged.iter().map(|it| it.title.as_str()).collect();
    let says = texts.merged_back.replacen("{}", &titles.join(", "), 1);
    let detail = texts.merged_back_detail.to_owned();
    Some(told(look, plain(look, &icons::GIT_MERGE), says, detail, Vec::new()).key("merged-back"))
}
