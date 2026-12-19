//! Build directories of this repository's worktrees: how large they are, and deleting them.

use std::path::PathBuf;

use anyhow::{Result, bail};

use crate::{output, root};

pub fn run(delete: bool) -> Result<()> {
    let list = output(&root(), "git", &["worktree", "list", "--porcelain"])?;
    let mut total = 0;
    let mut failed = 0;
    for worktree in worktrees(&list) {
        let target = worktree.join("target");
        if std::fs::symlink_metadata(&target).is_err() {
            continue;
        }
        let bytes = crucible_disk::size(&target).bytes;
        if !delete {
            total += bytes;
            println!("{:>10}  {}", human(bytes), target.display());
            continue;
        }
        match crucible_disk::delete(&worktree, &target) {
            Ok(()) => {
                total += bytes;
                println!("{:>10}  deleted  {}", human(bytes), target.display());
            }
            Err(error) => {
                failed += 1;
                println!("{:>10}  kept     {}: {error:#}", human(bytes), target.display());
            }
        }
    }
    println!("{:>10}  {}", human(total), if delete { "freed" } else { "total" });
    if failed > 0 {
        bail!("{failed} build directories were kept");
    }
    Ok(())
}

fn worktrees(porcelain: &str) -> Vec<PathBuf> {
    porcelain.lines().filter_map(|line| line.strip_prefix("worktree ")).map(PathBuf::from).collect()
}

fn human(bytes: u64) -> String {
    const GB: f64 = 1e9;
    const MB: f64 = 1e6;
    let bytes = bytes as f64;
    if bytes >= GB { format!("{:.1} GB", bytes / GB) } else { format!("{:.1} MB", bytes / MB) }
}
