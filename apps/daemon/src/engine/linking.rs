//! Links threads to the pull requests they open, and keeps what became of those.

use crucible_proto::{
    Command, CommandId, Failure, LinkedItem, ProjectId, Pull, PullState, Reason, Thread, ThreadId,
};

use super::{Engine, Message, refused};

/// So many are looked at after a turn.
const LOOKED_AT: usize = 5;

/// The linked pull requests that were open when somebody last looked, the latest first.
pub fn open(thread: &Thread) -> Vec<(ProjectId, u64)> {
    let open = thread.links.iter().rev().filter_map(|it| match &it.item {
        LinkedItem::Pull(pull) if matches!(pull.state, PullState::Open | PullState::Draft) => {
            Some((it.project, pull.number))
        }
        _ => None,
    });
    open.take(LOOKED_AT).collect()
}

impl Engine {
    /// Links the pull requests that a command of the agent opened, if they are on the server of the project.
    pub(super) async fn link_opened(&self, thread: ThreadId, opened: &[String]) -> Result<(), Failure> {
        let project = self.ask(|reply| Message::ProjectOf { thread, reply }).await?;
        let root = self.ask(|reply| Message::Root { project, reply }).await?;
        let origin = crucible_git::origin(&root).await.map_err(refused)?;
        let Some(home) = origin.as_deref().and_then(crucible_forge::Remote::read) else { return Ok(()) };
        for number in crate::writing::subjects::pulls(opened, &home) {
            self.look_and_link(thread, project, number).await?;
        }
        Ok(())
    }

    /// Links the pull request that was just opened for the branch of the thread. It is open all the same if that fails.
    pub(super) async fn link_own(&self, thread: ThreadId, pull: Box<Pull>) {
        // A thread may have none.
        let Ok(project) = self.ask(|reply| Message::ProjectOf { thread, reply }).await else { return };
        let link = Command::Link { thread, project, item: LinkedItem::Pull(pull) };
        if let Err(failure) = self.run(CommandId::new(), link).await {
            log::warn!("thread {thread}: its pull request was not linked: {failure}");
        }
    }

    /// Keeps what became of them, as the agent may have merged some.
    pub(super) async fn refresh_links(&self, thread: ThreadId, open: Vec<(ProjectId, u64)>) {
        for (project, number) in open {
            if let Err(failure) = self.look_and_link(thread, project, number).await {
                log::warn!("thread {thread}: pull request {number} was not looked at: {failure}");
            }
        }
    }

    async fn look_and_link(&self, thread: ThreadId, project: ProjectId, number: u64) -> Result<(), Failure> {
        let root = self.ask(|reply| Message::Root { project, reply }).await?;
        let pull = crate::forge::detail(&root, number).await?.pull.ok_or(Reason::Unknown)?;
        let link = Command::Link { thread, project, item: LinkedItem::Pull(pull) };
        self.run(CommandId::new(), link).await.map(drop)
    }
}
