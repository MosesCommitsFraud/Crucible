//! Build directories of this repository's worktrees: how large they are, and deleting them.
//!
//! A directory is only deleted if Cargo made it (its cache tag and fingerprint file are there), it is
//! a real directory inside its worktree, Git tracks nothing in it and no build holds its lock.

use std::fs::{self, File, TryLockError};
use std::path::{Path, PathBuf};

use anyhow::{Result, bail};

use crate::{output, root};

const CACHE_TAG: &str = "Signature: 8a477f597d28d172789f06886806bc55";

pub fn run(delete: bool) -> Result<()> {
    let list = output(&root(), "git", &["worktree", "list", "--porcelain"])?;
    let mut total = 0;
    let mut failed = 0;
    for worktree in worktrees(&list) {
        let target = worktree.join("target");
        if fs::symlink_metadata(&target).is_err() {
            continue;
        }
        let bytes = size(&target);
        if !delete {
            total += bytes;
            println!("{:>10}  {}", human(bytes), target.display());
            continue;
        }
        match check(&worktree, &target).and_then(|()| Ok(fs::remove_dir_all(&target)?)) {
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

/// Fails with the reason why `target` must not be deleted.
fn check(worktree: &Path, target: &Path) -> Result<()> {
    if !fs::symlink_metadata(target)?.is_dir() {
        bail!("not a plain directory");
    }
    if target.canonicalize()?.parent() != Some(worktree.canonicalize()?.as_path()) {
        bail!("outside its worktree");
    }
    let tag = fs::read_to_string(target.join("CACHEDIR.TAG")).unwrap_or_default();
    if !tag.starts_with(CACHE_TAG) || !target.join(".rustc_info.json").is_file() {
        bail!("not made by Cargo");
    }
    if !output(worktree, "git", &["ls-files", "--", "target"])?.trim().is_empty() {
        bail!("contains tracked files");
    }
    for entry in fs::read_dir(target)? {
        let lock = entry?.path().join(".cargo-lock");
        if !lock.is_file() {
            continue;
        }
        match File::open(&lock)?.try_lock() {
            Ok(()) => {}
            Err(TryLockError::WouldBlock) => bail!("a build is running"),
            Err(TryLockError::Error(error)) => return Err(error.into()),
        }
    }
    Ok(())
}

/// Bytes below `path`, without following links.
fn size(path: &Path) -> u64 {
    let Ok(entries) = fs::read_dir(path) else { return 0 };
    entries
        .flatten()
        .map(|entry| match entry.file_type() {
            Ok(kind) if kind.is_dir() => size(&entry.path()),
            Ok(kind) if kind.is_file() => entry.metadata().map_or(0, |meta| meta.len()),
            _ => 0,
        })
        .sum()
}

fn human(bytes: u64) -> String {
    const GB: f64 = 1e9;
    const MB: f64 = 1e6;
    let bytes = bytes as f64;
    if bytes >= GB { format!("{:.1} GB", bytes / GB) } else { format!("{:.1} MB", bytes / MB) }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn repo(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("crucible-platz-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("target/debug")).unwrap();
        output(&dir, "git", &["init", "--quiet"]).unwrap();
        dir
    }

    fn cargo_made(dir: &Path) {
        fs::write(dir.join("target/CACHEDIR.TAG"), format!("{CACHE_TAG}\n")).unwrap();
        fs::write(dir.join("target/.rustc_info.json"), "{}").unwrap();
    }

    #[test]
    fn a_folder_merely_named_target_is_kept() {
        let dir = repo("name");
        fs::write(dir.join("target/notes.txt"), "mine").unwrap();
        assert!(check(&dir, &dir.join("target")).unwrap_err().to_string().contains("not made by Cargo"));
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn tracked_files_and_running_builds_protect_the_folder() {
        let dir = repo("tracked");
        cargo_made(&dir);
        let target = dir.join("target");
        check(&dir, &target).unwrap();

        let lock = File::create(target.join("debug/.cargo-lock")).unwrap();
        lock.lock().unwrap();
        assert!(check(&dir, &target).unwrap_err().to_string().contains("a build is running"));
        drop(lock);

        fs::write(target.join("kept.txt"), "mine").unwrap();
        output(&dir, "git", &["add", "--force", "target/kept.txt"]).unwrap();
        assert!(check(&dir, &target).unwrap_err().to_string().contains("tracked"));
        fs::remove_dir_all(dir).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn a_linked_folder_is_kept() {
        let dir = repo("link");
        cargo_made(&dir);
        fs::rename(dir.join("target"), dir.join("real")).unwrap();
        std::os::unix::fs::symlink(dir.join("real"), dir.join("target")).unwrap();
        assert!(check(&dir, &dir.join("target")).is_err());
        fs::remove_dir_all(dir).unwrap();
    }
}
