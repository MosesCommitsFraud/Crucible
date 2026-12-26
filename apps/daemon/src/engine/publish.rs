//! Puts a repository on a server that it is on none of yet, and takes what a server has for the branch of a thread.

use std::path::Path;

use crucible_forge::Made;
use crucible_proto::{
    Failure, FailureKind, ForgeHost, HostKind, ProjectId, Publish, Published, Reason, Reply, ThreadId,
};

use super::{Answered, Engine, Message, refused};
use crate::forge;

impl Engine {
    /// The servers a repository can be put on, and who is signed in there.
    pub async fn forge_hosts(&self) -> Answered {
        let (account, others) = tokio::join!(forge::account(), crucible_forge::hosts());
        let github = ForgeHost { kind: HostKind::Github, name: "github.com".into(), account };
        Ok(Reply::ForgeHosts { hosts: std::iter::once(github).chain(others).collect() })
    }

    /// What whoever is signed in did on GitHub during the last year.
    pub async fn github_year(&self) -> Answered {
        Ok(Reply::GithubYear { year: forge::year().await? })
    }

    pub async fn publish(&self, thread: ThreadId, asked: Publish) -> Answered {
        named(&asked)?;
        let (place, _held) = self.held(thread).await?;
        put(&place.folder, asked).await
    }

    pub async fn publish_project(&self, project: ProjectId, asked: Publish) -> Answered {
        named(&asked)?;
        let root = self.ask(|reply| Message::Root { project, reply }).await?;
        put(&root, asked).await
    }

    /// Takes the commits that the server has beyond the thread's branch, if nothing here is in their way.
    pub async fn catch_up(&self, thread: ThreadId) -> Answered {
        let (place, held) = self.held(thread).await?;
        let taken = crucible_git::catch_up(&place.folder).await.map_err(refused)?;
        drop(held);
        match self.outgoing(thread, false).await? {
            Reply::Outgoing { outgoing } => Ok(Reply::CaughtUp { taken, outgoing }),
            other => Ok(other),
        }
    }
}

fn named(asked: &Publish) -> Result<(), Failure> {
    let named = asked.repository.trim().split_once('/');
    if named.is_none_or(|(owner, name)| owner.is_empty() || name.is_empty()) {
        return Err(Failure::new(FailureKind::Invalid, "a repository is called like owner/name"));
    }
    Ok(())
}

async fn put(folder: &Path, asked: Publish) -> Answered {
    let branch = crucible_git::branch(folder).await.map_err(refused)?.ok_or(Reason::NoBranch)?;
    let begun = crucible_git::head(folder).await.map_err(refused)?.is_some();
    if begun {
        // Said before anything is made that a push would then not go to.
        crucible_git::fit_to_push(folder).await.map_err(refused)?;
    }
    let made = make(&asked).await?;
    let address = if asked.ssh { &made.ssh } else { &made.https };
    let (remote, problem) = connect(folder, &asked.remote, address, &branch, begun).await?;
    let Made { name, page, .. } = made;
    Ok(Reply::Published { published: Published { name, page, remote, branch, problem } })
}

/// Tells the folder where its server is, and puts the branch there if it has a commit. Says what the server is called
/// and why the branch is not there.
async fn connect(
    folder: &Path,
    remote: &str,
    address: &str,
    branch: &str,
    begun: bool,
) -> Result<(String, Option<Failure>), Failure> {
    let remote = crucible_git::add_remote(folder, remote, address).await.map_err(refused)?;
    if !begun {
        return Ok((remote, None));
    }
    // The repository is there now, so a push that fails is no reason to make another one.
    let pushed = crucible_git::push_first(folder, &remote, branch, &crucible_git::nobody).await;
    Ok((remote, pushed.err().map(refused)))
}

async fn make(asked: &Publish) -> Result<Made, Failure> {
    let name = asked.repository.trim();
    match asked.host.kind {
        HostKind::Github => forge::make(name, asked.private).await,
        _ => crucible_forge::make(&asked.host, name, asked.private).await,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn a_folder_without_a_commit_only_learns_its_server() {
        let dir = tempfile::tempdir().unwrap();
        let (folder, server) = (dir.path().join("app"), dir.path().join("missing"));
        crucible_git::create(&folder).await.unwrap();
        assert_eq!(crucible_git::head(&folder).await.unwrap(), None);
        let branch = crucible_git::branch(&folder).await.unwrap().unwrap();
        let address = server.to_string_lossy();
        // There is no such server, so a push would say so.
        let done = connect(&folder, "origin", &address, &branch, false).await.unwrap();
        assert_eq!(done, ("origin".into(), None));
        let (remote, problem) = connect(&folder, "origin", &address, &branch, true).await.unwrap();
        assert_eq!(remote, "origin");
        assert!(problem.is_some());
    }
}
