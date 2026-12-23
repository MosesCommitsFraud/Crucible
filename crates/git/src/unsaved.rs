//! What would be lost with a worktree.

use std::collections::HashSet;
use std::ffi::{OsStr, OsString};
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use anyhow::Result;

use crate::{done, run, text};

/// Which files keep a worktree from being removed. Repositories in it that nobody else has always do.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Keeping {
    /// All that no commit has, except packages that can be fetched again.
    Any,
    /// Not those that Git ignores.
    Changes,
    /// Only those that Git knows.
    Tracked,
}

/// What would be lost with this worktree: files that are not committed, also ignored ones such as `.env`, commits
/// that no branch has, and repositories in it with work of their own. Empty if nothing would.
pub async fn unsaved(folder: &Path) -> Result<Vec<String>> {
    lost(folder, |_, _| true).await
}

/// Like [`unsaved`], but files that do not matter to the user are left out.
pub async fn unsaved_but(folder: &Path, keeping: Keeping) -> Result<Vec<String>> {
    let matters = |state: &str, path: &str| match keeping {
        Keeping::Any => !path.split('/').any(|it| it == "node_modules"),
        Keeping::Changes => state != "!!",
        Keeping::Tracked => !matches!(state, "!!" | "??"),
    };
    lost(folder, matters).await
}

async fn lost(folder: &Path, matters: impl Fn(&str, &str) -> bool) -> Result<Vec<String>> {
    let parts = parts(folder).await?;
    let output = run(folder, ["status", "-z"].iter().chain(&LOOK)).await?;
    let files = String::from_utf8_lossy(&output.stdout).into_owned();
    done(output)?;
    let entries = files.split('\0').filter_map(|it| Some((it.get(..2)?.to_owned(), it.get(3..)?.to_owned())));
    let files = entries.chain(parts.files).filter(|(state, path)| matters(state, path)).map(|it| it.1);

    let beyond = run(folder, ["rev-list", "HEAD", "--not", "--branches", "--remotes", "--tags"]).await?;
    let commits = text(&beyond.stdout);
    done(beyond)?;
    let commits = commits.lines().map(|it| format!("commit {it}")).chain(parts.commits);

    let others = others(folder, parts.places).await?;
    Ok(others.into_iter().map(|it| format!("repository {it}")).chain(files).chain(commits).collect())
}

/// The user may have told Git not to name new files, or what changed in the repositories inside.
const LOOK: [&str; 5] =
    ["--porcelain=v1", "--ignored", "--no-renames", "--untracked-files=normal", "--ignore-submodules=none"];

/// The repositories inside a worktree that belong to it.
#[derive(Default)]
struct Parts {
    places: Vec<String>,
    files: Vec<(String, String)>,
    commits: Vec<String>,
}

/// Git only sums up the files of these. Their commits that no server has go with the worktree too, as it has copies
/// of its own.
async fn parts(folder: &Path) -> Result<Parts> {
    let mut parts = Parts::default();
    if !folder.join(".gitmodules").exists() {
        return Ok(parts);
    }
    let look = format!(
        r#"echo ">$displaypath"; git status {}; git rev-list --branches HEAD --not --remotes --tags"#,
        LOOK.join(" ")
    );
    let output = run(folder, ["submodule", "foreach", "--quiet", "--recursive", &look]).await?;
    let said = String::from_utf8_lossy(&output.stdout).into_owned();
    done(output)?;
    let mut place = String::new();
    for line in said.lines() {
        if let Some(path) = line.strip_prefix('>') {
            place = path.to_owned();
            parts.places.push(place.clone());
        } else if matches!(line.len(), 40 | 64) && line.bytes().all(|it| it.is_ascii_hexdigit()) {
            parts.commits.push(format!("commit {line} in {place}"));
        } else if let (Some(state), Some(path)) = (line.get(..2), line.get(3..)) {
            parts.files.push((state.to_owned(), format!("{place}/{}", path.trim_matches('"'))));
        }
    }
    Ok(parts)
}

/// Repositories somewhere in the worktree that Git knows nothing of, such as a clone in an ignored folder, unless all
/// of what is in them is elsewhere too. Also folders that nobody may look into, since there could be one in there.
async fn others(folder: &Path, parts: Vec<String>) -> Result<Vec<String>> {
    let root = folder.to_owned();
    let found = tokio::task::spawn_blocking(move || {
        let parts = parts.iter().map(|it| root.join(it)).collect();
        search(&root, &parts)
    });
    let mut others = Vec::new();
    for (found, kind) in found.await? {
        let name = found.strip_prefix(folder)?.to_string_lossy().replace('\\', "/");
        let saved = match kind {
            Found::Bare => is_tracked(folder, &format!("{name}/HEAD")).await?,
            Found::WithFiles => is_elsewhere(folder, &found).await?,
            Found::Closed => false,
        };
        if !saved {
            others.push(name);
        }
    }
    others.sort();
    Ok(others)
}

enum Found {
    /// A repository without files of its own, as on a server.
    Bare,
    WithFiles,
    /// What is in there cannot be read.
    Closed,
}

/// All repositories below `root` but these. Links are not followed.
fn search(root: &Path, but: &HashSet<PathBuf>) -> Vec<(PathBuf, Found)> {
    let mut found = Vec::new();
    let mut left = vec![root.to_owned()];
    while let Some(folder) = left.pop() {
        let (inside, names) = match read(&folder) {
            Ok(it) => it,
            // It went away meanwhile.
            Err(error) if error.kind() == ErrorKind::NotFound => continue,
            Err(_) => {
                found.push((folder, Found::Closed));
                continue;
            }
        };
        let has = |it: &str| names.contains(OsStr::new(it));
        left.extend(inside);
        if folder == root || but.contains(&folder) {
        } else if has(".git") {
            if !leads_nowhere(&folder) {
                found.push((folder, Found::WithFiles));
            }
        } else if ["HEAD", "objects", "refs"].into_iter().all(has) {
            found.push((folder, Found::Bare));
        }
    }
    found
}

/// The folders in this one that are no links and not Git's own, and the names of everything in it.
fn read(folder: &Path) -> std::io::Result<(Vec<PathBuf>, HashSet<OsString>)> {
    let (mut inside, mut names) = (Vec::new(), HashSet::new());
    for entry in std::fs::read_dir(folder)? {
        let entry = entry?;
        let name = entry.file_name();
        if name != ".git" && entry.file_type()?.is_dir() {
            inside.push(entry.path());
        }
        names.insert(name);
    }
    Ok((inside, names))
}

/// Whether what `folder` was a worktree of is gone.
fn leads_nowhere(folder: &Path) -> bool {
    crate::own_folder(folder).is_some_and(|it| matches!(it.try_exists(), Ok(false)))
}

/// Tests may have a repository among their files.
async fn is_tracked(folder: &Path, path: &str) -> Result<bool> {
    let output = run(folder, ["--literal-pathspecs", "ls-files", "-z", "--", path]).await?;
    let tracked = !output.stdout.is_empty();
    done(output).map(|()| tracked)
}

/// Whether everything of the repository in `folder` is somewhere else than in the worktree `within`, apart from what it
/// ignores. If Git cannot say, it is not.
async fn is_elsewhere(within: &Path, folder: &Path) -> Result<bool> {
    let common = run(folder, ["rev-parse", "--path-format=absolute", "--git-common-dir"]).await?;
    let (Ok(common), Ok(within)) = (Path::new(&text(&common.stdout)).canonicalize(), within.canonicalize())
    else {
        return Ok(false);
    };
    let look = ["status", "--porcelain=v1", "--untracked-files=normal", "--ignore-submodules=none"];
    // The last one is what the user put aside, which is there or not.
    let sent = ["--branches", "HEAD", "--glob=refs/stas[h]", "--not", "--remotes"];
    // The branches of another repository stay when only a worktree of it goes.
    let on_branch = ["HEAD", "--not", "--branches", "--remotes", "--tags"];
    let commits = if common.starts_with(within) { sent } else { on_branch };
    let beyond = [&["rev-list", "--max-count=1"], &commits[..]].concat();
    for asked in [&look[..], &beyond] {
        let said = run(folder, asked).await?;
        if !said.status.success() || !said.stdout.is_empty() {
            return Ok(false);
        }
    }
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::{repository_in, say};
    use crate::{add_worktree, remove_worktree};

    /// A project that ignores the folder `cache`, and a worktree of it.
    async fn worktree(dir: &Path) -> (PathBuf, PathBuf) {
        let (root, tree) = (dir.join("project"), dir.join("tree"));
        std::fs::create_dir(&root).unwrap();
        repository_in(&root).await;
        std::fs::write(root.join(".gitignore"), "cache/\n").unwrap();
        say(&root, &["add", "."]).await;
        say(&root, &["commit", "--quiet", "--message", "ignore"]).await;
        add_worktree(&root, &tree, "work", None).await.unwrap();
        (root, tree)
    }

    #[tokio::test]
    async fn new_files_count_although_the_user_does_not_want_to_see_them() {
        let dir = tempfile::tempdir().unwrap();
        let (root, tree) = worktree(dir.path()).await;
        say(&root, &["config", "status.showUntrackedFiles", "no"]).await;
        std::fs::write(tree.join("idea"), "mine").unwrap();
        assert_eq!(unsaved_but(&tree, Keeping::Changes).await.unwrap(), ["idea"]);
        assert_eq!(remove_worktree(&root, &tree, false).await.unwrap(), ["idea"]);
        assert!(tree.join("idea").exists());
    }

    #[tokio::test]
    async fn a_file_with_a_long_path_counts() {
        let dir = tempfile::tempdir().unwrap();
        let (root, tree) = worktree(dir.path()).await;
        // Only so can Windows make it.
        let mut folder = tree.canonicalize().unwrap();
        folder.extend(["a".repeat(60), "b".repeat(60), "c".repeat(60), "d".repeat(60), "e".repeat(60)]);
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join("mine"), "").unwrap();
        assert_eq!(unsaved_but(&tree, Keeping::Changes).await.unwrap().len(), 1);
        crate::checkpoint(&tree, "refs/crucible/a").await.unwrap();
        assert!(say(&tree, &["ls-tree", "-r", "--name-only", "refs/crucible/a"]).await.contains("eee/mine"));
        assert!(remove_worktree(&root, &tree, true).await.unwrap().is_empty());
        assert!(!tree.exists());
    }

    #[tokio::test]
    async fn a_repository_in_an_ignored_folder_is_not_lost() {
        let dir = tempfile::tempdir().unwrap();
        let (_, tree) = worktree(dir.path()).await;
        let clone = tree.join("cache/deep/clone");
        std::fs::create_dir_all(&clone).unwrap();
        repository_in(&clone).await;
        for keeping in [Keeping::Changes, Keeping::Tracked] {
            assert_eq!(unsaved_but(&tree, keeping).await.unwrap(), ["repository cache/deep/clone"]);
        }
        assert_eq!(unsaved(&tree).await.unwrap(), ["repository cache/deep/clone", "cache/"]);

        // Once a server has all of it, it can be fetched again.
        let server = dir.path().join("server");
        let server = server.to_str().unwrap();
        say(&clone, &["init", "--quiet", "--bare", server]).await;
        say(&clone, &["remote", "add", "origin", server]).await;
        say(&clone, &["push", "--quiet", "origin", "main"]).await;
        assert!(unsaved_but(&tree, Keeping::Changes).await.unwrap().is_empty());
        // What was put aside is on no branch.
        std::fs::write(clone.join("file"), "two").unwrap();
        assert_eq!(unsaved_but(&tree, Keeping::Changes).await.unwrap().len(), 1);
        say(&clone, &["stash", "--quiet"]).await;
        assert_eq!(unsaved_but(&tree, Keeping::Changes).await.unwrap().len(), 1);
    }

    #[tokio::test]
    async fn a_worktree_inside_counts_only_with_what_is_not_on_its_branch() {
        let dir = tempfile::tempdir().unwrap();
        let (root, tree) = worktree(dir.path()).await;
        let inner = tree.join("cache/inner");
        add_worktree(&root, &inner, "inner", None).await.unwrap();
        say(&inner, &["commit", "--quiet", "--allow-empty", "--message", "on its branch"]).await;
        assert!(unsaved_but(&tree, Keeping::Changes).await.unwrap().is_empty());
        std::fs::write(inner.join("file"), "two").unwrap();
        assert_eq!(unsaved_but(&tree, Keeping::Changes).await.unwrap(), ["repository cache/inner"]);
        say(&inner, &["checkout", "--quiet", "--detach"]).await;
        say(&inner, &["commit", "--quiet", "--all", "--message", "on none"]).await;
        assert_eq!(unsaved_but(&tree, Keeping::Changes).await.unwrap(), ["repository cache/inner"]);
    }

    #[tokio::test]
    async fn a_repository_without_files_counts_unless_the_project_tracks_it() {
        let dir = tempfile::tempdir().unwrap();
        let (_, tree) = worktree(dir.path()).await;
        for folder in ["cache/server.git", "samples/server.git"] {
            for inside in ["objects", "refs"] {
                std::fs::create_dir_all(tree.join(folder).join(inside)).unwrap();
                std::fs::write(tree.join(folder).join(inside).join("one"), "").unwrap();
            }
            std::fs::write(tree.join(folder).join("HEAD"), "ref: refs/heads/main").unwrap();
        }
        say(&tree, &["add", "samples"]).await;
        say(&tree, &["commit", "--quiet", "--message", "samples"]).await;
        assert_eq!(unsaved_but(&tree, Keeping::Changes).await.unwrap(), ["repository cache/server.git"]);
    }
}
