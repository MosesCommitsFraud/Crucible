//! The branch of a pull request, brought here to be worked on.

use std::path::Path;

use crucible_forge::Forge;
use crucible_proto::{Failure, Reason};

use super::detail;
use crate::storage::refused;

/// Says what the branch is called here. One of another repository gets a name of its own, as it may be called like
/// one that is here already.
pub async fn take(folder: &Path, number: u64, switch: bool) -> Result<String, Failure> {
    let detail = detail(folder, number).await?;
    let branch = detail.pull.map(|it| it.branch).filter(|it| !it.is_empty()).ok_or(Reason::Unknown)?;
    // One of another repository may be called like one that is here, so it must be known.
    let foreign = detail.merge.ok_or(Reason::Unknown)?.foreign;
    let (from, own) = if foreign {
        let from = match Forge::of(folder).await {
            Some(it) => it.pull_ref(number).ok_or(Reason::Unknown)?,
            None => format!("refs/pull/{number}/head"),
        };
        (from, format!("pull/{number}"))
    } else {
        (format!("refs/heads/{branch}"), branch)
    };
    crucible_git::take_branch(folder, &from, &own).await.map_err(refused)?;
    if switch {
        crucible_git::switch(folder, &own, false).await.map_err(refused)?;
    }
    Ok(own)
}
