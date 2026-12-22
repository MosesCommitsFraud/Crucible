//! What the work in a folder is compared to, and the commits it has beyond that.

use std::path::Path;

use anyhow::{Result, bail};

use crate::history::{FORMAT, listed};
use crate::outgoing::remote;
use crate::sync::usual;
use crate::{Logged, Refusal, branch, done, fork_point, run, text, tip};

/// Where the changes in a folder start.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Base {
    /// The branch, as it is known here. `None` if the changes are those since the last commit.
    pub name: Option<String>,
    /// The commit both have in common.
    pub commit: String,
}

/// The commits of a folder that a [`Base`] does not have, the newest first.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Beyond {
    pub commits: Vec<Logged>,
    /// There are older ones.
    pub more: bool,
}

/// Compares to the branch `against`. Without one, a worktree is compared to the branch `start` that it began at, or
/// to what its `repository` is on, and a folder of its own to the usual branch of its server.
pub async fn base(
    folder: &Path,
    repository: Option<&Path>,
    start: Option<&str>,
    against: Option<&str>,
) -> Result<Base> {
    if let Some(name) = against {
        let Some(commit) = tip(folder, name).await? else { bail!(Refusal::NoBranch) };
        let Some(commit) = common(folder, &commit).await? else { bail!("{name} has no commit in common") };
        return Ok(Base { name: Some(name.to_owned()), commit });
    }
    if let Some(repository) = repository {
        let commit = fork_point(repository, folder, start).await?;
        let known = match start {
            Some(start) => tip(repository, start).await?.is_some(),
            None => false,
        };
        let name = if known { start.map(str::to_owned) } else { branch(repository).await? };
        return Ok(Base { name, commit });
    }
    let since_commit = Base { name: None, commit: "HEAD".into() };
    let Some(on) = branch(folder).await? else { return Ok(since_commit) };
    let Some(server) = remote(folder, &on).await? else { return Ok(since_commit) };
    let Some(name) = usual(folder, &server).await? else { return Ok(since_commit) };
    let name = format!("{server}/{name}");
    Ok(match common(folder, &format!("refs/remotes/{name}")).await? {
        Some(commit) => Base { name: Some(name), commit },
        None => since_commit,
    })
}

/// The commit that what is checked out and `other` both have, if they have one.
async fn common(folder: &Path, other: &str) -> Result<Option<String>> {
    let found = run(folder, ["merge-base", "HEAD", other]).await?;
    Ok(found.status.success().then(|| text(&found.stdout)))
}

pub async fn beyond_base(folder: &Path, base: &Base, most: usize) -> Result<Beyond> {
    let range = format!("{}..HEAD", base.commit);
    let log = run(folder, ["log", FORMAT, &format!("--max-count={}", most + 1), &range, "--"]).await?;
    let mut commits = listed(&log.stdout);
    done(log)?;
    let more = commits.len() > most;
    commits.truncate(most);
    Ok(Beyond { commits, more })
}
