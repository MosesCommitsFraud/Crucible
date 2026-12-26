//! The files of a repository as any branch, tag or commit has them, read without checking anything out.

use std::path::Path;

use anyhow::Result;

use crate::{Entry, done, run};

/// What a stand of the repository can be named by.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Branch,
    Remote,
    Tag,
}

/// A branch or tag, the newest first within each kind.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Named {
    pub name: String,
    pub kind: Kind,
}

/// The branches, the branches of servers and the tags.
pub async fn names(folder: &Path) -> Result<Vec<Named>> {
    let mut found = Vec::new();
    for (place, kind) in
        [("refs/heads", Kind::Branch), ("refs/remotes", Kind::Remote), ("refs/tags", Kind::Tag)]
    {
        let format = "--format=%(refname:short) %(refname)";
        let listed = run(folder, ["for-each-ref", "--sort=-creatordate", format, place]).await?;
        let names = String::from_utf8_lossy(&listed.stdout).into_owned();
        done(listed)?;
        // What a server's HEAD points to is another of its branches. Its short name is only that of the server.
        let names = names.lines().filter_map(|it| it.split_once(' ')).filter(|it| !it.1.ends_with("/HEAD"));
        found.extend(names.map(|(name, _)| Named { name: name.to_owned(), kind }));
    }
    Ok(found)
}

/// The commit a name or an id stands for. `None` if there is none, and for anything Git would take as an option.
pub async fn resolve(folder: &Path, name: &str) -> Result<Option<String>> {
    if name.is_empty() || name.starts_with('-') {
        return Ok(None);
    }
    let asked = format!("{name}^{{commit}}");
    let found = run(folder, ["rev-parse", "--verify", "--quiet", "--end-of-options", &asked]).await?;
    let id = String::from_utf8_lossy(&found.stdout).trim().to_owned();
    Ok(found.status.success().then_some(id).filter(|it| !it.is_empty()))
}

/// All files of a commit, from the top of the repository, with `/`. At most `limit`, and whether there were more.
pub async fn files_at(folder: &Path, commit: &str, limit: usize) -> Result<(Vec<String>, bool)> {
    let listed = run(folder, ["ls-tree", "-r", "-z", "--name-only", "--full-tree", commit]).await?;
    let mut paths: Vec<String> = String::from_utf8_lossy(&listed.stdout)
        .split('\0')
        .filter(|it| !it.is_empty())
        .map(str::to_owned)
        .collect();
    done(listed)?;
    let cut = paths.len() > limit;
    paths.truncate(limit);
    Ok((paths, cut))
}

/// What a file holds in a commit. `None` if it has no such file.
pub async fn file_at(folder: &Path, commit: &str, path: &str) -> Result<Option<Vec<u8>>> {
    let Some(entry) = Entry::of(folder, commit, path).await? else { return Ok(None) };
    // A folder or a submodule holds no bytes of its own.
    if !entry.is_file() {
        return Ok(None);
    }
    Ok(Some(entry.content(folder).await?))
}
