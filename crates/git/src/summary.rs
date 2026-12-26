//! What a commit or a branch is about, for whoever writes a few words on it.

use std::path::Path;

use anyhow::Result;

use crate::{Scratch, done, run};

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Summary {
    /// The commits, the newest first, one in each line.
    pub commits: String,
    /// The files, one in each line, with what happened to them.
    pub files: String,
    pub patch: String,
}

/// The user's settings for diffs are meant for people.
const PLAIN: [&str; 4] = ["-c", "core.quotePath=false", "-c", "diff.relative=false"];
const PATCH: [&str; 5] = ["diff", "--no-color", "--no-ext-diff", "--no-textconv", "--minimal"];

/// What [`commit_all`](crate::commit_all) would take, or [`commit_some`](crate::commit_some) with these paths.
/// Changes nothing, not even Git's index.
pub async fn uncommitted_summary(folder: &Path, paths: Option<&[String]>) -> Result<Summary> {
    let scratch = Scratch::new(folder).await?.without_a_trace()?;
    match paths {
        Some(paths) => scratch.add_some(paths).await?,
        None => scratch.add().await?,
    }
    let read = async |arguments: &[&str]| {
        let output = scratch.run(&[&PLAIN[..], arguments].concat()).await?;
        let said = String::from_utf8_lossy(&output.stdout).trim_end().to_owned();
        done(output)?;
        anyhow::Ok(said)
    };
    let files = read(&["diff", "--cached", "--no-color", "--name-status"]).await?;
    let patch = read(&[&PATCH[..], &["--cached"]].concat()).await?;
    Ok(Summary { commits: String::new(), files, patch })
}

/// What the checked-out branch has that the branch `onto` of the server `remote` does not.
pub async fn branch_summary(folder: &Path, remote: &str, onto: &str) -> Result<Summary> {
    let base = format!("refs/remotes/{remote}/{onto}");
    let read = async |arguments: &[&str]| {
        let output = run(folder, [&PLAIN[..], arguments].concat()).await?;
        let said = String::from_utf8_lossy(&output.stdout).trim_end().to_owned();
        done(output)?;
        anyhow::Ok(said)
    };
    // The changes count from where the branch began, whatever came to the other one since.
    let (range, since) = (format!("{base}..HEAD"), format!("{base}...HEAD"));
    let log = ["log", "--oneline", "--no-color", "--no-decorate", "--no-show-signature", &range, "--"];
    Ok(Summary {
        commits: read(&log).await?,
        files: read(&["diff", "--stat", "--no-color", &since, "--"]).await?,
        patch: read(&[&PATCH[..], &[&since, "--"]].concat()).await?,
    })
}

/// What the last commits are called, the newest first.
pub async fn recent_titles(folder: &Path, most: usize) -> Result<Vec<String>> {
    let most = format!("--max-count={most}");
    let log = run(folder, ["log", &most, "--no-merges", "--no-show-signature", "--format=%s"]).await?;
    let titles =
        String::from_utf8_lossy(&log.stdout).lines().map(|it| it.trim().to_owned()).collect::<Vec<_>>();
    done(log)?;
    Ok(titles.into_iter().filter(|it| !it.is_empty()).collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::{repository_in, say};

    #[tokio::test]
    async fn a_summary_has_new_files_and_leaves_no_trace() {
        let dir = tempfile::tempdir().unwrap();
        repository_in(dir.path()).await;
        assert_eq!(uncommitted_summary(dir.path(), None).await.unwrap(), Summary::default());
        std::fs::write(dir.path().join("file"), "two").unwrap();
        std::fs::write(dir.path().join("grün"), "new").unwrap();
        let before = say(dir.path(), &["status", "--porcelain"]).await;
        let found = uncommitted_summary(dir.path(), None).await.unwrap();
        assert_eq!(found.files, "M\tfile\nA\tgrün");
        assert!(found.patch.contains("+two") && found.patch.contains("+new"));
        let one = uncommitted_summary(dir.path(), Some(&["grün".to_owned()])).await.unwrap();
        assert_eq!(one.files, "A\tgrün");
        assert_eq!(say(dir.path(), &["status", "--porcelain"]).await, before);
    }

    #[tokio::test]
    async fn the_first_commit_of_all_has_a_summary_too() {
        let dir = tempfile::tempdir().unwrap();
        say(dir.path(), &["init", "--quiet"]).await;
        std::fs::write(dir.path().join("new"), "one").unwrap();
        let found = uncommitted_summary(dir.path(), None).await.unwrap();
        assert_eq!(found.files, "A\tnew");
        assert!(found.patch.contains("+one"), "{}", found.patch);
    }

    #[tokio::test]
    async fn a_branch_is_told_apart_from_what_came_to_the_other_one_since() {
        let dir = tempfile::tempdir().unwrap();
        repository_in(dir.path()).await;
        let commit = async |file: &str, title: &str| {
            std::fs::write(dir.path().join(file), title).unwrap();
            say(dir.path(), &["add", "."]).await;
            say(dir.path(), &["commit", "--quiet", "--message", title]).await;
        };
        say(dir.path(), &["switch", "--quiet", "--create", "work"]).await;
        commit("mine", "Add mine").await;
        say(dir.path(), &["switch", "--quiet", "main"]).await;
        commit("theirs", "Add theirs").await;
        say(dir.path(), &["update-ref", "refs/remotes/origin/main", "main"]).await;
        say(dir.path(), &["switch", "--quiet", "work"]).await;
        let found = branch_summary(dir.path(), "origin", "main").await.unwrap();
        assert!(found.commits.ends_with(" Add mine") && found.commits.lines().count() == 1);
        assert!(found.files.contains("mine | 1 +") && !found.files.contains("theirs"));
        assert!(found.patch.contains("+Add mine") && !found.patch.contains("theirs"));
        assert_eq!(recent_titles(dir.path(), 20).await.unwrap(), ["Add mine", "first"]);
        assert_eq!(recent_titles(dir.path(), 1).await.unwrap(), ["Add mine"]);
        assert!(branch_summary(dir.path(), "origin", "gone").await.is_err());
    }
}
