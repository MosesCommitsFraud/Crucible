//! Committing and pushing what was done in a folder, in the user's name only.

use std::path::Path;

use anyhow::{Result, bail, ensure};

use crate::{Refusal, done, run, text};

/// Names that appear when an agent signs a commit as its author.
const AGENTS: [&str; 8] =
    ["claude", "anthropic", "codex", "openai", "opencode", "copilot", "cursoragent", "gemini"];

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
    /// Files that a commit would take and that are at least [`LARGE`], with their size, the largest first.
    pub large: Vec<(String, u64)>,
    /// The same in commits that are not on the server. GitHub refuses a push with one of them even if a later
    /// commit removed it.
    pub pushed_large: Vec<(String, u64)>,
    /// The branch on the server that this one follows, if it has another name. A push goes there only once the user
    /// said so.
    pub elsewhere: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Commit {
    pub id: String,
    pub title: String,
    /// Names an agent as its author or co-author, so it must not be pushed like this.
    pub credits_agent: bool,
}

pub async fn outgoing(folder: &Path) -> Result<Outgoing> {
    let status = run(folder, ["status", "--porcelain=v1", "--", "."]).await?;
    let uncommitted = !status.stdout.is_empty();
    done(status)?;
    let large = if uncommitted { large(folder).await? } else { Vec::new() };
    let Some(branch) = branch(folder).await? else {
        return Ok(Outgoing { uncommitted, large, ..Outgoing::default() });
    };
    // Without an upstream nothing of this branch is known to be on the server, only what other branches share with it.
    let range = match followed(folder).await? {
        Some(upstream) => vec![format!("{upstream}..HEAD")],
        None => vec!["HEAD".to_owned(), "--not".to_owned(), "--remotes".to_owned()],
    };
    let log = run(folder, ["log", FORMAT].into_iter().map(str::to_owned).chain(range.clone())).await?;
    let commits: Vec<_> = String::from_utf8_lossy(&log.stdout).split('\x1e').filter_map(commit).collect();
    done(log)?;
    let remote = remote(folder, &branch).await?;
    // Without a server, all of history would count, and nothing is pushed anyway.
    let pushed_large = match remote {
        Some(_) if !commits.is_empty() => in_commits(folder, &range).await?,
        _ => Vec::new(),
    };
    let elsewhere = elsewhere(folder, &branch).await?;
    Ok(Outgoing { uncommitted, commits, remote, large, pushed_large, elsewhere })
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
    let small: std::collections::HashSet<&str> =
        small.lines().filter_map(|it| it.split(' ').next()).collect();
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

/// The files that differ from the last commit and are at least [`LARGE`], the largest first.
async fn large(folder: &Path) -> Result<Vec<(String, u64)>> {
    let top = run(folder, ["rev-parse", "--show-toplevel"]).await?;
    let top = std::path::PathBuf::from(text(&top.stdout));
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

/// The branch on the server that this folder's branch is meant for, and what it does not have yet, the newest first:
/// `base` if the server has it, otherwise the server's usual one. `None` if it is checked out itself.
pub async fn beyond(
    folder: &Path,
    remote: &str,
    base: Option<&str>,
) -> Result<Option<(String, Vec<Commit>)>> {
    const MOST: &str = "--max-count=100";
    let usual = run(folder, ["symbolic-ref", "--quiet", &format!("refs/remotes/{remote}/HEAD")]).await?;
    let usual = usual.status.success().then(|| text(&usual.stdout));
    let usual = usual.as_deref().and_then(|it| it.strip_prefix(&format!("refs/remotes/{remote}/")));
    let Some(branch) = branch(folder).await? else { return Ok(None) };
    for name in [base, usual, Some("main"), Some("master")].into_iter().flatten() {
        let there = format!("refs/remotes/{remote}/{name}");
        if !run(folder, ["show-ref", "--verify", "--quiet", &there]).await?.status.success() {
            continue;
        }
        if name == branch {
            return Ok(None);
        }
        let log = run(folder, ["log", FORMAT, MOST, &format!("{there}..HEAD"), "--"]).await?;
        let commits = String::from_utf8_lossy(&log.stdout).split('\x1e').filter_map(commit).collect();
        done(log)?;
        return Ok(Some((name.to_owned(), commits)));
    }
    Ok(None)
}

/// Commits everything in the folder that is not ignored, and what was staged before. The user's hooks run, and Git names the user as the author.
pub async fn commit_all(folder: &Path, message: &str) -> Result<()> {
    let message = message.trim();
    ensure!(!message.is_empty(), "a commit needs a message");
    ensure!(!credits_agent(message), Refusal::CreditsAgent);
    done(run(folder, ["add", "--all", "--", "."]).await?)?;
    done(run(folder, ["commit", "--quiet", "-m", message]).await?)
}

/// Pushes the branch that is checked out, and never by force. A new one is followed from then on. One that follows a
/// branch of another name on the server is pushed there only if `onto` names that branch, since the user said so.
pub async fn push(folder: &Path, onto: Option<&str>) -> Result<()> {
    let branch = branch(folder).await?.ok_or(Refusal::NoBranch)?;
    let outgoing = outgoing(folder).await?;
    if let Some(commit) = outgoing.commits.iter().find(|it| it.credits_agent) {
        bail!("the commit \"{}\" names an agent as an author", commit.title);
    }
    let remote = outgoing.remote.ok_or(Refusal::NoServer)?;
    let pushed = if let Some(there) = outgoing.elsewhere {
        ensure!(onto == Some(there.as_str()), Refusal::Elsewhere);
        // Git refuses that by itself unless told where, as the user's settings may have it.
        let name = format!("HEAD:refs/heads/{there}");
        run(folder, ["push", "--quiet", &remote, &name]).await?
    } else if followed(folder).await?.is_some() {
        run(folder, ["push", "--quiet"]).await?
    } else {
        let name = format!("refs/heads/{branch}:refs/heads/{branch}");
        run(folder, ["push", "--quiet", "--set-upstream", &remote, &name]).await?
    };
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

pub(crate) async fn branch(folder: &Path) -> Result<Option<String>> {
    let head = run(folder, ["symbolic-ref", "--quiet", "--short", "HEAD"]).await?;
    Ok(head.status.success().then(|| text(&head.stdout)))
}

/// The server's branch that this one follows, as far as it is known here.
async fn followed(folder: &Path) -> Result<Option<String>> {
    let found = run(folder, ["rev-parse", "--verify", "--quiet", "@{upstream}"]).await?;
    Ok(found.status.success().then(|| text(&found.stdout)))
}

/// The name of the branch on a server that `branch` follows, if it is another than its own.
async fn elsewhere(folder: &Path, branch: &str) -> Result<Option<String>> {
    let setting = async |key: String| {
        let found = run(folder, ["config", "--get", &key]).await?;
        Ok::<_, anyhow::Error>(found.status.success().then(|| text(&found.stdout)))
    };
    // A branch here that follows another branch here is no matter of the server.
    let remote = setting(format!("branch.{branch}.remote")).await?;
    if remote.is_none_or(|it| it == ".") {
        return Ok(None);
    }
    let merge = setting(format!("branch.{branch}.merge")).await?;
    let name = merge.as_deref().and_then(|it| it.strip_prefix("refs/heads/")).map(str::to_owned);
    Ok(name.filter(|it| it != branch))
}

/// The same choice as Git's: what the user set, then `origin`, then the only one there is.
async fn remote(folder: &Path, branch: &str) -> Result<Option<String>> {
    for key in [
        format!("branch.{branch}.pushRemote"),
        "remote.pushDefault".into(),
        format!("branch.{branch}.remote"),
    ] {
        let found = run(folder, ["config", "--get", &key]).await?;
        if found.status.success() {
            return Ok(Some(text(&found.stdout)));
        }
    }
    let all = run(folder, ["remote"]).await?;
    let all = text(&all.stdout);
    let mut names = all.lines();
    Ok(match (names.clone().find(|it| *it == "origin"), names.next(), names.next()) {
        (Some(origin), ..) => Some(origin.into()),
        (None, Some(only), None) => Some(only.into()),
        _ => None,
    })
}

/// Where the branches of the folder are pushed by default, as git has it written down.
pub async fn origin(folder: &Path) -> Result<Option<String>> {
    let Some(remote) = remote(folder, "").await? else { return Ok(None) };
    let found = run(folder, ["remote", "get-url", &remote]).await?;
    Ok(found.status.success().then(|| text(&found.stdout)).filter(|it| !it.is_empty()))
}

fn commit(entry: &str) -> Option<Commit> {
    let mut fields = entry.trim_start().splitn(5, '\x1f');
    let (id, title) = (fields.next()?.to_owned(), fields.next()?.to_owned());
    let people = [fields.next()?, fields.next()?];
    let credits_agent = people.into_iter().any(names_agent) || credits_agent(fields.next()?);
    Some(Commit { id, title, credits_agent })
}

fn names_agent(person: &str) -> bool {
    let person = person.to_lowercase();
    AGENTS.iter().any(|agent| person.contains(agent))
}

/// Whether a message ends with a line that names an agent as an author. Writing about one is fine.
pub fn credits_agent(message: &str) -> bool {
    message.lines().map(|line| line.trim().to_lowercase()).any(|line| {
        line.strip_prefix("co-authored-by:").is_some_and(names_agent)
            || (line.contains("generated with") && names_agent(&line))
    })
}
