//! Actions of a project that run by themselves: once a worktree is ready, and when a thread is done.

use std::path::{Path, PathBuf};

use anyhow::Result;
use crucible_proto::{
    Failure, ProjectAction, Reason, TerminalId, TerminalPlace, Thread, ThreadId, ThreadState,
};
use tokio::sync::Notify;

use super::{Engine, Message, Report, Worker};
use crate::setup;
use crate::terminals::{Around, Starts, Terminals};

/// Nobody looks yet. The first window that does says how large it is.
const ROOM: (u16, u16) = (120, 30);

/// What runs once a thread is done, and where.
pub struct Last {
    project: PathBuf,
    folder: PathBuf,
    actions: Vec<ProjectAction>,
}

/// What runs in a new worktree besides its setup.
pub struct Begins {
    pub thread: ThreadId,
    pub actions: Vec<ProjectAction>,
    pub terminals: Terminals,
}

impl Begins {
    /// Those the agent waits for. The user sees each as a step of the turn.
    pub async fn first(
        &self,
        repository: &Path,
        folder: &Path,
        report: &Report,
        stop: &Notify,
    ) -> Result<()> {
        for it in self.actions.iter().filter(|it| it.first) {
            setup::action(repository, folder, &it.command, report, stop).await?;
        }
        Ok(())
    }

    /// The others go on in terminals of the thread.
    pub fn beside(&self, repository: &Path, folder: &Path) {
        for it in self.actions.iter().filter(|it| !it.first) {
            begin(&self.terminals, self.thread, (repository, folder), Starts::Action(it.clone()));
        }
    }
}

fn begin(terminals: &Terminals, thread: ThreadId, (project, folder): (&Path, &Path), starts: Starts) {
    let place = TerminalPlace::Thread { thread };
    let around = Around { folder: folder.to_owned(), environment: setup::variables(project, folder) };
    if let Err(error) = terminals.open(TerminalId::new(), place, around, ROOM, None, starts) {
        log::warn!("thread {thread}: an action did not start by itself: {}", error.message);
    }
}

impl Engine {
    /// The thread is done now: what should not outlive that ends, and what belongs to it runs.
    pub async fn settled(&self, thread: ThreadId, terminals: &Terminals) {
        terminals.settle(TerminalPlace::Thread { thread });
        let last = self.ask(|reply| Message::Last { thread, reply }).await;
        let Ok(Last { project, folder, actions }) = last else { return };
        for it in actions {
            begin(terminals, thread, (&project, &folder), Starts::Once(it));
        }
    }
}

impl Worker {
    /// The thread's own worktree and what runs there once the thread is done.
    pub(super) fn last(&self, thread: ThreadId) -> Result<Last, Failure> {
        let tree = self
            .worktree(thread)
            .filter(|it| it.made() && it.folder != it.repository)
            .ok_or(Failure::from(Reason::NoFolder))?;
        // Whoever else still works there would lose what is cleaned up.
        let shares = |it: &&Thread| Path::new(&it.workdir) == tree.folder && it.state == ThreadState::Active;
        if self.state.threads.values().any(|it| shares(&it) && it.id != thread) {
            return Err(Reason::NoFolder.into());
        }
        let project = self.state.threads.get(&thread).and_then(|it| it.project);
        let project = project.and_then(|it| self.state.projects.get(&it)).filter(|it| it.trusted);
        let actions =
            project.into_iter().flat_map(|it| self.state.defaults.actions_of(it)).filter(|it| it.on_settle);
        Ok(Last { project: tree.repository, folder: tree.folder, actions: actions.cloned().collect() })
    }
}
