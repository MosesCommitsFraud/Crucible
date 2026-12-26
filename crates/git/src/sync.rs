//! How the checked-out branch stands to its branch on the server, and bringing the two together.

use std::path::Path;
use std::time::Duration;

use anyhow::{Context, Result, bail, ensure};

use crate::hooks::nobody;
use crate::outgoing::remote;
use crate::{Refusal, done, push, run, text};

/// The checked-out branch and its branch on the server.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Tracking {
    pub branch: String,
    /// Such as `origin/main`. `None` while the branch is not on a server.
    pub upstream: Option<String>,
    /// Commits here that the server does not have.
    pub ahead: usize,
    /// Commits on the server that are not here.
    pub behind: usize,
}

/// `None` without a branch, or before the first commit.
pub async fn tracking(folder: &Path) -> Result<Option<Tracking>> {
    let (head, begun, upstream, counted) = tokio::try_join!(
        run(folder, ["symbolic-ref", "--quiet", "--short", "HEAD"]),
        run(folder, ["rev-parse", "--verify", "--quiet", "HEAD"]),
        run(folder, ["rev-parse", "--abbrev-ref", "--symbolic-full-name", "@{upstream}"]),
        run(folder, ["rev-list", "--left-right", "--count", "HEAD...@{upstream}"]),
    )?;
    if !head.status.success() || !begun.status.success() {
        return Ok(None);
    }
    let branch = text(&head.stdout);
    let Some(upstream) = upstream.status.success().then(|| text(&upstream.stdout)) else {
        return Ok(Some(Tracking { branch, ..Tracking::default() }));
    };
    let said = text(&counted.stdout);
    done(counted)?;
    let mut counts = said.split_whitespace().map(|it| it.parse().unwrap_or(0));
    let (ahead, behind) = (counts.next().unwrap_or(0), counts.next().unwrap_or(0));
    Ok(Some(Tracking { branch, upstream: Some(upstream), ahead, behind }))
}

/// Asks the servers what is new. Nothing here changes but what is known of them.
pub async fn fetch(folder: &Path) -> Result<()> {
    let fetched = run(folder, ["fetch", "--quiet", "--prune"]).await?;
    if !fetched.status.success()
        && let Some(refusal) = crate::outgoing::rejected(&String::from_utf8_lossy(&fetched.stderr))
    {
        bail!(refusal);
    }
    done(fetched)
}

/// What the server has now of a branch, or of the one the folder is on: of the one it follows there, or else of the
/// one with its name. `None` if there is none, or the server cannot be asked and never was.
pub async fn server_tip(folder: &Path, branch: Option<&str>) -> Result<Option<String>> {
    /// Somebody waits for it.
    const PATIENCE: Duration = Duration::from_secs(20);
    let branch = match branch {
        Some(it) => it.to_owned(),
        None => {
            let head = run(folder, ["symbolic-ref", "--quiet", "--short", "HEAD"]).await?;
            if !head.status.success() {
                return Ok(None);
            }
            text(&head.stdout)
        }
    };
    let format = "--format=%(upstream:remotename)%00%(upstream:remoteref)%00%(upstream)%00";
    let found = run(folder, ["for-each-ref", format, &format!("refs/heads/{branch}")]).await?;
    let said = text(&found.stdout);
    done(found)?;
    let mut said = said.split('\0');
    let [Some(remote), Some(theirs), Some(ours)] = [said.next(), said.next(), said.next()] else {
        return Ok(None);
    };
    let (remote, theirs, ours) = match remote {
        // It follows another branch here.
        "." => return Ok(None),
        "" => ("origin", format!("refs/heads/{branch}"), format!("refs/remotes/origin/{branch}")),
        _ => (remote, theirs.to_owned(), ours.to_owned()),
    };
    if !run(folder, ["remote", "get-url", remote]).await?.status.success() {
        return Ok(None);
    }
    let what = format!("+{theirs}:{ours}");
    // Without an answer, what is known from the last time has to do.
    let _ = tokio::time::timeout(PATIENCE, run(folder, ["fetch", "--quiet", remote, &what])).await;
    let tip = run(folder, ["rev-parse", "--verify", "--quiet", &format!("{ours}^{{commit}}")]).await?;
    Ok(tip.status.success().then(|| text(&tip.stdout)))
}

/// Makes sure that a commit is here. If it is not, the server is asked for it under each of these names, one after
/// the other. No branch changes.
pub async fn bring(folder: &Path, commit: &str, names: &[&str]) -> Result<()> {
    ensure!(!commit.is_empty() && commit.bytes().all(|it| it.is_ascii_hexdigit()), "{commit} is no commit");
    let whole = format!("{commit}^{{commit}}");
    let here =
        async || Ok::<_, anyhow::Error>(run(folder, ["cat-file", "-e", &whole]).await?.status.success());
    if here().await? {
        return Ok(());
    }
    let server = remote(folder, "").await?.context("no server to ask")?;
    let mut said = Ok(());
    for name in names {
        let ask = ["fetch", "--quiet", "--no-tags", "--no-write-fetch-head", "--", &server, name];
        said = done(run(folder, ask).await?);
        if here().await? {
            return Ok(());
        }
    }
    said?;
    bail!("the server does not have {commit}")
}

/// Takes what the server is known to have, if the server's usual branch is checked out and nothing was changed or
/// committed here. Says whether something was taken.
pub async fn forward(folder: &Path) -> Result<bool> {
    let Some(now) = tracking(folder).await? else { return Ok(false) };
    if now.upstream.is_none() || now.behind == 0 || now.ahead > 0 {
        return Ok(false);
    }
    let Some(remote) = remote(folder, &now.branch).await? else { return Ok(false) };
    if usual(folder, &remote).await?.as_deref() != Some(&now.branch) {
        return Ok(false);
    }
    let status = run(folder, ["status", "--porcelain=v1", "--untracked-files=normal"]).await?;
    let clean = text(&status.stdout).is_empty();
    done(status)?;
    if clean {
        done(run(folder, ["merge", "--ff-only", "--quiet", "@{upstream}"]).await?)?;
    }
    Ok(clean)
}

/// The branch the server calls its usual one, as far as it is known here, or else the one that is most often.
pub(crate) async fn usual(folder: &Path, remote: &str) -> Result<Option<String>> {
    let there = format!("refs/remotes/{remote}/");
    let head = run(folder, ["symbolic-ref", "--quiet", &format!("{there}HEAD")]).await?;
    if head.status.success() {
        return Ok(text(&head.stdout).strip_prefix(&there).map(str::to_owned));
    }
    for name in ["main", "master"] {
        if run(folder, ["show-ref", "--verify", "--quiet", &format!("{there}{name}")]).await?.status.success()
        {
            return Ok(Some(name.to_owned()));
        }
    }
    Ok(None)
}

/// Gives what the server has under the whole name `from` a branch here that is called `own`. One that is here
/// already goes on to it if nothing was added to it, and else stays as it is. What is checked out never changes.
pub async fn take_branch(folder: &Path, from: &str, own: &str) -> Result<()> {
    ensure!(
        from.starts_with("refs/") && !own.is_empty() && !own.starts_with('-'),
        "there is no branch {own}"
    );
    let server = remote(folder, "").await?.context("no server to ask")?;
    let there = format!("refs/remotes/{server}/{own}");
    let ask = format!("+{from}:{there}");
    done(run(folder, ["fetch", "--quiet", "--no-tags", "--", &server, &ask]).await?)?;
    let here = format!("refs/heads/{own}");
    if run(folder, ["show-ref", "--verify", "--quiet", &here]).await?.status.success() {
        // Git refuses where the branch has commits of its own or is checked out.
        run(folder, ["fetch", "--quiet", "--no-write-fetch-head", ".", &format!("{there}:{here}")]).await?;
        return Ok(());
    }
    // Only a branch of the same name can be pushed to and followed.
    let follow = if from == here { "--track" } else { "--no-track" };
    done(run(folder, ["branch", "--quiet", follow, "--", own, &there]).await?)
}

/// Fetches and takes what the server has, if nothing here is in its way. Says how many commits came.
pub async fn catch_up(folder: &Path) -> Result<usize> {
    let Some(before) = tracking(folder).await? else { bail!(Refusal::NoBranch) };
    if before.upstream.is_some() {
        fetch(folder).await?;
    }
    let Some(now) = tracking(folder).await? else { bail!(Refusal::NoBranch) };
    if now.behind > 0 {
        if now.ahead > 0 {
            bail!(Refusal::Diverged);
        }
        // Only forward: files the user changed and the server changed too stop it, and nothing is lost.
        done(run(folder, ["merge", "--ff-only", "--quiet", "@{upstream}"]).await?)?;
    }
    Ok(now.behind)
}

/// Fetches, takes what the server has if nothing here is in its way, and pushes what it does not have. A branch
/// that is not on a server yet is put there. Branches that went apart stay as they are, since only a merge or a
/// rebase brings them together, and that is the user's choice.
pub async fn sync(folder: &Path) -> Result<Option<Tracking>> {
    catch_up(folder).await?;
    let Some(now) = tracking(folder).await? else { bail!(Refusal::NoBranch) };
    if now.upstream.is_none() || now.ahead > 0 {
        push(folder, &nobody).await?;
    }
    tracking(folder).await
}
