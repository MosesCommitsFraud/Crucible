//! Which files differ from the last commit, and committing only some of them.

use std::path::Path;
use std::process::Stdio;

use anyhow::{Context, Result, ensure};
use tokio::io::AsyncWriteExt;
use tokio::process::Command;

use crate::{Refusal, Scratch, at, credits_agent, done, git, run};

/// A file that differs from the last commit.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Touched {
    /// From the top of the repository.
    pub path: String,
    /// The lines that came and went. `None` if it is no text.
    pub lines: Option<(u32, u32)>,
}

/// The files that [`commit_all`](crate::commit_all) would take, by their paths. Changes nothing, not even Git's index.
pub async fn touched(folder: &Path) -> Result<Vec<Touched>> {
    let scratch = Scratch::new(folder).await?.without_a_trace().await?;
    scratch.add().await?;
    let plain = ["-c", "diff.relative=false", "diff", "--cached", "--no-ext-diff", "--no-textconv"];
    let found = scratch.run(&[&plain[..], &["--no-renames", "--numstat", "-z"]].concat()).await?;
    let listed = String::from_utf8_lossy(&found.stdout).into_owned();
    done(found)?;
    let read = |line: &str| {
        let mut parts = line.splitn(3, '\t');
        let (added, removed, path) = (parts.next()?, parts.next()?, parts.next()?);
        let lines = added.trim_start().parse().ok().zip(removed.parse().ok());
        Some(Touched { path: path.to_owned(), lines })
    };
    Ok(listed.split('\0').filter_map(read).collect())
}

/// Commits these files the way they are now, and nothing else, not even what was staged before. That stays staged.
pub async fn commit_some(folder: &Path, message: &str, paths: &[String]) -> Result<()> {
    let message = message.trim();
    ensure!(!message.is_empty(), "a commit needs a message");
    ensure!(!paths.is_empty(), "a commit needs a file");
    ensure!(!credits_agent(message), Refusal::CreditsAgent);
    let new = run(folder, ["ls-files", "--others", "--exclude-standard", "--full-name", "-z"]).await?;
    let known = String::from_utf8_lossy(&new.stdout).into_owned();
    done(new)?;
    // Git only commits what it has heard of.
    let new: Vec<_> = known.split('\0').filter(|it| paths.iter().any(|path| path == it)).collect();
    if !new.is_empty() {
        with(git(folder), &["add", "--intent-to-add"], new).await?;
    }
    let paths = paths.iter().map(String::as_str).collect();
    with(git(folder), &["commit", "--quiet", "--only", "-m", message], paths).await
}

impl Scratch<'_> {
    /// Makes the copy what a commit of only these files would take.
    pub(crate) async fn add_some(&self, paths: &[String]) -> Result<()> {
        let head = self.run(&["read-tree", "HEAD"]).await?;
        if !head.status.success() {
            // Nothing was committed yet.
            done(self.run(&["read-tree", "--empty"]).await?)?;
        }
        with(self.git(), &["add", "--all"], paths.iter().map(String::as_str).collect()).await
    }
}

/// Runs Git for these paths. There may be more than fit into a command line.
async fn with(mut command: Command, arguments: &[&str], paths: Vec<&str>) -> Result<()> {
    let listed: String = paths.into_iter().map(|it| format!("{}\0", at(it))).collect();
    command.args(arguments).args(["--pathspec-from-file=-", "--pathspec-file-nul"]);
    command.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut child = command.spawn().context("could not run git")?;
    let mut input = child.stdin.take().context("could not talk to git")?;
    let write = async move {
        // If it ended early, what it says about that tells more.
        let _ = input.write_all(listed.as_bytes()).await;
    };
    let (_, output) = tokio::join!(write, child.wait_with_output());
    done(output.context("could not run git")?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::{repository_in, say};

    fn paths(found: &[Touched]) -> Vec<&str> {
        found.iter().map(|it| it.path.as_str()).collect()
    }

    #[tokio::test]
    async fn only_some_of_the_files_are_committed() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path();
        repository_in(folder).await;
        assert!(touched(folder).await.unwrap().is_empty());
        std::fs::create_dir(folder.join("deep")).unwrap();
        for (name, words) in
            [("file", "two\nlines\n"), ("grün [1]", "new\n"), ("deep/*", "star\n"), ("other", "\0")]
        {
            // Windows takes no star in a name.
            let name = if cfg!(windows) { name.replace('*', "it") } else { name.to_owned() };
            std::fs::write(folder.join(name), words).unwrap();
        }
        say(folder, &["add", "other"]).await;
        let found = touched(folder).await.unwrap();
        let star = if cfg!(windows) { "deep/it" } else { "deep/*" };
        assert_eq!(paths(&found), [star, "file", "grün [1]", "other"]);
        assert_eq!(found[2].lines, Some((1, 0)));
        assert_eq!(found[3].lines, None);

        assert!(commit_some(folder, "Nothing", &[]).await.is_err());
        let some = ["grün [1]".to_owned(), star.to_owned()];
        commit_some(folder, "Add two files", &some).await.unwrap();
        assert_eq!(paths(&touched(folder).await.unwrap()), ["file", "other"]);
        // What was staged still is.
        assert!(say(folder, &["status", "--porcelain"]).await.contains("A  other"));
    }

    #[tokio::test]
    async fn a_file_that_is_gone_can_be_committed_from_a_folder_below() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path();
        repository_in(folder).await;
        let below = folder.join("below");
        std::fs::create_dir(&below).unwrap();
        std::fs::write(below.join("new"), "").unwrap();
        say(folder, &["rm", "--quiet", "file"]).await;
        assert_eq!(paths(&touched(&below).await.unwrap()), ["below/new", "file"]);
        commit_some(&below, "Remove a file", &["file".to_owned()]).await.unwrap();
        commit_some(&below, "Add a file", &["below/new".to_owned()]).await.unwrap();
        assert!(touched(&below).await.unwrap().is_empty());
    }
}
