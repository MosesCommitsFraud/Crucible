//! Committing what a thread did: all of it or some files, and on a branch of its own if that is asked for.

use std::path::Path;

use anyhow::Result;
use crucible_proto::{Failure, FailureKind, Reply, ThreadId, Touched};

use super::underway::Way;
use super::{Answered, Engine, Message, refused};
use crate::writing;

/// What a commit takes, and where it goes.
pub struct Part {
    pub message: String,
    /// An empty message is written from what changed.
    pub write: bool,
    /// `None` takes every file.
    pub paths: Option<Vec<String>>,
    /// First makes a branch that is named after the message.
    pub apart: bool,
}

impl Part {
    async fn commit(&self, folder: &Path, message: &str, way: &Way) -> Result<()> {
        let ear = |it| way.hear(it);
        match &self.paths {
            Some(paths) => crucible_git::commit_some(folder, message, paths, &ear).await,
            None => crucible_git::commit_all(folder, message, &ear).await,
        }
    }
}

impl Engine {
    pub async fn uncommitted(&self, thread: ThreadId) -> Answered {
        let place = self.ask(|reply| Message::Place { thread, turn: None, reply }).await?;
        let found = crucible_git::touched(&place.folder).await;
        let found = found.map_err(|error| Failure::new(FailureKind::Internal, format!("{error:#}")))?;
        let files = found.into_iter().map(|it| Touched { path: it.path, lines: it.lines }).collect();
        Ok(Reply::Uncommitted { files })
    }

    pub async fn commit(&self, thread: ThreadId, part: Part) -> Answered {
        let way = self.ways.begin(thread);
        let written = if part.write && part.message.trim().is_empty() {
            // The next turn does not wait for the words, only for the commit.
            let folder = self.resting(thread).await?.0.folder;
            way.writes(true);
            Some(self.commit_message(thread, &folder, part.paths.as_deref()).await?)
        } else {
            None
        };
        way.writes(false);
        let message = written.as_deref().unwrap_or(&part.message);
        let (place, _held) = self.resting(thread).await?;
        let folder = &place.folder;
        if part.apart {
            let (was, branch) = go_apart(folder, message).await.map_err(refused)?;
            if let Err(error) = part.commit(folder, message, &way).await {
                go_back(folder, was.as_deref(), &branch).await;
                return Err(refused(error));
            }
            if let Some(was) = was {
                // Only a thread with a branch of its own takes note of it.
                let _ = self.inbox.send(Message::Branched { thread, was, branch }).await;
            }
        } else {
            part.commit(folder, message, &way).await.map_err(refused)?;
        }
        self.outgoing(thread, false).await
    }
}

/// Makes a branch for a commit with this message and goes there, with everything that is not committed. Says where
/// the folder was and is.
async fn go_apart(folder: &Path, message: &str) -> Result<(Option<String>, String)> {
    let was = crucible_git::branch(folder).await?;
    let name = writing::branch::feature(message.trim().lines().next().unwrap_or_default());
    let name = crucible_git::free_name(folder, &name).await?;
    crucible_git::switch(folder, &name, true).await?;
    Ok((was, name))
}

/// Without its commit, the branch is of no use.
async fn go_back(folder: &Path, was: Option<&str>, branch: &str) {
    let Some(was) = was else { return };
    let back = match crucible_git::switch(folder, was, false).await {
        Ok(()) => crucible_git::drop_branch(folder, branch).await,
        Err(error) => Err(error),
    };
    if let Err(error) = back {
        log::warn!("the branch {branch} stays without a commit: {error:#}");
    }
}
