//! Finding a name for a branch, and giving it another one.

use std::path::Path;

use anyhow::{Result, ensure};

use crate::{done, run, text};

/// Whether there is such a branch here, checked out or not.
pub async fn has_branch(folder: &Path, branch: &str) -> Result<bool> {
    let name = format!("refs/heads/{branch}");
    Ok(run(folder, ["show-ref", "--verify", "--quiet", &name]).await?.status.success())
}

/// The last commit of a branch as it was last seen on a server, on `origin` if more than one has it.
pub async fn pushed(folder: &Path, branch: &str) -> Result<Option<String>> {
    let listed = run(folder, ["remote"]).await?;
    let remotes = text(&listed.stdout);
    done(listed)?;
    let mut remotes: Vec<&str> = remotes.lines().collect();
    remotes.sort_by_key(|it| *it != "origin");
    for remote in remotes {
        let name = format!("refs/remotes/{remote}/{branch}^{{commit}}");
        let found = run(folder, ["rev-parse", "--verify", "--quiet", &name]).await?;
        if found.status.success() {
            return Ok(Some(text(&found.stdout)));
        }
    }
    Ok(None)
}

/// `wanted` if nobody has it, here or on a server, otherwise with a number behind it. Git takes no branch below
/// another one, so a part of the name may get the number too.
pub async fn free_name(folder: &Path, wanted: &str) -> Result<String> {
    let listed = run(folder, ["for-each-ref", "--format=%(refname)", "refs/heads", "refs/remotes"]).await?;
    let names = text(&listed.stdout).to_lowercase();
    done(listed)?;
    let own = |it: &str| {
        let there = |it: &str| Some(it.strip_prefix("refs/remotes/")?.split_once('/')?.1.to_owned());
        it.strip_prefix("refs/heads/").map(str::to_owned).or_else(|| there(it))
    };
    let taken: Vec<String> = names.lines().filter_map(own).collect();
    Ok(free(&taken, wanted))
}

/// Not every system tells large letters from small ones in the names of its files, which is where Git keeps them.
fn free(taken: &[String], wanted: &str) -> String {
    let parts: Vec<&str> = wanted.split('/').collect();
    let mut found = String::new();
    for (at, part) in parts.iter().enumerate() {
        let base = if found.is_empty() { (*part).to_owned() } else { format!("{found}/{part}") };
        let used = |name: &str| {
            let name = name.to_lowercase();
            let below = |it: &String| it.strip_prefix(&name).is_some_and(|it| it.starts_with('/'));
            taken.contains(&name) || (at + 1 == parts.len() && taken.iter().any(below))
        };
        let numbered = (2..).map(|it| format!("{base}-{it}"));
        found = std::iter::once(base.clone()).chain(numbered).find(|it| !used(it)).unwrap_or_default();
    }
    found
}

/// Gives the branch that is checked out in `folder` another name, unless it is on a different one by now.
pub async fn rename(folder: &Path, from: &str, to: &str) -> Result<()> {
    ensure!(crate::branch(folder).await?.as_deref() == Some(from), "the folder is on another branch by now");
    done(run(folder, ["branch", "--move", "--", from, to]).await?)
}

/// Deletes a branch that is not checked out if another one has all of it.
pub async fn drop_branch(folder: &Path, name: &str) -> Result<()> {
    done(run(folder, ["branch", "--quiet", "--delete", "--", name]).await?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::repository_in;

    #[test]
    fn a_taken_name_gets_a_number() {
        let taken = ["main", "crucible/fix", "crucible/fix-2", "feat", "docs/a/b"].map(String::from);
        let free = |it: &str| free(&taken, it);
        assert_eq!(
            (free("crucible/new"), free("crucible/fix")),
            ("crucible/new".into(), "crucible/fix-3".into())
        );
        assert_eq!(free("Crucible/Fix"), "Crucible/Fix-3");
        // One cannot be below another, nor above.
        assert_eq!((free("feat/x"), free("docs/a")), ("feat-2/x".into(), "docs/a-2".into()));
    }

    #[tokio::test]
    async fn a_branch_gets_another_name() {
        let dir = tempfile::tempdir().unwrap();
        repository_in(dir.path()).await;
        crate::switch(dir.path(), "one", true).await.unwrap();
        assert_eq!(free_name(dir.path(), "main").await.unwrap(), "main-2");
        assert!(rename(dir.path(), "main", "other").await.is_err(), "it is not checked out");
        assert!(rename(dir.path(), "one", "main").await.is_err(), "there is one");
        assert!(rename(dir.path(), "one", "not a name").await.is_err());
        rename(dir.path(), "one", "two").await.unwrap();
        assert_eq!(crate::branch(dir.path()).await.unwrap().as_deref(), Some("two"));
        assert!(
            has_branch(dir.path(), "two").await.unwrap() && !has_branch(dir.path(), "one").await.unwrap()
        );
    }
}
