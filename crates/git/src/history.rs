//! The commits that led to what a folder has checked out.

use std::path::Path;

use anyhow::Result;

use crate::{done, run};

/// One commit as a list shows it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Logged {
    pub id: String,
    pub title: String,
    pub author: String,
    /// When it was made, in seconds since 1970.
    pub time: i64,
}

/// At most `limit` commits behind the checked-out one, the newest first, after leaving out the first `skip`. Empty
/// while nothing is committed.
pub async fn history(folder: &Path, skip: usize, limit: usize) -> Result<Vec<Logged>> {
    if !run(folder, ["rev-parse", "--verify", "--quiet", "HEAD"]).await?.status.success() {
        return Ok(Vec::new());
    }
    let (skip, limit) = (format!("--skip={skip}"), format!("--max-count={limit}"));
    // A title may hold any character but NUL, so it comes last and NUL ends each commit.
    let log =
        run(folder, ["log", "-z", "--format=%H%x1f%an%x1f%at%x1f%s", &skip, &limit, "HEAD", "--"]).await?;
    let found = String::from_utf8_lossy(&log.stdout).split('\0').filter_map(logged).collect();
    done(log)?;
    Ok(found)
}

fn logged(entry: &str) -> Option<Logged> {
    let mut parts = entry.splitn(4, '\x1f');
    let id = parts.next().filter(|it| !it.is_empty())?.to_owned();
    let author = parts.next()?.to_owned();
    let time = parts.next()?.parse().ok()?;
    let title = parts.next()?.to_owned();
    Some(Logged { id, title, author, time })
}
