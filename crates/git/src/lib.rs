//! Working copies of a repository. Everything goes through the installed Git, so the user's hooks, settings
//! and sign-ins apply as they do in a terminal.

use std::ffi::OsStr;
use std::path::Path;
use std::process::{Output, Stdio};

use anyhow::{Context, Result, bail};
use tokio::process::Command;

/// The branch a folder is on, if it belongs to a repository.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Repository {
    /// `None` while no branch is checked out.
    pub branch: Option<String>,
}

/// The repository `folder` belongs to, or `None` if there is none with at least one commit.
pub async fn repository(folder: &Path) -> Result<Option<Repository>> {
    if !run(folder, ["rev-parse", "--verify", "--quiet", "HEAD^{commit}"]).await?.status.success() {
        return Ok(None);
    }
    let head = run(folder, ["symbolic-ref", "--quiet", "--short", "HEAD"]).await?;
    let branch = head.status.success().then(|| text(&head.stdout));
    Ok(Some(Repository { branch }))
}

/// Checks `branch` out in a new folder. A branch that does not exist yet starts at what `repository` is on.
pub async fn add_worktree(repository: &Path, folder: &Path, branch: &str) -> Result<()> {
    let name = format!("refs/heads/{branch}");
    if !run(repository, ["check-ref-format", &name]).await?.status.success() {
        bail!("\"{branch}\" cannot be the name of a branch");
    }
    if let Some(parent) = folder.parent() {
        std::fs::create_dir_all(parent).with_context(|| format!("could not create {}", parent.display()))?;
    }
    let known = run(repository, ["show-ref", "--verify", "--quiet", &name]).await?.status.success();
    // A folder that was deleted by hand is still registered. `--force` replaces that entry, but never takes a
    // folder that exists or a branch that is in use elsewhere, which is checked first.
    if known && let Some(other) = checked_out(repository, &name).await?.filter(|it| Path::new(it).exists()) {
        bail!("the branch \"{branch}\" is already used in {other}");
    }
    let folder = folder.as_os_str();
    let mut arguments: Vec<&OsStr> = ["worktree", "add", "--quiet", "--force"].map(OsStr::new).into();
    if known {
        arguments.extend([folder, branch.as_ref()]);
    } else {
        arguments.extend(["--no-track".as_ref(), "-b".as_ref(), branch.as_ref(), folder, "HEAD".as_ref()]);
    }
    done(run(repository, arguments).await?)
}

/// What would be lost with this worktree: files that are not committed, also ignored ones such as `.env`, and
/// commits that no branch has. Empty if nothing would.
pub async fn unsaved(folder: &Path) -> Result<Vec<String>> {
    let output = run(folder, ["status", "--porcelain=v1", "-z", "--ignored", "--no-renames"]).await?;
    if !output.status.success() {
        done(output)?;
        return Ok(Vec::new());
    }
    let files = String::from_utf8_lossy(&output.stdout);
    // Each entry is two letters for its state, a space and the path.
    let mut unsaved: Vec<String> =
        files.split('\0').filter_map(|it| it.get(3..)).map(str::to_owned).collect();
    let lost = run(folder, ["rev-list", "HEAD", "--not", "--branches", "--remotes", "--tags"]).await?;
    unsaved.extend(text(&lost.stdout).lines().map(|it| format!("commit {it}")));
    done(lost)?;
    Ok(unsaved)
}

/// Removes a worktree and keeps its branch. Returns what is not saved, and then removes nothing unless
/// `discard` says that it may be lost.
pub async fn remove_worktree(repository: &Path, folder: &Path, discard: bool) -> Result<Vec<String>> {
    if !discard {
        let unsaved = unsaved(folder).await?;
        if !unsaved.is_empty() {
            return Ok(unsaved);
        }
    }
    let mut arguments: Vec<&OsStr> = vec!["worktree".as_ref(), "remove".as_ref()];
    if discard {
        arguments.push("--force".as_ref());
    }
    arguments.push(folder.as_os_str());
    done(run(repository, arguments).await?)?;
    Ok(Vec::new())
}

/// What changed in a folder, as a patch.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Changes {
    pub patch: String,
    /// There was more than fits. The patch ends with a whole file.
    pub cut: bool,
}

/// Everything in `folder` that differs from the commit `since`: committed or not, new files included, ignored
/// ones not. Changes nothing, not even Git's index. If `limit` allows it, the patch has the changed files as a
/// whole, so that a reader can unfold what stayed the same.
pub async fn changes(folder: &Path, since: &str, limit: usize) -> Result<Changes> {
    let index = run(folder, ["rev-parse", "--git-path", "index"]).await?;
    let index = folder.join(text(&index.stdout));
    // New files only appear in a diff once the index knows them, so a copy of it learns about them.
    let scratch = tempfile::tempdir().context("could not make a temporary folder")?;
    let copy = scratch.path().join("index");
    if index.exists() {
        std::fs::copy(&index, &copy).context("could not copy Git's index")?;
    }
    let with_copy = |arguments: &[&str]| {
        let mut command = git(folder);
        command.env("GIT_INDEX_FILE", &copy).args(arguments);
        command
    };
    done(finished(with_copy(&["add", "--intent-to-add", "--", "."])).await?)?;
    let patch = async |context: &str| {
        // The user's settings for diffs are meant for people, not for a program that reads them.
        let output = finished(with_copy(&[
            "-c",
            "core.quotePath=false",
            "diff",
            "--no-color",
            "--no-ext-diff",
            "--no-textconv",
            "--find-renames",
            "--src-prefix=a/",
            "--dst-prefix=b/",
            context,
            since,
            "--",
            ".",
        ]))
        .await?;
        let patch = String::from_utf8_lossy(&output.stdout).into_owned();
        done(output)?;
        anyhow::Ok(patch)
    };
    let whole = patch("--unified=1000000").await?;
    if whole.len() <= limit {
        return Ok(Changes { patch: whole, cut: false });
    }
    Ok(clip(patch("--unified=3").await?, limit))
}

fn clip(mut patch: String, limit: usize) -> Changes {
    let cut = patch.len() > limit;
    if cut {
        let end = patch.floor_char_boundary(limit);
        patch.truncate(patch[..end].rfind("\ndiff --git ").map_or(0, |it| it + 1));
    }
    Changes { patch, cut }
}

/// The last commit a worktree has in common with what `repository` is on now.
pub async fn fork_point(repository: &Path, worktree: &Path) -> Result<String> {
    let head = run(repository, ["rev-parse", "HEAD"]).await?;
    let base = run(worktree, ["merge-base", "HEAD", &text(&head.stdout)]).await?;
    let commit = text(&base.stdout);
    done(base)?;
    Ok(commit)
}

/// Where a branch is checked out.
async fn checked_out(repository: &Path, name: &str) -> Result<Option<String>> {
    let output = run(repository, ["worktree", "list", "--porcelain"]).await?;
    let list = text(&output.stdout);
    let mut folder = None;
    for line in list.lines() {
        if let Some(path) = line.strip_prefix("worktree ") {
            folder = Some(path);
        } else if line.strip_prefix("branch ") == Some(name) {
            return Ok(folder.map(str::to_owned));
        }
    }
    Ok(None)
}

async fn run<A: AsRef<OsStr>>(folder: &Path, arguments: impl IntoIterator<Item = A>) -> Result<Output> {
    let mut command = git(folder);
    command.args(arguments);
    finished(command).await
}

async fn finished(mut command: Command) -> Result<Output> {
    command.output().await.context("could not run git")
}

fn git(folder: &Path) -> Command {
    let mut command = Command::new("git");
    command.arg("-C").arg(folder);
    // Set when the daemon itself was started from a Git hook; they would point to the wrong repository.
    for variable in ["GIT_DIR", "GIT_WORK_TREE", "GIT_INDEX_FILE", "GIT_PREFIX", "GIT_COMMON_DIR"] {
        command.env_remove(variable);
    }
    // Nobody could answer.
    command.env("GIT_TERMINAL_PROMPT", "0").stdin(Stdio::null()).kill_on_drop(true);
    #[cfg(windows)]
    command.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    command
}

fn done(output: Output) -> Result<()> {
    if output.status.success() {
        return Ok(());
    }
    let said = text(&output.stderr);
    if said.is_empty() { bail!("git failed: {}", output.status) } else { bail!("git: {said}") }
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).trim().to_owned()
}

#[cfg(test)]
mod tests;
