//! What happened to the branch in a folder, step by step, and the way back to before one of them.

use std::path::Path;

use anyhow::{Result, ensure};

use crate::outgoing::branch;
use crate::{Refusal, done, run};

/// A step of the branch: the commit it left the branch at, and what Git says it was.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Step {
    /// The commit the branch was at before it.
    pub before: String,
    /// Such as `commit: Fix the logger` or `pull: Fast-forward`.
    pub what: String,
    /// Seconds since 1970.
    pub at: u64,
}

/// The newest `most` steps of the branch that is checked out, those that can be undone. A step is undone by
/// going back to [`Step::before`].
pub async fn steps(folder: &Path, most: usize) -> Result<Vec<Step>> {
    let Some(branch) = branch(folder).await? else { return Ok(Vec::new()) };
    // One more, for the state before the oldest.
    let count = format!("--max-count={}", most + 1);
    let format = "--format=%H%x1f%gs%x1f%ct%x1e";
    let log = run(folder, ["reflog", "show", "--no-show-signature", format, &count, &branch, "--"]).await?;
    let text = String::from_utf8_lossy(&log.stdout).into_owned();
    // A branch without steps yet has no log.
    if !log.status.success() {
        return Ok(Vec::new());
    }
    let entries: Vec<(String, String, u64)> = text
        .split('\x1e')
        .filter_map(|entry| {
            let mut fields = entry.trim_start().splitn(3, '\x1f');
            let (id, what) = (fields.next()?, fields.next()?);
            let at = fields.next()?.trim().parse().ok()?;
            Some((id.to_owned(), what.to_owned(), at))
        })
        .collect();
    let steps =
        entries.windows(2).map(|it| Step { before: it[1].0.clone(), what: it[0].1.clone(), at: it[0].2 });
    Ok(steps.collect())
}

/// Moves the branch back to `to`. Changes that are not committed stay, and Git refuses if one of them is in a
/// file that would change. Going back is itself a step that can be undone.
pub async fn go_back(folder: &Path, to: &str) -> Result<()> {
    ensure!(!to.is_empty() && to.bytes().all(|it| it.is_ascii_hexdigit()), "this is not a commit");
    ensure!(branch(folder).await?.is_some(), Refusal::NoBranch);
    done(run(folder, ["reset", "--keep", "--quiet", to]).await?)
}
