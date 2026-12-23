//! What a turn changed in a folder, without what only came to it from elsewhere.

use std::collections::HashSet;
use std::io::{Seek, Write};
use std::path::Path;

use anyhow::{Context, Result};

use crate::checkpoint::stands_in;
use crate::{Changes, Scratch, done, finished, git, known, parts, run, text};

/// What differs between the checkpoint `from`, where a turn began, and the checkpoint `to`, or what is there now. If the
/// folder went to another branch meanwhile or took commits from one, files that differ only because of that are left
/// out.
pub async fn changes_of_turn(
    folder: &Path,
    from: &str,
    to: Option<&str>,
    limit: usize,
    ignore_space: bool,
) -> Result<Changes> {
    parts::together(folder, from, limit, |part| async move {
        if let Some(to) = to
            && !part.prefix.is_empty()
            && !known(&part.folder, to).await?
        {
            return Ok(Changes::default());
        }
        let scratch = Scratch::new(&part.folder).await?.without_a_trace().await?.below(&part.prefix);
        in_one(&scratch, from, to, limit, ignore_space).await
    })
    .await
}

async fn in_one(
    scratch: &Scratch<'_>,
    from: &str,
    to: Option<&str>,
    limit: usize,
    ignore_space: bool,
) -> Result<Changes> {
    let end = match to {
        Some(to) => End { tree: format!("{to}^{{tree}}"), head: format!("{to}^1"), at: Some(to) },
        None => {
            scratch.add().await?;
            End { tree: written(scratch).await?, head: "HEAD".into(), at: None }
        }
    };
    let start = match brought(scratch, from, &end).await {
        Ok(brought) if !brought.is_empty() => with(scratch, from, &brought).await?,
        Ok(_) => from.to_owned(),
        Err(error) => {
            // Too much is better than nothing.
            log::warn!("cannot tell what a turn changed from what it was given: {error:#}");
            from.to_owned()
        }
    };
    scratch.diff(&[&start, &end.tree], limit, ignore_space).await
}

struct End<'a> {
    tree: String,
    head: String,
    at: Option<&'a str>,
}

/// A file as it is at the end, in the words that Git reads.
type Entry = Vec<u8>;

/// The files that differ only because of commits that were not made in the turn.
async fn brought(scratch: &Scratch<'_>, from: &str, end: &End<'_>) -> Result<Vec<Entry>> {
    let folder = scratch.folder;
    let head = async |name: &str| {
        let found = run(folder, ["rev-parse", "--verify", "--quiet", &format!("{name}^{{commit}}")]).await?;
        anyhow::Ok(found.status.success().then(|| text(&found.stdout)))
    };
    let (Some(began), Some(ended)) = (head(&format!("{from}^1")).await?, head(&end.head).await?) else {
        return Ok(Vec::new());
    };
    if began == ended || stands_in(folder, &began).await? {
        return Ok(Vec::new());
    }
    let since = made(folder, from).await?;
    let until = match end.at {
        Some(to) => made(folder, to).await?,
        None => u64::MAX,
    };
    let moves = moves(folder, since, until).await?;
    let mut came = false;
    for it in moves.iter().filter(|it| it.brings()) {
        // Going back to an earlier commit is a change like any other.
        let back = it.what.starts_with("reset:") && {
            let earlier = run(folder, ["merge-base", "--is-ancestor", &it.commit, &began]).await?;
            earlier.status.success()
        };
        came |= !back;
    }
    if !came {
        return Ok(Vec::new());
    }

    // Others may have made commits for this turn as well, in worktrees of their own. No server has seen those.
    let age = format!("--max-age={since}");
    let new = run(folder, ["rev-list", &age, &ended, "--not", &began, "--remotes"]).await?;
    let mut own: Vec<String> = text(&new.stdout).lines().map(str::to_owned).collect();
    done(new)?;
    own.extend(moves.iter().filter(|it| it.makes()).map(|it| it.commit.clone()));
    let mut asked = tempfile::tempfile()?;
    own.iter().try_for_each(|it| writeln!(asked, "{it}"))?;
    asked.rewind()?;
    let mut command = git(folder);
    // Of a merge, only what is in none of its sides.
    command.args(["diff-tree", "--stdin", "--no-commit-id", "--root", "-r", "-c", "--name-only", "-z"]);
    let touched = finished({
        command.stdin(asked);
        command
    })
    .await?;
    let mut touched_by_turn = names(&touched.stdout);
    done(touched)?;
    // What was not committed at the beginning or at the end is the turn's as well.
    for (commit, tree) in [(began.as_str(), from), (&ended, &end.tree)] {
        let differing = ["diff-tree", "-r", "--no-renames", "--name-only", "-z", commit, tree];
        let differing = scratch.run(&differing).await?;
        touched_by_turn.extend(names(&differing.stdout));
        done(differing)?;
    }

    let all = scratch.run(&["diff-tree", "-r", "--no-renames", "--raw", "-z", from, &end.tree]).await?;
    let mut parts = all.stdout.split(|it| *it == 0);
    let mut brought = Vec::new();
    while let (Some(about), Some(path)) = (parts.next().filter(|it| !it.is_empty()), parts.next()) {
        // The modes and the objects before and after, and a letter.
        let about = String::from_utf8_lossy(about);
        let fields: Vec<&str> = about.split(' ').collect();
        let [_, mode, _, object, _] = fields[..] else { continue };
        if !touched_by_turn.contains(path) {
            brought.push([format!("{mode} {object}\t").as_bytes(), path, b"\0"].concat());
        }
    }
    done(all)?;
    Ok(brought)
}

fn names(listed: &[u8]) -> HashSet<Vec<u8>> {
    listed.split(|it| *it == 0).filter(|it| !it.is_empty()).map(<[u8]>::to_vec).collect()
}

/// When a commit was made, in seconds since 1970.
async fn made(folder: &Path, commit: &str) -> Result<u64> {
    let output = run(folder, ["rev-list", "--max-count=1", "--timestamp", commit]).await?;
    let said = text(&output.stdout);
    done(output)?;
    said.split(' ').next().unwrap_or_default().parse().context("a commit without a time")
}

/// A step from one commit to another.
struct Move {
    commit: String,
    what: String,
}

impl Move {
    /// Whether commits from elsewhere may have come with it. A merge brings some and makes one.
    fn brings(&self) -> bool {
        let act = self.what.split([' ', ':']).next().unwrap_or_default();
        self.what.starts_with("commit (merge)") || !["commit", "cherry-pick", "revert", "am"].contains(&act)
    }

    /// Whether the commit was made by it. Otherwise, it was there before.
    fn makes(&self) -> bool {
        let (act, how) = self.what.split_once(':').unwrap_or((&self.what, ""));
        // Of these, only some do.
        let picks = ["(pick)", "(reword)", "(squash)", "(fixup)", "(edit)", "(continue)"];
        match act.split(' ').next().unwrap_or_default() {
            "commit" | "cherry-pick" | "revert" | "am" => true,
            "merge" => how.trim_start().starts_with("Merge made"),
            "pull" | "rebase" => {
                how.trim_start().starts_with("Merge made") || picks.iter().any(|it| act.ends_with(it))
            }
            _ => false,
        }
    }
}

/// What was checked out in the folder one after the other in this time, as Git noted it.
async fn moves(folder: &Path, since: u64, until: u64) -> Result<Vec<Move>> {
    let look = ["log", "--walk-reflogs", "--no-show-signature", "--date=unix", "--format=%H %gd %gs", "HEAD"];
    let log = run(folder, look.into_iter().chain(["--"])).await?;
    let said = String::from_utf8_lossy(&log.stdout).into_owned();
    done(log)?;
    let read = |line: &str| {
        let (commit, rest) = line.split_once(" HEAD@{")?;
        let (at, what) = rest.split_once("} ")?;
        let at: u64 = at.parse().ok()?;
        Some((at, Move { commit: commit.to_owned(), what: what.to_owned() }))
    };
    let moves = said.lines().filter_map(read);
    Ok(moves.filter(|(at, _)| (since..=until).contains(at)).map(|it| it.1).collect())
}

/// The tree `from` with these files.
async fn with(scratch: &Scratch<'_>, from: &str, entries: &[Entry]) -> Result<String> {
    done(scratch.run(&["read-tree", from]).await?)?;
    let mut asked = tempfile::tempfile()?;
    entries.iter().try_for_each(|it| asked.write_all(it))?;
    asked.rewind()?;
    let mut command = scratch.git();
    command.args(["update-index", "-z", "--index-info"]).stdin(asked);
    done(finished(command).await?)?;
    written(scratch).await
}

async fn written(scratch: &Scratch<'_>) -> Result<String> {
    let tree = scratch.run(&["write-tree"]).await?;
    let id = text(&tree.stdout);
    done(tree).map(|()| id)
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;
    use crate::checkpoint;
    use crate::tests::{repository_in, say};

    /// A project with the branch `other`, on which the file `theirs` is different.
    async fn project(dir: &Path) -> PathBuf {
        let root = dir.join("project");
        std::fs::create_dir(&root).unwrap();
        repository_in(&root).await;
        std::fs::write(root.join("theirs"), "old\n").unwrap();
        commit(&root, "theirs").await;
        say(&root, &["switch", "--quiet", "--create", "other"]).await;
        std::fs::write(root.join("theirs"), "new\n").unwrap();
        commit(&root, "other").await;
        say(&root, &["switch", "--quiet", "main"]).await;
        // What was before a turn is at least a second older.
        tokio::time::sleep(std::time::Duration::from_millis(1100)).await;
        root
    }

    async fn commit(root: &Path, title: &str) {
        say(root, &["add", "--all"]).await;
        say(root, &["commit", "--quiet", "--message", title]).await;
    }

    /// What the turn changed, asked while it runs and when it is over.
    async fn changed(root: &Path) -> String {
        let running = changes_of_turn(root, "refs/crucible/a", None, 100_000, false).await.unwrap();
        checkpoint(root, "refs/crucible/b").await.unwrap();
        let over = changes_of_turn(root, "refs/crucible/a", Some("refs/crucible/b"), 100_000, false);
        assert_eq!(over.await.unwrap(), running);
        let files =
            running.patch.lines().filter_map(|it| it.strip_prefix("diff --git a/")?.split(' ').next());
        files.collect::<Vec<_>>().join(" ")
    }

    #[tokio::test]
    async fn a_turn_did_not_change_what_another_branch_has() {
        let dir = tempfile::tempdir().unwrap();
        let root = project(dir.path()).await;
        // One file was changed before, and is still.
        std::fs::write(root.join("file"), "mine").unwrap();
        checkpoint(&root, "refs/crucible/a").await.unwrap();
        say(&root, &["switch", "--quiet", "other"]).await;
        assert_eq!(changed(&root).await, "");
        std::fs::write(root.join("new"), "new").unwrap();
        assert_eq!(changed(&root).await, "new");
        commit(&root, "own").await;
        assert_eq!(changed(&root).await, "new");
        // The same file from both sides.
        std::fs::write(root.join("theirs"), "newer\n").unwrap();
        assert_eq!(changed(&root).await, "new theirs");
    }

    #[tokio::test]
    async fn a_merge_brings_files_but_commits_do_not() {
        let dir = tempfile::tempdir().unwrap();
        let root = project(dir.path()).await;
        checkpoint(&root, "refs/crucible/a").await.unwrap();
        std::fs::write(root.join("new"), "new").unwrap();
        commit(&root, "own").await;
        assert_eq!(changed(&root).await, "new");
        say(&root, &["merge", "--quiet", "--no-edit", "other"]).await;
        assert_eq!(changed(&root).await, "new");
        say(&root, &["reset", "--quiet", "--hard", "HEAD~1"]).await;
        say(&root, &["rebase", "--quiet", "other"]).await;
        assert_eq!(changed(&root).await, "new");
    }

    #[tokio::test]
    async fn going_back_is_a_change() {
        let dir = tempfile::tempdir().unwrap();
        let root = project(dir.path()).await;
        checkpoint(&root, "refs/crucible/a").await.unwrap();
        say(&root, &["reset", "--quiet", "--hard", "HEAD~1"]).await;
        assert_eq!(changed(&root).await, "theirs");
    }

    #[tokio::test]
    async fn what_was_committed_and_came_back_from_the_server_is_the_turns() {
        let dir = tempfile::tempdir().unwrap();
        let root = project(dir.path()).await;
        checkpoint(&root, "refs/crucible/a").await.unwrap();
        say(&root, &["switch", "--quiet", "--create", "work"]).await;
        std::fs::write(root.join("new"), "new").unwrap();
        commit(&root, "own").await;
        // As a server does with a pull request: one new commit with all of it, on top of what others did.
        say(&root, &["switch", "--quiet", "other"]).await;
        say(&root, &["merge", "--quiet", "--squash", "work"]).await;
        say(&root, &["commit", "--quiet", "--message", "squashed"]).await;
        assert_eq!(changed(&root).await, "new");
    }
}
