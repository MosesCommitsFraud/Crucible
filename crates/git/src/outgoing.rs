//! Committing and pushing what was done in a folder, in the user's name only.

use std::collections::HashSet;
use std::path::Path;

use anyhow::{Context, Result, bail, ensure};

use crate::credits::{credits_agent, names_agent};
use crate::hooks::{Ear, heard};
use crate::settings::Settings;
use crate::{Refusal, done, git, in_repository, run, text};

/// GitHub warns about files from this size on, and refuses them from twice as much.
pub const LARGE: u64 = 50 * 1024 * 1024;

/// What `commit` reads.
const FORMAT: &str = "--format=%H%x1f%s%x1f%an <%ae>%x1f%cn <%ce>%x1f%B%x1e";

/// What has not left the folder yet.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Outgoing {
    /// Whether files in the folder differ from the last commit, new ones included.
    pub uncommitted: bool,
    /// Commits that are not on the server, the newest first.
    pub commits: Vec<Commit>,
    /// Where they would go. `None` without a branch or a server.
    pub remote: Option<String>,
    /// The branch on the server that this one follows, such as `origin/main`.
    pub upstream: Option<String>,
    /// How many commits it has that are not here, as far as it is known here.
    pub behind: usize,
    /// Files that a commit would take and that are at least [`LARGE`], with their size, the largest first.
    pub large: Vec<(String, u64)>,
    /// The same in commits that are not on the server. GitHub refuses a push with one of them even if a later
    /// commit removed it.
    pub pushed_large: Vec<(String, u64)>,
    /// The repository has no commit at all yet.
    pub fresh: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Commit {
    pub id: String,
    pub title: String,
    /// Names an agent as its author or co-author, so it must not be pushed like this.
    pub credits_agent: bool,
}

/// What has not left a folder yet, and how that stands to the branch it is meant for.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Leaving {
    /// The branch that is checked out, if one is.
    pub branch: Option<String>,
    pub outgoing: Outgoing,
    /// The branch on the server that this one is meant for, and what that one does not have yet, the newest first:
    /// the one asked about if the server has it, otherwise the server's usual one. `None` if it is checked out itself.
    pub beyond: Option<(String, Vec<Commit>)>,
    /// The address the branches of the folder are pushed to by default.
    pub origin: Option<String>,
}

pub async fn outgoing(folder: &Path) -> Result<Outgoing> {
    Ok(leaving(folder, None).await?.context("this is no repository")?.outgoing)
}

/// `None` without a repository. `base` is the branch that the folder's own one began at. This is asked often, and
/// starting Git takes longer than most answers, so as much as possible is asked at once.
pub async fn leaving(folder: &Path, base: Option<&str>) -> Result<Option<Leaving>> {
    let status = ["status", "--porcelain=v2", "--branch", "--ahead-behind", "-z"];
    let status = status.into_iter().chain(["--untracked-files=normal", "--", "."]);
    let refs = ["for-each-ref", "--format=%(refname)%09%(symref)", "refs/heads", "refs/remotes"];
    let (top, status, settings, refs) = tokio::try_join!(
        run(folder, ["rev-parse", "--show-toplevel"]),
        run(folder, status),
        Settings::of(folder),
        run(folder, refs),
    )?;
    if !top.status.success() && !in_repository(folder) {
        return Ok(None);
    }
    let top = std::path::PathBuf::from(text(&top.stdout));
    let now = Status::read(&String::from_utf8_lossy(&status.stdout));
    done(status)?;
    let known = Known::read(&text(&refs.stdout));
    done(refs)?;

    let remote = now.branch.as_deref().and_then(|it| settings.remote(it));
    let branch = now.branch.as_deref().filter(|_| now.begun);
    let upstream = now.upstream.as_deref().map(|it| known.whole(it));
    // Without an upstream nothing of this branch is known to be on the server, only what other branches share with it.
    let range = match &upstream {
        Some(upstream) => vec![format!("{upstream}..HEAD")],
        None => vec!["HEAD".to_owned(), "--not".to_owned(), "--remotes".to_owned()],
    };
    let onto = branch.and_then(|it| known.meant(remote.as_deref()?, base, it));
    let own = async {
        // How many there are is known already.
        if branch.is_none() || (upstream.is_some() && now.ahead == 0) {
            return Ok(Vec::new());
        }
        logged(folder, range.clone()).await
    };
    let beyond = async {
        let (Some(name), Some(remote)) = (&onto, &remote) else { return Ok(None) };
        let there = format!("refs/remotes/{remote}/{name}..HEAD");
        let commits = logged(folder, vec!["--max-count=100".into(), there, "--".into()]).await?;
        anyhow::Ok(Some((name.clone(), commits)))
    };
    let large = async { if now.changed { large(folder, &top).await } else { Ok(Vec::new()) } };
    let (commits, beyond, large, origin) = tokio::try_join!(own, beyond, large, settings.origin(folder))?;
    // Without a server, all of history would count, and nothing is pushed anyway.
    let pushed_large = match remote {
        Some(_) if !commits.is_empty() => in_commits(folder, &range).await?,
        _ => Vec::new(),
    };
    let upstream = upstream.map(|it| it.strip_prefix("refs/remotes/").unwrap_or(&it).to_owned());
    // Without a branch there is nothing to push.
    let fresh = now.branch.is_some() && !now.begun;
    let (uncommitted, behind) = (now.changed, if upstream.is_some() { now.behind } else { 0 });
    let outgoing = Outgoing { uncommitted, commits, remote, upstream, behind, large, pushed_large, fresh };
    Ok(Some(Leaving { branch: now.branch, outgoing, beyond, origin }))
}

async fn logged(folder: &Path, range: Vec<String>) -> Result<Vec<Commit>> {
    let log = run(folder, ["log", "--no-show-signature", FORMAT].into_iter().map(str::to_owned).chain(range))
        .await?;
    let commits = String::from_utf8_lossy(&log.stdout).split('\x1e').filter_map(commit).collect();
    done(log)?;
    Ok(commits)
}

/// What `git status` says of the branch, and whether it lists files.
#[derive(Debug, Default, PartialEq, Eq)]
struct Status {
    /// There is at least one commit.
    begun: bool,
    branch: Option<String>,
    /// As short as Git writes it, and only if it is known here.
    upstream: Option<String>,
    ahead: usize,
    behind: usize,
    changed: bool,
}

impl Status {
    fn read(said: &str) -> Self {
        let (mut status, mut follows) = (Self::default(), None);
        for line in said.split_terminator('\0') {
            let Some(line) = line.strip_prefix("# ") else {
                status.changed = true;
                continue;
            };
            let (what, value) = line.split_once(' ').unwrap_or((line, ""));
            match what {
                "branch.oid" => status.begun = value != "(initial)",
                "branch.head" => status.branch = (value != "(detached)").then(|| value.to_owned()),
                "branch.upstream" => follows = Some(value.to_owned()),
                // Only said if the branch it follows is known here.
                "branch.ab" => {
                    status.upstream = follows.take();
                    let mut counts = value.split(' ').map(|it| it.get(1..)?.parse().ok());
                    status.ahead = counts.next().flatten().unwrap_or(0);
                    status.behind = counts.next().flatten().unwrap_or(0);
                }
                _ => {}
            }
        }
        status
    }
}

/// The branches here and of servers.
pub(crate) struct Known {
    names: HashSet<String>,
    /// What a server is on, by the name for it.
    usual: Vec<(String, String)>,
}

impl Known {
    /// What `for-each-ref` said, each with what it stands for behind a tab.
    pub(crate) fn read(listed: &str) -> Self {
        let mut known = Self { names: HashSet::new(), usual: Vec::new() };
        for line in listed.lines() {
            let (name, other) = line.split_once('\t').unwrap_or((line, ""));
            known.names.insert(name.to_owned());
            if !other.is_empty() {
                known.usual.push((name.to_owned(), other.to_owned()));
            }
        }
        known
    }

    /// The whole name of a branch that Git wrote as short as possible.
    fn whole(&self, short: &str) -> String {
        let names = ["refs/remotes/", "refs/heads/", "refs/"].map(|it| format!("{it}{short}"));
        names.into_iter().find(|it| self.names.contains(it)).unwrap_or_else(|| short.to_owned())
    }

    /// The branch of the server that `branch` is meant for: `base` if the server has it, otherwise the server's usual
    /// one. `None` if it is that one itself.
    fn meant(&self, server: &str, base: Option<&str>, branch: &str) -> Option<String> {
        let base = base.filter(|it| self.names.contains(&format!("refs/remotes/{server}/{it}")));
        base.map(str::to_owned).or_else(|| self.usual(server)).filter(|it| it != branch)
    }

    /// The branch the server calls its usual one, as far as it is known here, or else the one that is most often.
    pub(crate) fn usual(&self, server: &str) -> Option<String> {
        let there = format!("refs/remotes/{server}/");
        let head = format!("{there}HEAD");
        if let Some((_, other)) = self.usual.iter().find(|it| it.0 == head) {
            return other.strip_prefix(&there).map(str::to_owned);
        }
        let known = |it: &&str| self.names.contains(&format!("{there}{it}"));
        ["main", "master"].iter().find(|it| known(it)).map(|it| (*it).to_owned())
    }
}

/// The files of at least [`LARGE`] in the commits of `range`, each once, the largest first.
async fn in_commits(folder: &Path, range: &[String]) -> Result<Vec<(String, u64)>> {
    // Git leaves out the large ones when asked, and they are what is missing then.
    let listed = |filter: Option<String>| {
        let arguments = ["rev-list".to_owned(), "--objects".to_owned()]
            .into_iter()
            .chain(filter)
            .chain(range.iter().cloned())
            .collect::<Vec<_>>();
        async move {
            let out = run(folder, arguments).await?;
            let text = String::from_utf8_lossy(&out.stdout).into_owned();
            done(out)?;
            Ok::<_, anyhow::Error>(text)
        }
    };
    let all = listed(None).await?;
    let small = listed(Some(format!("--filter=blob:limit={}", LARGE - 1))).await?;
    let small: HashSet<&str> = small.lines().filter_map(|it| it.split(' ').next()).collect();
    let mut found = Vec::new();
    for line in all.lines() {
        let Some((id, path)) = line.split_once(' ') else { continue };
        if small.contains(id) || found.iter().any(|it: &(String, u64, String)| it.2 == id) {
            continue;
        }
        let size = run(folder, ["cat-file", "-s", id]).await?;
        let bytes = text(&size.stdout).parse().unwrap_or(0);
        if bytes >= LARGE {
            found.push((path.to_owned(), bytes, id.to_owned()));
        }
    }
    let mut found: Vec<_> = found.into_iter().map(|(path, bytes, _)| (path, bytes)).collect();
    found.sort_by_key(|it| std::cmp::Reverse(it.1));
    Ok(found)
}

/// The files that differ from the last commit and are at least [`LARGE`], the largest first. `top` is the top of the
/// repository.
async fn large(folder: &Path, top: &Path) -> Result<Vec<(String, u64)>> {
    // The paths start at the top of the repository, whatever the folder.
    let status = run(folder, ["status", "--porcelain=v1", "-z", "--untracked-files=all", "--", "."]).await?;
    let listed = String::from_utf8_lossy(&status.stdout).into_owned();
    done(status)?;
    let mut found = Vec::new();
    let mut entries = listed.split('\0');
    while let Some(entry) = entries.next() {
        let (Some(state), Some(path)) = (entry.get(..2), entry.get(3..)) else { continue };
        // A moved or copied file names where it came from next.
        if state.starts_with(['R', 'C']) {
            entries.next();
        }
        if state.contains('D') {
            continue;
        }
        let bytes = std::fs::metadata(top.join(path)).ok().filter(|it| it.is_file()).map_or(0, |it| it.len());
        if bytes >= LARGE {
            found.push((path.to_owned(), bytes));
        }
    }
    found.sort_by_key(|it| std::cmp::Reverse(it.1));
    Ok(found)
}

/// Commits everything in the folder that is not ignored, and what was staged before. The user's hooks run, and Git names the user as the author.
pub async fn commit_all(folder: &Path, message: &str, ear: Ear<'_>) -> Result<()> {
    let message = message.trim();
    ensure!(!message.is_empty(), "a commit needs a message");
    ensure!(!credits_agent(message), Refusal::CreditsAgent);
    done(run(folder, ["add", "--all", "--", "."]).await?)?;
    let mut command = git(folder);
    command.args(["commit", "--quiet", "-m", message]);
    done(heard(command, None, ear).await?)
}

/// Pushes the branch that is checked out, and never by force. A new one is followed from then on.
pub async fn push(folder: &Path, ear: Ear<'_>) -> Result<()> {
    let branch = branch(folder).await?.ok_or(Refusal::NoBranch)?;
    let remote = fit_to_push(folder).await?.remote.ok_or(Refusal::NoServer)?;
    if followed(folder).await?.is_none() {
        return push_first(folder, &remote, &branch, ear).await;
    }
    let mut command = git(folder);
    command.args(["push", "--quiet"]);
    went(heard(command, None, ear).await?)
}

/// What is not on a server yet, unless some of it must not go there.
pub async fn fit_to_push(folder: &Path) -> Result<Outgoing> {
    let outgoing = outgoing(folder).await?;
    if let Some(commit) = outgoing.commits.iter().find(|it| it.credits_agent) {
        bail!("the commit \"{}\" names an agent as an author", commit.title);
    }
    Ok(outgoing)
}

/// Puts a branch on this server, and lets it follow what it is there from now on.
pub async fn push_first(folder: &Path, remote: &str, branch: &str, ear: Ear<'_>) -> Result<()> {
    let name = format!("refs/heads/{branch}:refs/heads/{branch}");
    let mut command = git(folder);
    command.args(["push", "--quiet", "--set-upstream", remote, &name]);
    went(heard(command, None, ear).await?)
}

fn went(pushed: std::process::Output) -> Result<()> {
    if !pushed.status.success()
        && let Some(refusal) = rejected(&String::from_utf8_lossy(&pushed.stderr))
    {
        bail!(refusal);
    }
    done(pushed)
}

/// Why the server refused a push, as far as what Git and GitHub said tells it.
pub fn rejected(said: &str) -> Option<Refusal> {
    let said = said.to_lowercase();
    let has = |all: &[&str]| all.iter().any(|it| said.contains(it));
    Some(if has(&["gh001", "large files detected", "exceeds github's file size limit"]) {
        Refusal::LargeFile
    } else if has(&["gh007", "would publish a private email"]) {
        Refusal::PrivateEmail
    } else if has(&["gh006", "protected branch", "gh013", "repository rule violations"]) {
        Refusal::Protected
    } else if has(&["(fetch first)", "(non-fast-forward)"]) {
        Refusal::Behind
    } else if has(&["authentication failed", "could not read username", "permission denied (publickey)"]) {
        Refusal::NoSignIn
    } else if has(&["the requested url returned error: 403"])
        || (said.contains("permission to") && said.contains("denied"))
    {
        Refusal::NoPermission
    } else {
        return None;
    })
}

/// The branch that is checked out, if one is.
pub async fn branch(folder: &Path) -> Result<Option<String>> {
    let head = run(folder, ["symbolic-ref", "--quiet", "--short", "HEAD"]).await?;
    Ok(head.status.success().then(|| text(&head.stdout)))
}

/// The server's branch that this one follows, as far as it is known here, such as `refs/remotes/origin/main`.
async fn followed(folder: &Path) -> Result<Option<String>> {
    let found =
        run(folder, ["rev-parse", "--verify", "--quiet", "--symbolic-full-name", "@{upstream}"]).await?;
    Ok(found.status.success().then(|| text(&found.stdout)))
}

/// Where a branch is pushed.
pub(crate) async fn remote(folder: &Path, branch: &str) -> Result<Option<String>> {
    Ok(Settings::of(folder).await?.remote(branch))
}

/// Where the branches of the folder are pushed by default, as git has it written down.
pub async fn origin(folder: &Path) -> Result<Option<String>> {
    Settings::of(folder).await?.origin(folder).await
}

fn commit(entry: &str) -> Option<Commit> {
    let mut fields = entry.trim_start().splitn(5, '\x1f');
    let (id, title) = (fields.next()?.to_owned(), fields.next()?.to_owned());
    let people = [fields.next()?, fields.next()?];
    let credits_agent = people.into_iter().any(names_agent) || credits_agent(fields.next()?);
    Some(Commit { id, title, credits_agent })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_branch_is_read_from_what_git_says() {
        let status = Status::read(
            "# branch.oid 12ab\0# branch.head a/b\0# branch.upstream origin/a\0# branch.ab +2 -31\0",
        );
        let known = Status {
            begun: true,
            branch: Some("a/b".into()),
            upstream: Some("origin/a".into()),
            ahead: 2,
            behind: 31,
            changed: false,
        };
        assert_eq!(status, known);
        // The server's branch is gone.
        let gone = Status::read("# branch.oid 12ab\0# branch.head a\0# branch.upstream origin/a\0? new\0");
        assert_eq!((gone.upstream, gone.changed), (None, true));
        let first = Status::read("# branch.oid (initial)\0# branch.head main\0");
        assert!(!first.begun && first.branch.as_deref() == Some("main") && !first.changed);
        assert_eq!(Status::read("# branch.oid 12ab\0# branch.head (detached)\0").branch, None);
    }

    #[test]
    fn a_short_name_is_found_again() {
        let known = Known::read(
            "refs/heads/origin/a\t\nrefs/remotes/origin/a\t\nrefs/heads/b\t\nrefs/remotes/origin/b\t",
        );
        assert_eq!(
            known.whole("remotes/origin/a"),
            "refs/remotes/origin/a",
            "there are two of the shorter name"
        );
        assert_eq!(known.whole("origin/b"), "refs/remotes/origin/b");
        assert_eq!(known.whole("b"), "refs/heads/b");
        assert_eq!(known.usual("origin"), None);
        let known = Known::read(
            "refs/remotes/o/HEAD\trefs/remotes/o/next\nrefs/remotes/o/main\t\nrefs/remotes/p/master\t",
        );
        assert_eq!(
            (known.usual("o").as_deref(), known.usual("p").as_deref()),
            (Some("next"), Some("master"))
        );
        assert_eq!(known.meant("o", Some("main"), "x").as_deref(), Some("main"));
        assert_eq!(known.meant("o", Some("gone"), "x").as_deref(), Some("next"));
        assert_eq!(known.meant("o", None, "next"), None);
    }
}
