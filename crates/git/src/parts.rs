//! The repositories in a folder that belong to it: submodules that are checked out. Each keeps its own checkpoints under
//! the same names, since Git only notes in the one around it which commit they are on.

use std::collections::{BTreeMap, HashSet};
use std::io::{Seek, Write};
use std::path::{Path, PathBuf};

use anyhow::Result;

use crate::{Changes, Checkpoint, clip, done, finished, git, known, run, text};

/// One of them, or the folder itself.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct Part {
    pub folder: PathBuf,
    /// Its path from the top of the outermost repository with a slash behind it, or nothing for the folder itself.
    pub prefix: String,
}

/// All that are in `folder`, also those in others, the outer ones first.
pub(crate) async fn parts(folder: &Path) -> Result<Vec<Part>> {
    let top = folder.ancestors().find(|it| it.join(".git").exists());
    if !top.is_some_and(|it| it.join(".gitmodules").exists()) {
        return Ok(Vec::new());
    }
    let within = run(folder, ["rev-parse", "--show-prefix"]).await?;
    let mut left = vec![Part { folder: folder.to_owned(), prefix: text(&within.stdout) }];
    done(within)?;
    let mut found = Vec::new();
    while let Some(around) = left.pop() {
        let listed = run(&around.folder, ["ls-files", "--stage", "-z"]).await?;
        let entries = String::from_utf8_lossy(&listed.stdout).into_owned();
        done(listed)?;
        let paths =
            entries.split('\0').filter(|it| it.starts_with("160000 ")).filter_map(|it| it.split_once('\t'));
        for (_, path) in paths {
            let part = Part { folder: around.folder.join(path), prefix: format!("{}{path}/", around.prefix) };
            if part.folder.join(".git").exists() {
                found.push(part.clone());
                left.push(part);
            }
        }
    }
    found.sort();
    Ok(found)
}

/// Those of the [`parts`] that have a checkpoint with this name.
pub(crate) async fn with_checkpoint(folder: &Path, name: &str) -> Result<Vec<Part>> {
    let mut found = Vec::new();
    // Anything else is a commit of the outer one.
    if name.starts_with("refs/") {
        for part in parts(folder).await? {
            if known(&part.folder, name).await? {
                found.push(part);
            }
        }
    }
    Ok(found)
}

/// What changed in `folder` since the checkpoint `since`, together with what changed in its parts. `one` tells it for
/// a single one of them. It owns what it gets, or the result could not go to another thread.
pub(crate) async fn together<T: Future<Output = Result<Changes>>>(
    folder: &Path,
    since: &str,
    limit: usize,
    one: impl Fn(Part) -> T,
) -> Result<Changes> {
    let mut all = one(Part { folder: folder.to_owned(), prefix: String::new() }).await?;
    for part in with_checkpoint(folder, since).await? {
        let more = one(part).await?;
        all.patch.push_str(&more.patch);
        all.cut |= more.cut;
    }
    Ok(if all.patch.len() > limit { clip(all.patch, limit, false) } else { all })
}

/// Finds out for each path, counted from the top of the repository, which part it is in, and what it is called there.
pub(crate) async fn sorted(
    folder: &Path,
    since: &str,
    paths: &[String],
) -> Result<BTreeMap<PathBuf, Vec<String>>> {
    let parts = with_checkpoint(folder, since).await?;
    let mut sorted: BTreeMap<PathBuf, Vec<String>> = BTreeMap::new();
    for path in paths {
        // The innermost comes last.
        let inside = parts.iter().rev().find_map(|it| Some((&it.folder, path.strip_prefix(&it.prefix)?)));
        let (folder, path) =
            inside.map_or((folder, path.as_str()), |(folder, path)| (folder.as_path(), path));
        sorted.entry(folder.to_owned()).or_default().push(path.to_owned());
    }
    Ok(sorted)
}

/// Removes these checkpoints in the parts too, whatever they are there.
pub(crate) async fn forget(folder: &Path, checkpoints: &[Checkpoint]) -> Result<()> {
    let names: HashSet<&str> = checkpoints.iter().map(|it| it.name.as_str()).collect();
    for part in parts(folder).await? {
        let listed = run(&part.folder, ["for-each-ref", "--format=%(refname)"]).await?;
        let there = text(&listed.stdout);
        done(listed)?;
        let mut asked = tempfile::tempfile()?;
        for name in there.lines().filter(|it| names.contains(it)) {
            writeln!(asked, "delete {name}")?;
        }
        asked.rewind()?;
        let mut command = git(&part.folder);
        command.args(["update-ref", "--stdin"]).stdin(asked);
        done(finished(command).await?)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::{repository_in, say};
    use crate::{
        changes, changes_between, changes_of_turn, checkpoint, checkpoints, discard, inner_repositories,
        restore,
    };

    /// A project with the submodule `libs/one`, which has the submodule `two`.
    async fn project(dir: &Path) -> PathBuf {
        let [root, one, two] = ["project", "one", "two"].map(|it| dir.join(it));
        for folder in [&root, &one, &two] {
            std::fs::create_dir(folder).unwrap();
            repository_in(folder).await;
        }
        let add = ["-c", "protocol.file.allow=always", "submodule", "--quiet", "add"];
        for (folder, from, to) in [(&one, &two, "two"), (&root, &one, "libs/one")] {
            say(folder, &[&add[..], &[from.to_str().unwrap(), to]].concat()).await;
            say(folder, &["commit", "--quiet", "--all", "--message", "part"]).await;
        }
        let update =
            ["-c", "protocol.file.allow=always", "submodule", "--quiet", "update", "--init", "--recursive"];
        say(&root, &update).await;
        root
    }

    #[tokio::test]
    async fn what_is_in_submodules_is_kept_and_comes_back() {
        let dir = tempfile::tempdir().unwrap();
        let root = project(dir.path()).await;
        let read = |path: &str| std::fs::read_to_string(root.join(path)).unwrap();
        checkpoint(&root, "refs/crucible/a").await.unwrap();
        std::fs::write(root.join("file"), "outer").unwrap();
        std::fs::write(root.join("libs/one/file"), "inner").unwrap();
        std::fs::write(root.join("libs/one/two/file"), "innermost").unwrap();
        std::fs::write(root.join("libs/one/two/new"), "new").unwrap();
        checkpoint(&root, "refs/crucible/b").await.unwrap();

        let files = |patch: &str| {
            let files = patch.lines().filter_map(|it| it.strip_prefix("+++ b/"));
            files.map(str::to_owned).collect::<Vec<_>>().join(" ")
        };
        let all = "file libs/one/file libs/one/two/file libs/one/two/new";
        let between =
            changes_between(&root, "refs/crucible/a", "refs/crucible/b", 100_000, false).await.unwrap();
        assert_eq!(files(&between.patch), all);
        assert_eq!(files(&changes(&root, "refs/crucible/a", 100_000, false).await.unwrap().patch), all);
        let turn = changes_of_turn(&root, "refs/crucible/a", Some("refs/crucible/b"), 100_000, false).await;
        assert_eq!(turn.unwrap(), between);
        // Whole files only, wherever they are.
        let short =
            changes_between(&root, "refs/crucible/a", "refs/crucible/b", between.patch.len() - 1, false);
        let short = short.await.unwrap();
        assert!(short.cut && files(&short.patch).starts_with("file libs/one/file"), "{}", short.patch);
        assert!(inner_repositories(&root, "refs/crucible/a").await.unwrap().is_empty());
        assert_eq!(inner_repositories(&root, "refs/crucible/z").await.unwrap(), ["libs/one"]);

        // Seen from a folder inside, the paths are the same.
        let libs = root.join("libs");
        checkpoint(&libs, "refs/crucible/libs").await.unwrap();
        std::fs::write(root.join("libs/one/file"), "again").unwrap();
        let found = changes(&libs, "refs/crucible/libs", 100_000, false).await.unwrap();
        assert_eq!(files(&found.patch), "libs/one/file");

        let chosen = ["file".to_owned(), "libs/one/two/new".to_owned()];
        discard(&root, "refs/crucible/a", &chosen, "refs/crucible/c").await.unwrap();
        assert_eq!((read("file"), read("libs/one/two/file")), ("one".into(), "innermost".into()));
        assert!(!root.join("libs/one/two/new").exists());
        restore(&root, "refs/crucible/a", "refs/crucible/d").await.unwrap();
        assert_eq!((read("libs/one/file"), read("libs/one/two/file")), ("one".into(), "one".into()));
        restore(&root, "refs/crucible/c", "refs/crucible/e").await.unwrap();
        assert_eq!((read("file"), read("libs/one/two/new")), ("outer".into(), "new".into()));

        let kept = checkpoints(&root, "refs/crucible/").await.unwrap();
        crate::forget(&root, &kept).await.unwrap();
        assert_eq!(say(&root.join("libs/one/two"), &["for-each-ref", "refs/crucible"]).await, "");
    }
}
