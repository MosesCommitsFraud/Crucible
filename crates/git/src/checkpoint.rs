//! How the files of a folder looked at some moment, kept in its repository.

use std::path::Path;
use std::process::Output;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use anyhow::{Result, ensure};
use tokio::sync::Semaphore;
use tokio::task::JoinSet;

use crate::parts::{Part, parts, with_checkpoint};
use crate::{Refusal, Scratch, done, finished, git, run, text};

/// Who made these commits. Nobody sees them, and the user wrote none of them.
const MAKER: &str = "checkpoint@crucible.invalid";

/// On its own, Git does not wait until a reference is on the disk. After a power cut it could be empty, and then Git
/// finds fault with the whole repository. Where it is as safe, all objects are waited for together.
pub(crate) const LASTING: &[&str] = &[
    "-c",
    "core.fsync=objects,reference",
    "-c",
    if cfg!(any(windows, target_os = "macos")) { "core.fsyncMethod=batch" } else { "core.fsyncMethod=fsync" },
];

/// Keeps how `folder` looks now under the reference `name`, which must not be a branch: a commit of all files
/// that are not ignored. Its parents are what is checked out and, where that can be told, a commit of the index.
/// Neither the files nor the index nor any branch change. Submodules each keep one with the same name.
pub async fn checkpoint(folder: &Path, name: &str) -> Result<()> {
    checkpoint_unless(folder, name, &Arc::default()).await.map(drop)
}

/// The same, but keeps nothing if it is too `late` once all files were read, and says so. What Git learned about them
/// is of use the next time in any case.
pub async fn checkpoint_unless(folder: &Path, name: &str, late: &Arc<AtomicBool>) -> Result<bool> {
    // The folder itself is last, so what it has a checkpoint of is complete.
    let places = Arc::new(Semaphore::new(AT_ONCE));
    let mut all = JoinSet::new();
    for Part { folder, .. } in parts(folder).await? {
        let (places, late, name) = (places.clone(), late.clone(), name.to_owned());
        all.spawn(async move {
            let _place = places.acquire().await;
            if let Err(error) = checkpoint_one(&folder, &name, &late).await {
                log::warn!("no checkpoint {name} of a submodule: {error:#}");
            }
        });
    }
    while all.join_next().await.is_some() {}
    checkpoint_one(folder, name, late).await
}

/// How many submodules are looked at together.
const AT_ONCE: usize = 4;

/// Taking longer than this, it says in the log what it waited for.
const SLOW: Duration = Duration::from_secs(5);

/// How long each step of a checkpoint took.
struct Steps {
    began: Instant,
    last: Instant,
    took: Vec<(&'static str, Duration)>,
}

impl Steps {
    fn begin() -> Self {
        let now = Instant::now();
        Self { began: now, last: now, took: Vec::new() }
    }

    fn over(&mut self, step: &'static str) {
        self.took.push((step, self.last.elapsed()));
        self.last = Instant::now();
    }

    fn told(&self) -> String {
        let steps = self.took.iter().map(|(step, took)| format!("{step} {:.1} s", took.as_secs_f32()));
        steps.collect::<Vec<_>>().join(", ")
    }
}

async fn checkpoint_one(folder: &Path, name: &str, late: &AtomicBool) -> Result<bool> {
    let mut steps = Steps::begin();
    let kept = checkpoint_in_steps(folder, name, late, &mut steps).await;
    if steps.began.elapsed() >= SLOW {
        log::info!("the checkpoint {name} was slow: {}", steps.told());
    }
    kept
}

async fn checkpoint_in_steps(
    folder: &Path,
    name: &str,
    late: &AtomicBool,
    steps: &mut Steps,
) -> Result<bool> {
    let head = run(folder, ["rev-parse", "--verify", "--quiet", "HEAD^{commit}"]).await?;
    let commit = if head.status.success() { text(&head.stdout) } else { stand_in(folder).await? };
    let scratch = Scratch::new(folder).await?;
    steps.over("what is checked out");
    // Fails in the middle of a merge, when the index has no single version of a file.
    let staged = keep(folder, scratch.run(&["write-tree"]).await?, &[&commit]).await.ok();
    steps.over("the index");
    scratch.add_quickly().await?;
    steps.over("the files");
    let parents: Vec<&str> = [Some(commit.as_str()), staged.as_deref()].into_iter().flatten().collect();
    let tree = scratch.run(&["write-tree"]).await?;
    steps.over("their tree");
    if late.load(Ordering::SeqCst) {
        return Ok(false);
    }
    let files = keep(folder, tree, &parents).await?;
    let mut command = git(folder);
    command.args(LASTING).args(["update-ref", name, &files]);
    let named = done(finished(command).await?).map(|()| true);
    steps.over("the reference");
    named
}

/// Makes a commit of the tree that Git just wrote.
async fn keep(folder: &Path, tree: Output, parents: &[&str]) -> Result<String> {
    let id = text(&tree.stdout);
    done(tree)?;
    let mut command = git(folder);
    for role in ["AUTHOR", "COMMITTER"] {
        command.env(format!("GIT_{role}_NAME"), "Crucible");
        command.env(format!("GIT_{role}_EMAIL"), MAKER);
    }
    command.args(LASTING).args(["commit-tree", &id, "-m", "Crucible checkpoint"]);
    command.args(parents.iter().flat_map(|it| ["-p", it]));
    let output = finished(command).await?;
    let commit = text(&output.stdout);
    done(output)?;
    Ok(commit)
}

/// An empty commit to stand for what is checked out in a repository without a commit yet.
async fn stand_in(folder: &Path) -> Result<String> {
    let head = run(folder, ["symbolic-ref", "--quiet", "HEAD"]).await?;
    let branch = text(&head.stdout);
    ensure!(
        !branch.is_empty() && !crate::known(folder, &branch).await?,
        "what is checked out cannot be read"
    );
    keep(folder, run(folder, ["mktree"]).await?, &[]).await
}

/// Whether `commit` is one that only stands for none.
pub(crate) async fn stands_in(folder: &Path, commit: &str) -> Result<bool> {
    let output = run(folder, ["show", "--no-patch", "--no-show-signature", "--format=%ae", commit]).await?;
    let author = text(&output.stdout);
    done(output)?;
    Ok(author == MAKER)
}

/// Makes the files in `folder`, which must be a whole worktree, what they were at the checkpoint `name`. How they
/// look now is kept under `before` first. What is checked out stays, so commits made since then are not lost: the
/// files just differ from them. Ignored files stay too, and repositories inside this one other than its submodules.
///
/// Git refuses, and changes nothing, if a file changes after it was kept.
pub async fn restore(folder: &Path, name: &str, before: &str) -> Result<()> {
    checkpoint(folder, before).await?;
    let mut places = vec![folder.to_owned()];
    places.extend(with_checkpoint(folder, name).await?.into_iter().map(|it| it.folder));
    for place in &places {
        ensure!(staged(place, before).await?.is_some(), Refusal::Merging);
    }
    for place in &places {
        restore_one(place, name, before).await?;
    }
    Ok(())
}

async fn restore_one(folder: &Path, name: &str, before: &str) -> Result<()> {
    replace(folder, before, name).await?;
    if let Some(index) = staged(folder, name).await? {
        stage(folder, &index).await?;
    }
    Ok(())
}

/// The tree of what was in the index at a checkpoint, if that could be kept.
pub(crate) async fn staged(folder: &Path, name: &str) -> Result<Option<String>> {
    let found = run(folder, ["rev-parse", "--verify", "--quiet", &format!("{name}^2^{{tree}}")]).await?;
    Ok(found.status.success().then(|| text(&found.stdout)))
}

pub(crate) async fn stage(folder: &Path, tree: &str) -> Result<()> {
    done(run(folder, ["read-tree", tree]).await?)?;
    // Says which files differ, which is no failure.
    run(folder, ["update-index", "-q", "--refresh"]).await?;
    Ok(())
}

/// Changes the files in `folder` from the tree `before`, which is how they are now, to the tree `name`.
pub(crate) async fn replace(folder: &Path, before: &str, name: &str) -> Result<()> {
    let scratch = Scratch::new(folder).await?;
    scratch.add_whole().await?;
    // Git would replace ignored files without a word, and no checkpoint has them.
    let added = ["diff", "--name-only", "--no-renames", "--diff-filter=A", "-z", before, name, "--"];
    let added = scratch.run(&added).await?;
    let paths = String::from_utf8_lossy(&added.stdout).into_owned();
    done(added)?;
    let paths: Vec<_> = paths.split('\0').filter(|it| !it.is_empty()).collect();
    let there: Vec<_> = paths.into_iter().filter(|it| folder.join(it).symlink_metadata().is_ok()).collect();
    if !there.is_empty() {
        let gone = ["diff", "--name-only", "--no-renames", "--diff-filter=D", "-z", before, name, "--"];
        let gone = scratch.run(&gone).await?;
        let list = String::from_utf8_lossy(&gone.stdout).into_owned();
        done(gone)?;
        for path in there {
            // Most systems find a file that only its case tells apart, and that one is known.
            let same = |it: &str| {
                it.to_lowercase() == path.to_lowercase()
                    && folder.join(it).canonicalize().ok() == folder.join(path).canonicalize().ok()
            };
            ensure!(list.split('\0').any(same), "{path} is ignored now and would be replaced");
        }
    }
    done(scratch.run(&["read-tree", "-m", "-u", before, name]).await?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::{repository_in, say};
    use crate::{add_worktree_from, changes, changes_between, discard};

    #[tokio::test]
    async fn a_repository_without_a_commit_has_checkpoints_too() {
        let dir = tempfile::tempdir().unwrap();
        let (root, tree) = (dir.path().join("project"), dir.path().join("tree"));
        std::fs::create_dir(&root).unwrap();
        say(&root, &["init", "--quiet", "--initial-branch", "main"]).await;
        checkpoint(&root, "refs/crucible/a").await.unwrap();
        std::fs::write(root.join("file"), "early").unwrap();
        std::fs::write(root.join("other"), "mine").unwrap();
        checkpoint(&root, "refs/crucible/b").await.unwrap();
        std::fs::write(root.join("file"), "later").unwrap();
        assert!(crate::head(&root).await.unwrap().is_none());

        let first =
            changes_between(&root, "refs/crucible/a", "refs/crucible/b", 10_000, false).await.unwrap();
        assert!(first.patch.contains("+early") && first.patch.contains("+mine"), "{}", first.patch);
        let since = changes(&root, "refs/crucible/b", 10_000, false).await.unwrap();
        assert!(since.patch.contains("-early") && since.patch.contains("+later"), "{}", since.patch);
        discard(&root, "refs/crucible/a", &["other".into()], "refs/crucible/c").await.unwrap();
        assert!(!root.join("other").exists());
        restore(&root, "refs/crucible/b", "refs/crucible/d").await.unwrap();
        let read = |folder: &Path, file: &str| std::fs::read_to_string(folder.join(file)).unwrap();
        assert_eq!((read(&root, "file"), read(&root, "other")), ("early".into(), "mine".into()));
        assert!(crate::head(&root).await.unwrap().is_none());

        // A branch that starts there does so at what there is by now, with the files from then.
        repository_in(&root).await;
        add_worktree_from(&root, &tree, "work", "refs/crucible/b").await.unwrap();
        assert_eq!((read(&tree, "file"), read(&tree, "other")), ("early".into(), "mine".into()));
        assert_eq!(say(&tree, &["log", "--format=%s"]).await, "first");
    }

    #[tokio::test]
    async fn a_checkpoint_has_everything_although_git_minds_the_ends_of_lines() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        repository_in(root).await;
        for name in ["core.autocrlf", "core.safecrlf"] {
            say(root, &["config", name, "true"]).await;
        }
        std::fs::write(root.join("mixed"), "a\nb\r\nc\n").unwrap();
        std::fs::write(root.join("new"), "new").unwrap();
        checkpoint(root, "refs/crucible/a").await.unwrap();
        assert_eq!(say(root, &["ls-tree", "--name-only", "refs/crucible/a"]).await, "file\nmixed\nnew");
    }

    #[tokio::test]
    async fn a_file_that_only_changed_its_case_goes_back() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        repository_in(root).await;
        std::fs::write(root.join("Readme.md"), "one").unwrap();
        say(root, &["add", "--all"]).await;
        checkpoint(root, "refs/crucible/a").await.unwrap();
        say(root, &["mv", "Readme.md", "README.md"]).await;
        std::fs::write(root.join("README.md"), "two").unwrap();
        restore(root, "refs/crucible/a", "refs/crucible/b").await.unwrap();
        let names: Vec<_> = std::fs::read_dir(root).unwrap().map(|it| it.unwrap().file_name()).collect();
        assert!(names.contains(&"Readme.md".into()) && !names.contains(&"README.md".into()), "{names:?}");
        assert_eq!(std::fs::read_to_string(root.join("Readme.md")).unwrap(), "one");
        // What Git ignores is still not written over.
        say(root, &["rm", "--quiet", "-r", "--cached", "."]).await;
        std::fs::remove_file(root.join("Readme.md")).unwrap();
        std::fs::write(root.join(".git/info/exclude"), "Readme.md\n").unwrap();
        checkpoint(root, "refs/crucible/c").await.unwrap();
        std::fs::write(root.join("Readme.md"), "mine").unwrap();
        assert!(restore(root, "refs/crucible/a", "refs/crucible/d").await.is_err());
    }

    /// A filter that fails makes Git stop in the middle.
    #[tokio::test]
    async fn half_a_checkpoint_is_none() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        repository_in(root).await;
        say(root, &["config", "filter.broken.clean", "exit 1"]).await;
        say(root, &["config", "filter.broken.required", "true"]).await;
        std::fs::write(root.join(".gitattributes"), "*.big filter=broken\n").unwrap();
        std::fs::write(root.join("a.big"), "big").unwrap();
        std::fs::write(root.join("new"), "new").unwrap();
        assert!(checkpoint(root, "refs/crucible/a").await.is_err());
        assert!(!crate::known(root, "refs/crucible/a").await.unwrap());
    }
}
