//! The commits of a folder's branch, the newest first.

use std::path::Path;

use anyhow::Result;

use crate::{done, run};

/// What [`listed`] reads.
pub(crate) const FORMAT: &str = "--format=%H%x1f%s%x1f%an%x1f%at%x1f%D%x1f%P%x1e";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Logged {
    pub id: String,
    pub title: String,
    pub author: String,
    /// Seconds since 1970, as the author dated it.
    pub at: u64,
    /// The branches and tags that point at it, as Git names them.
    pub refs: Vec<String>,
    /// Which of these are tags.
    pub tags: Vec<String>,
    /// The commits it follows on, the first one first. A merge has more than one.
    pub parents: Vec<String>,
}

/// At most `most` commits of what is checked out, the newest first, or of those that changed one file, under
/// all of its names. A repository without commits has none.
pub async fn history(folder: &Path, most: usize, file: Option<&str>) -> Result<Vec<Logged>> {
    let none = run(folder, ["rev-parse", "--verify", "--quiet", "HEAD"]).await?;
    if !none.status.success() {
        return Ok(Vec::new());
    }
    let most = format!("--max-count={most}");
    let mut arguments = vec!["log", "--no-show-signature", FORMAT, &most];
    if file.is_some() {
        arguments.push("--follow");
    }
    arguments.extend(["HEAD", "--"]);
    arguments.extend(file);
    let log = run(folder, arguments).await?;
    let found = listed(&log.stdout);
    done(log)?;
    Ok(found)
}

pub(crate) fn listed(log: &[u8]) -> Vec<Logged> {
    String::from_utf8_lossy(log).split('\x1e').filter_map(logged).collect()
}

fn logged(entry: &str) -> Option<Logged> {
    let mut fields = entry.trim_start().splitn(6, '\x1f');
    let (id, title, author) = (fields.next()?, fields.next()?, fields.next()?);
    let at = fields.next()?.trim().parse().ok()?;
    let names = fields.next().unwrap_or_default().split(", ").map(str::trim);
    let tags = names.clone().filter_map(|it| it.strip_prefix("tag: ")).map(str::to_owned).collect();
    let refs = names
        .map(|it| it.trim_start_matches("HEAD -> ").trim_start_matches("tag: "))
        .filter(|it| !it.is_empty() && *it != "HEAD")
        .map(str::to_owned)
        .collect();
    let parents = fields.next().unwrap_or_default().split_whitespace().map(str::to_owned).collect();
    let (id, title, author) = (id.to_owned(), title.to_owned(), author.to_owned());
    Some(Logged { id, title, author, at, refs, tags, parents })
}
