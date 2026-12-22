//! Puts a repository on a server that it is on none of yet, and takes what a server has for the branch of a thread.

use crucible_forge::Made;
use crucible_proto::{
    Failure, FailureKind, ForgeHost, HostKind, Publish, Published, Reason, Reply, ThreadId,
};

use super::{Answered, Engine, refused};
use crate::forge;

impl Engine {
    /// The servers a repository can be put on, and who is signed in there.
    pub async fn forge_hosts(&self) -> Answered {
        let (account, others) = tokio::join!(forge::account(), crucible_forge::hosts());
        let github = ForgeHost { kind: HostKind::Github, name: "github.com".into(), account };
        Ok(Reply::ForgeHosts { hosts: std::iter::once(github).chain(others).collect() })
    }

    pub async fn publish(&self, thread: ThreadId, asked: Publish) -> Answered {
        let named = asked.repository.trim().split_once('/');
        if named.is_none_or(|(owner, name)| owner.is_empty() || name.is_empty()) {
            return Err(Failure::new(FailureKind::Invalid, "a repository is called like owner/name"));
        }
        let (place, _held) = self.resting(thread).await?;
        let folder = &place.folder;
        let branch = crucible_git::branch(folder).await.map_err(refused)?.ok_or(Reason::NoBranch)?;
        // Said before anything is made that a push would then not go to.
        crucible_git::fit_to_push(folder).await.map_err(refused)?;
        let made = make(&asked).await?;
        let address = if asked.ssh { &made.ssh } else { &made.https };
        let remote = crucible_git::add_remote(folder, &asked.remote, address).await.map_err(refused)?;
        // The repository is there now, so a push that fails is no reason to make another one.
        let pushed = crucible_git::push_first(folder, &remote, &branch, &crucible_git::nobody).await;
        let problem = pushed.err().map(refused);
        let Made { name, page, .. } = made;
        Ok(Reply::Published { published: Published { name, page, remote, branch, problem } })
    }

    /// Takes the commits that the server has beyond the thread's branch, if nothing here is in their way.
    pub async fn catch_up(&self, thread: ThreadId) -> Answered {
        let (place, held) = self.resting(thread).await?;
        let taken = crucible_git::catch_up(&place.folder).await.map_err(refused)?;
        drop(held);
        match self.outgoing(thread, false).await? {
            Reply::Outgoing { outgoing } => Ok(Reply::CaughtUp { taken, outgoing }),
            other => Ok(other),
        }
    }
}

async fn make(asked: &Publish) -> Result<Made, Failure> {
    let name = asked.repository.trim();
    match asked.host.kind {
        HostKind::Github => forge::make(name, asked.private).await,
        _ => crucible_forge::make(&asked.host, name, asked.private).await,
    }
}
