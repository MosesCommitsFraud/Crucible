//! Removing worktrees.

use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};
use std::time::Duration;

use anyhow::{Context, Result, bail, ensure};

use crate::{clone, done, own_folder, run, text, unsaved};

/// Removes a worktree and keeps its branch. Returns what is not saved, and then removes nothing unless
/// `discard` says that it may be lost.
///
/// Git would follow junctions on Windows and empty the folders they lead to, and it forgets a worktree of which it
/// could delete only a part. So it only gets to do its own part, once the folder is gone.
pub async fn remove_worktree(repository: &Path, folder: &Path, discard: bool) -> Result<Vec<String>> {
    if discard && folder.symlink_metadata().is_err() {
        // Only what Git knows about it is left.
        let arguments = ["worktree", "remove", "--force", "--"].map(OsStr::new);
        done(run(repository, arguments.into_iter().chain([folder.as_os_str()])).await?)?;
        return Ok(Vec::new());
    }
    let known = registered(repository, folder).await?;
    if !discard {
        let unsaved = unsaved(folder).await?;
        if !unsaved.is_empty() {
            return Ok(unsaved);
        }
    }
    let whole = folder.to_owned();
    let aside = tokio::task::spawn_blocking(move || set_aside(&whole)).await??;
    let mut arguments: Vec<&OsStr> = ["worktree", "remove", "--force", "--"].map(OsStr::new).into();
    arguments.push(folder.as_os_str());
    let removed = done(run(repository, arguments).await?);
    if removed.is_err() {
        // Windows keeps what a program still reads.
        clone::remove(&known).await?;
    }
    clone::remove(&aside).await?;
    Ok(Vec::new())
}

/// Where `repository` keeps what belongs to its worktree in `folder`. Fails if it is none of its own, or if the user
/// locked it.
async fn registered(repository: &Path, folder: &Path) -> Result<PathBuf> {
    let none = || format!("{} is no worktree of this repository", folder.display());
    let known = own_folder(folder).with_context(none)?;
    let common = run(repository, ["rev-parse", "--path-format=absolute", "--git-common-dir"]).await?;
    let worktrees = Path::new(&text(&common.stdout)).join("worktrees");
    done(common)?;
    let back = std::fs::read_to_string(known.join("gitdir")).with_context(none)?;
    let same = |one: &Path, other: &Path| Some(one.canonicalize().ok()? == other.canonicalize().ok()?);
    let ours = known.parent().and_then(|it| same(it, &worktrees)) == Some(true)
        && same(&known.join(back.trim()), &folder.join(".git")) == Some(true);
    ensure!(ours, none());
    if let Ok(why) = std::fs::read_to_string(known.join("locked")) {
        bail!("the worktree {} is locked: {}", folder.display(), why.trim());
    }
    Ok(known)
}

/// Moves all that is in `folder` into a new one beside it, which is returned, and removes the empty folder. If a
/// program holds on to something in there, everything stays as it was. Links are moved, not what they lead to.
fn set_aside(folder: &Path) -> Result<PathBuf> {
    let (Some(parent), Some(name)) = (folder.parent(), folder.file_name()) else {
        bail!("{} cannot be removed", folder.display())
    };
    // Beside it, so that nothing has to be copied.
    let prefix: OsString = [name, OsStr::new(".removing-")].into_iter().collect();
    let aside = tempfile::Builder::new().prefix(&prefix).tempdir_in(parent);
    let aside = aside.context("could not make a folder beside the worktree")?.keep();
    let moved = move_all(folder, &aside).and_then(|()| patiently(|| std::fs::remove_dir(folder)));
    let Err(error) = moved else { return Ok(aside) };
    let failed = || format!("could not delete {}", folder.display());
    if move_all(&aside, folder).is_err() {
        return Err(error).context(format!("{}, and part of it is now in {}", failed(), aside.display()));
    }
    let _ = std::fs::remove_dir(&aside);
    Err(error).with_context(failed)
}

fn move_all(from: &Path, to: &Path) -> std::io::Result<()> {
    let mut names =
        std::fs::read_dir(from)?.map(|it| Ok(it?.file_name())).collect::<std::io::Result<Vec<_>>>()?;
    // Until the end, it is a worktree, should this be interrupted.
    names.sort_by_key(|it| it == ".git");
    names.iter().try_for_each(|name| patiently(|| std::fs::rename(from.join(name), to.join(name))))
}

/// Windows refuses for as long as a program has something open, and many look into a file only for a moment.
fn patiently(mut act: impl FnMut() -> std::io::Result<()>) -> std::io::Result<()> {
    for pause in [50, 200, 1000] {
        if act().is_ok() {
            return Ok(());
        }
        std::thread::sleep(Duration::from_millis(pause));
    }
    act()
}

/// The same for a worktree whose repository nobody knows any more, or that is gone itself. Without it, nobody can say
/// what is saved, so everything in the folder counts as unsaved.
pub async fn remove_leftover(folder: &Path, discard: bool) -> Result<Vec<String>> {
    // Without its own link, Git would look for a repository around the folder.
    let linked = folder.join(".git").is_file();
    let found = run(folder, ["rev-parse", "--path-format=absolute", "--git-common-dir"]).await?;
    if linked && found.status.success() {
        return remove_worktree(Path::new(&text(&found.stdout)), folder, discard).await;
    }
    if !discard {
        let entries = std::fs::read_dir(folder)?.flatten().map(|it| it.file_name());
        let mut names: Vec<_> = entries.map(|it| it.to_string_lossy().into_owned()).collect();
        names.retain(|it| it != ".git");
        names.sort();
        if !names.is_empty() {
            return Ok(names);
        }
    }
    std::fs::remove_dir_all(folder)
        .with_context(|| format!("could not delete all of {}", folder.display()))?;
    Ok(Vec::new())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::add_worktree;
    use crate::tests::{repository_in, say};

    async fn worktree(dir: &Path) -> (PathBuf, PathBuf) {
        let (root, tree) = (dir.join("project"), dir.join("tree"));
        std::fs::create_dir(&root).unwrap();
        repository_in(&root).await;
        add_worktree(&root, &tree, "work", None).await.unwrap();
        (root, tree)
    }

    /// Makes a folder that is another one, the way package managers do.
    fn link(from: &Path, to: &Path) {
        #[cfg(unix)]
        std::os::unix::fs::symlink(to, from).unwrap();
        #[cfg(windows)]
        {
            let mut command = std::process::Command::new("cmd");
            command.args(["/c", "mklink", "/J"]).arg(from).arg(to).stdout(std::process::Stdio::null());
            assert!(command.status().unwrap().success());
        }
    }

    #[tokio::test]
    async fn what_a_link_leads_to_stays() {
        let dir = tempfile::tempdir().unwrap();
        let (root, tree) = worktree(dir.path()).await;
        let shared = dir.path().join("shared");
        std::fs::create_dir(&shared).unwrap();
        std::fs::write(shared.join("mine"), "").unwrap();
        std::fs::create_dir(tree.join("deep")).unwrap();
        link(&tree.join("node_modules"), &shared);
        link(&tree.join("deep").join("link"), &shared);
        assert!(remove_worktree(&root, &tree, true).await.unwrap().is_empty());
        assert!(!tree.exists() && shared.join("mine").exists());
        // Nothing is left beside it either.
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 2);
        assert_eq!(say(&root, &["worktree", "list"]).await.lines().count(), 1);
    }

    #[tokio::test]
    async fn only_worktrees_of_the_repository_that_are_not_locked_go() {
        let dir = tempfile::tempdir().unwrap();
        let (root, tree) = worktree(dir.path()).await;
        let other = dir.path().join("other");
        std::fs::create_dir(&other).unwrap();
        repository_in(&other).await;
        assert!(remove_worktree(&other, &tree, true).await.is_err());
        // A copy has the link of the worktree, but is another folder.
        let copy = dir.path().join("copy");
        std::fs::create_dir(&copy).unwrap();
        std::fs::copy(tree.join(".git"), copy.join(".git")).unwrap();
        assert!(remove_worktree(&root, &copy, true).await.is_err());
        say(&root, &["worktree", "lock", tree.to_str().unwrap()]).await;
        assert!(remove_worktree(&root, &tree, true).await.is_err());
        assert!(tree.join("file").exists() && copy.join(".git").exists());
        // Files that nobody may change go as well.
        say(&root, &["worktree", "unlock", tree.to_str().unwrap()]).await;
        let mut only_read = std::fs::metadata(tree.join("file")).unwrap().permissions();
        only_read.set_readonly(true);
        std::fs::set_permissions(tree.join("file"), only_read).unwrap();
        remove_worktree(&root, &tree, true).await.unwrap();
        assert!(!tree.exists());

        // One that was deleted by hand is only forgotten.
        add_worktree(&root, &tree, "work", None).await.unwrap();
        std::fs::remove_dir_all(&tree).unwrap();
        remove_worktree(&root, &tree, true).await.unwrap();
        assert_eq!(say(&root, &["worktree", "list"]).await.lines().count(), 1);
    }

    #[cfg(windows)]
    #[tokio::test]
    async fn a_worktree_that_is_in_use_stays_whole() {
        use std::os::windows::fs::OpenOptionsExt;

        let dir = tempfile::tempdir().unwrap();
        let (root, tree) = worktree(dir.path()).await;
        std::fs::create_dir(tree.join("sub")).unwrap();
        for file in ["a", "sub/b", "z"] {
            std::fs::write(tree.join(file), file).unwrap();
        }
        let used = std::fs::File::options().read(true).share_mode(1).open(tree.join("sub/b")).unwrap();
        assert!(remove_worktree(&root, &tree, true).await.is_err());
        for file in ["a", "sub/b", "z", "file"] {
            assert!(tree.join(file).exists(), "{file}");
        }
        assert_eq!(crate::branch(&tree).await.unwrap().as_deref(), Some("work"));
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 2);
        drop(used);
        remove_worktree(&root, &tree, true).await.unwrap();
        assert!(!tree.exists());
    }
}
