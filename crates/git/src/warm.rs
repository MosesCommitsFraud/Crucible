//! What Git learned about the files for the last checkpoint. Its own index only tells that new and changed files differ,
//! so it would read all of them again for each one, which takes long if there are many or large ones.

use std::ffi::OsStr;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::io::{Seek, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use anyhow::{Context, Result};

use crate::{Scratch, copy_index, done, finished, run};

/// Below that, it is quicker to begin anew.
const WORTH: Duration = Duration::from_millis(500);

/// In Git's own folder for the worktree, so it goes with it. The rest of the name says what it goes with.
const NAME: &str = "crucible-index-";

impl Scratch<'_> {
    /// Tells the copy about every file like [`Scratch::add_whole`], with the help of what was learned the last time.
    pub(crate) async fn add_quickly(&self) -> Result<()> {
        self.add_warm(WORTH).await
    }

    async fn add_warm(&self, worth: Duration) -> Result<()> {
        let user = self.index.with_file_name("user");
        if self.index.exists() {
            copy_index(&self.index, &user)?;
        }
        let known = known(&self.place);
        let mut key = None;
        if !known.is_empty() {
            let now = self.key(&user).await?;
            let last = self.place.join(format!("{NAME}{now}"));
            key = Some(now);
            if known.contains(&last) && copy_index(&last, &self.index).is_ok() {
                let warm = async {
                    self.add_whole().await?;
                    self.drop_ignored(&user).await
                };
                match warm.await {
                    Ok(()) => {
                        self.remember(&last);
                        return Ok(());
                    }
                    Err(error) => {
                        log::warn!("what was known of the files is of no use: {error:#}");
                        let _ = std::fs::remove_file(&last);
                        // As if there had been nothing.
                        let _ = std::fs::remove_file(&self.index);
                        if user.exists() {
                            copy_index(&user, &self.index)?;
                        }
                    }
                }
            }
        }
        let began = Instant::now();
        self.add_whole().await?;
        if key.is_none() && began.elapsed() < worth {
            return Ok(());
        }
        let key = match key {
            Some(it) => it,
            None => self.key(&user).await?,
        };
        self.remember(&self.place.join(format!("{NAME}{key}")));
        Ok(())
    }

    /// Changes with everything that decides what Git makes of a file it has seen before: what the user has in the
    /// index and how, the settings, and how files are converted.
    async fn key(&self, user: &Path) -> Result<String> {
        let mut key = DefaultHasher::new();
        let mut entries = self.git();
        // All of the repository, also around the folder. What was learned there is only right for this one.
        entries.env("GIT_INDEX_FILE", user).args([
            "ls-files",
            "--full-name",
            "--stage",
            "-v",
            "-z",
            "--",
            ":/",
        ]);
        self.folder.hash(&mut key);
        let settings = run(self.folder, ["config", "--list", "-z"]);
        let (entries, settings) = tokio::try_join!(finished(entries), settings)?;
        entries.stdout.hash(&mut key);
        settings.stdout.hash(&mut key);
        done(entries)?;
        for file in [self.folder.join(".gitattributes"), self.place.join("info/attributes")] {
            std::fs::read(file).ok().hash(&mut key);
        }
        Ok(format!("{:016x}", key.finish()))
    }

    /// Git keeps what it knows, even if it is to be ignored by now.
    async fn drop_ignored(&self, user: &Path) -> Result<()> {
        let list = ["ls-files", "--cached", "--ignored", "--exclude-standard", "-z"];
        let ignored = self.run(&list).await?;
        if ignored.stdout.is_empty() {
            return done(ignored);
        }
        let mut theirs = self.git();
        theirs.env("GIT_INDEX_FILE", user).args(list);
        let theirs = finished(theirs).await?;
        let known: std::collections::HashSet<&[u8]> = theirs.stdout.split(|it| *it == 0).collect();
        let mut asked = tempfile::tempfile()?;
        for path in ignored.stdout.split(|it| *it == 0).filter(|it| !known.contains(it)) {
            asked.write_all(&[path, b"\0"].concat())?;
        }
        asked.rewind()?;
        let mut command = self.git();
        command.args(["update-index", "--force-remove", "-z", "--stdin"]).stdin(asked);
        done(ignored)?;
        done(finished(command).await?)
    }

    /// Keeps the copy as `name` for the next time, and nothing older. Without it, the next time only takes longer.
    fn remember(&self, name: &Path) {
        let kept = || {
            let new = tempfile::Builder::new().prefix("crucible-new-").tempfile_in(&self.place)?;
            let new = new.into_temp_path();
            copy_index(&self.index, &new)?;
            new.persist(name).context("could not name it")
        };
        if let Err(error) = kept() {
            log::warn!("could not keep what is known of the files: {error:#}");
        }
        known(&self.place).iter().filter(|it| *it != name).for_each(|it| drop(std::fs::remove_file(it)));
    }
}

fn known(place: &Path) -> Vec<PathBuf> {
    let ours = |name: &OsStr| name.to_str().is_some_and(|it| it.starts_with(NAME));
    let entries = std::fs::read_dir(place).into_iter().flatten().flatten();
    entries.filter(|it| ours(&it.file_name())).map(|it| it.path()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::{repository_in, say};
    use crate::text;

    /// What the copy has in the end, with and without the help.
    async fn both(root: &Path) -> (String, String) {
        let mut trees = Vec::new();
        for warm in [true, false] {
            let scratch = Scratch::new(root).await.unwrap();
            if warm {
                scratch.add_warm(Duration::ZERO).await.unwrap();
            } else {
                scratch.add_whole().await.unwrap();
            }
            let tree = scratch.run(&["write-tree"]).await.unwrap();
            assert!(tree.status.success());
            trees.push(text(&tree.stdout));
        }
        assert_eq!(known(&root.join(".git")).len(), 1);
        (trees.remove(0), trees.remove(0))
    }

    #[tokio::test]
    async fn the_help_changes_nothing_about_what_is_found() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        repository_in(root).await;
        let write = |name: &str, content: &str| std::fs::write(root.join(name), content).unwrap();
        write("new", "new");
        write("file", "two");
        let (warm, cold) = both(root).await;
        assert_eq!(warm, cold);
        // As long as before, in the same second.
        write("new", "old");
        write("other", "x");
        let (warm, cold) = both(root).await;
        assert_eq!(warm, cold);
        // By now it is to be ignored, and what the user added all the same is not.
        write(".gitignore", "other\nforced\n");
        write("forced", "x");
        let (warm, cold) = both(root).await;
        assert_eq!(warm, cold);
        say(root, &["add", "--force", "forced"]).await;
        let (warm, cold) = both(root).await;
        assert_eq!(warm, cold);
        assert!(say(root, &["ls-tree", "--name-only", &warm]).await.contains("forced"));
        // Told so, Git does not look at a file.
        say(root, &["update-index", "--assume-unchanged", "file"]).await;
        write("file", "three");
        let (warm, cold) = both(root).await;
        assert_eq!(warm, cold);
        say(root, &["update-index", "--no-assume-unchanged", "file"]).await;
        std::fs::remove_file(root.join("new")).unwrap();
        let (warm, cold) = both(root).await;
        assert_eq!(warm, cold);
        assert_eq!(say(root, &["show", &format!("{warm}:file")]).await, "three");
        // What cannot be read is as good as nothing.
        std::fs::write(&known(&root.join(".git"))[0], "broken").unwrap();
        let (warm, cold) = both(root).await;
        assert_eq!(warm, cold);
    }

    #[tokio::test]
    async fn a_new_file_is_only_read_once() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        repository_in(root).await;
        say(root, &["config", "filter.counts.clean", "echo read >> .git/reads; cat"]).await;
        std::fs::write(root.join(".gitattributes"), "big filter=counts\n").unwrap();
        std::fs::write(root.join("big"), "big").unwrap();
        // In the same second, Git would have to look again.
        tokio::time::sleep(Duration::from_millis(1100)).await;
        let reads = || std::fs::read_to_string(root.join(".git/reads")).unwrap().lines().count();
        for _ in 0..3 {
            Scratch::new(root).await.unwrap().add_warm(Duration::ZERO).await.unwrap();
            assert_eq!(reads(), 1);
        }
        // Not worth it.
        std::fs::remove_file(&known(&root.join(".git"))[0]).unwrap();
        Scratch::new(root).await.unwrap().add_warm(Duration::from_secs(600)).await.unwrap();
        assert!(known(&root.join(".git")).is_empty());
    }
}
