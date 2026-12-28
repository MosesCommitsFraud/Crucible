//! Build folders and installed packages: finding them, how large they are, and deleting them.
//!
//! Finding one does not mean that it may be deleted. That needs [`check`]: Cargo or a package manager made it, it
//! is a real folder within the one it belongs to, all of it is on the same drive, Git tracks nothing in it and no
//! build holds its lock. The name alone never counts.

use std::collections::HashSet;
use std::fs::{self, File, Metadata, TryLockError};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::SystemTime;

use anyhow::{Context, Result, ensure};

const CACHE_TAG: &str = "Signature: 8a477f597d28d172789f06886806bc55";

/// Cargo holds it while it builds into the folder of a profile.
const LOCK: &str = ".cargo-lock";

/// What a package manager leaves in `node_modules` once it is done, and the files that let it install the same
/// again.
const INSTALLERS: [(&str, &[&str]); 4] = [
    (".package-lock.json", &["package-lock.json", "npm-shrinkwrap.json"]),
    (".modules.yaml", &["pnpm-lock.yaml"]),
    (".yarn-integrity", &["yarn.lock"]),
    (".yarn-state.yml", &["yarn.lock"]),
];

/// What a folder takes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Size {
    pub bytes: u64,
    /// When something in it was last written.
    pub used: Option<SystemTime>,
    /// Another drive is mounted in it, which is not counted.
    pub mounts: bool,
}

/// Every folder at or below `root` that Cargo made for its builds or a package manager for what it installed. Links
/// and other drives are not followed.
pub fn build_folders(root: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    let mut left = vec![root.to_owned()];
    let drive = fs::symlink_metadata(root).ok().and_then(|it| drive(&it));
    while let Some(folder) = left.pop() {
        if made_by_cargo(&folder) || installed(&folder).is_some() {
            found.push(folder);
            continue;
        }
        for entry in fs::read_dir(&folder).into_iter().flatten().flatten() {
            // Neither holds a build folder of the project, and both can be very large.
            let skipped = entry.file_name() == ".git"
                || entry.file_name() == "node_modules" && installed(&entry.path()).is_none();
            let Some(meta) = (!skipped).then(|| entry.metadata().ok()).flatten() else { continue };
            if meta.is_dir() && self::drive(&meta) == drive {
                left.push(entry.path());
            }
        }
    }
    found.sort();
    found
}

/// What lies in a build folder of Cargo and can go without the rest: the folder of a profile such as `debug`, and
/// whole build folders that somebody put in there.
pub fn parts(target: &Path) -> Vec<PathBuf> {
    /// `target/some/other/debug`
    const DEEPEST: usize = 3;
    let mut found = Vec::new();
    let mut left = if made_by_cargo(target) { vec![(target.to_owned(), 1)] } else { Vec::new() };
    while let Some((folder, depth)) = left.pop() {
        for it in folders(&folder).unwrap_or_default() {
            if made_by_cargo(&it) || it.join(LOCK).is_file() {
                found.push(it);
            } else if depth < DEEPEST && it.file_name().is_some_and(|it| it != "doc") {
                left.push((it, depth + 1));
            }
        }
    }
    found.sort();
    found
}

/// Whether Cargo made it for one of its profiles, in a build folder.
fn is_profile(folder: &Path) -> bool {
    folder.join(LOCK).is_file() && folder.ancestors().skip(1).take(3).any(made_by_cargo)
}

/// Measures without following links. What cannot be read counts as nothing.
pub fn size(folder: &Path) -> Size {
    size_without(folder, &[])
}

/// What these folders within it take does not count.
pub fn size_without(folder: &Path, others: &[PathBuf]) -> Size {
    let mut size = Size::default();
    let Ok(meta) = fs::symlink_metadata(folder) else { return size };
    if !meta.is_dir() {
        return size;
    }
    let drive = drive(&meta);
    let mut linked = HashSet::new();
    let mut left = vec![folder.to_owned()];
    while let Some(folder) = left.pop() {
        for entry in fs::read_dir(&folder).into_iter().flatten().flatten() {
            let Ok(meta) = entry.metadata() else { continue };
            if meta.is_dir() {
                if self::drive(&meta) == drive {
                    left.extend(Some(entry.path()).filter(|it| !others.contains(it)));
                } else {
                    size.mounts = true;
                }
            } else if meta.is_file() {
                // Cargo links the same file into several places.
                if several(&meta).is_none_or(|it| linked.insert(it)) {
                    size.bytes += taken(&meta);
                }
                size.used = size.used.max(meta.modified().ok());
            }
        }
    }
    size
}

/// How many bytes are free on the drive that `folder` is on.
pub fn free(folder: &Path) -> Option<u64> {
    fs4::available_space(folder).ok()
}

/// How many bytes the drive that `folder` is on holds.
pub fn total(folder: &Path) -> Option<u64> {
    fs4::total_space(folder).ok()
}

/// Why a build folder stays, as far as a user can do something about it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum Refusal {
    #[error("a build is running")]
    Building,
    #[error("another drive is mounted in it")]
    Mounted,
    #[error("contains tracked files")]
    Tracked,
    #[error("its packages were changed")]
    Changed,
}

/// Fails with the reason why `target` must not be deleted. `owner` is the project or worktree it belongs to.
pub fn check(owner: &Path, target: &Path) -> Result<()> {
    locked(owner, target).map(drop)
}

/// Deletes a build folder if every check passes right before that.
pub fn delete(owner: &Path, target: &Path) -> Result<()> {
    let locks = locked(owner, target)?;
    ensure!(!size(target).mounts, Refusal::Mounted);
    // Windows deletes no file that is open.
    let _locks = (!cfg!(windows)).then_some(locks);
    fs::remove_dir_all(target).with_context(|| format!("could not delete all of {}", target.display()))
}

/// The locks of all its builds. While they are held, no build starts.
fn locked(owner: &Path, target: &Path) -> Result<Vec<File>> {
    ensure!(fs::symlink_metadata(target)?.is_dir(), "not a plain directory");
    let inside = target.strip_prefix(owner).ok().filter(|it| it.components().next().is_some());
    let inside = inside.context("outside its worktree")?;
    // A link anywhere on the way there would lead elsewhere.
    ensure!(target.canonicalize()? == owner.canonicalize()?.join(inside), "outside its worktree");
    let profile = is_profile(target);
    ensure!(
        profile || made_by_cargo(target) || installed(target).is_some(),
        "not made by Cargo or a package manager"
    );
    ensure!(!tracked(owner, inside)?, Refusal::Tracked);
    let mut places = vec![target.to_owned()];
    if !profile {
        places.extend(folders(target)?);
        // With `--target`, there is one more folder in between.
        for place in places.split_off(1) {
            places.extend(folders(&place)?);
            places.push(place);
        }
        for part in parts(target) {
            places.extend(folders(&part)?);
            places.push(part);
        }
        places.sort();
        places.dedup();
    }
    let mut locks = Vec::new();
    for lock in places.iter().map(|it| it.join(LOCK)).filter(|it| it.is_file()) {
        let lock = File::open(lock)?;
        match lock.try_lock() {
            Ok(()) => locks.push(lock),
            Err(TryLockError::WouldBlock) => return Err(Refusal::Building.into()),
            Err(TryLockError::Error(error)) => return Err(error.into()),
        }
    }
    Ok(locks)
}

fn folders(folder: &Path) -> Result<Vec<PathBuf>> {
    let mut folders = Vec::new();
    for entry in fs::read_dir(folder)? {
        let entry = entry?;
        if entry.file_type()?.is_dir() {
            folders.push(entry.path());
        }
    }
    Ok(folders)
}

pub fn made_by_cargo(folder: &Path) -> bool {
    folder.join(".rustc_info.json").is_file()
        && fs::read_to_string(folder.join("CACHEDIR.TAG")).is_ok_and(|it| it.starts_with(CACHE_TAG))
}

/// When a package manager last finished its work in this folder, if it can install the same again.
fn installed(folder: &Path) -> Option<SystemTime> {
    let parent = folder.parent().filter(|_| folder.file_name().is_some_and(|it| it == "node_modules"))?;
    let (mark, _) = INSTALLERS.iter().find(|(mark, locks)| {
        folder.join(mark).is_file() && locks.iter().any(|it| parent.join(it).is_file())
    })?;
    parent.join("package.json").is_file().then(|| fs::metadata(folder.join(mark)).ok()?.modified().ok())?
}

/// Whether somebody may have changed the packages in this folder since they were installed, so that installing them
/// again would not bring back the same. A build folder of Cargo never counts as changed.
pub fn changed(folder: &Path) -> bool {
    if made_by_cargo(folder) {
        return false;
    }
    let Some(installed) = installed(folder) else { return true };
    let mut left = vec![folder.to_owned()];
    while let Some(place) = left.pop() {
        let Ok(entries) = fs::read_dir(&place) else { return true };
        for entry in entries {
            let Ok((entry, meta)) = entry.and_then(|it| it.metadata().map(|meta| (it, meta))) else {
                return true;
            };
            if meta.is_dir() {
                // Tools keep their caches in hidden folders at the top. pnpm has the packages in one.
                let name = entry.file_name();
                let hidden = place == folder && name.to_string_lossy().starts_with('.');
                if !hidden || name == ".pnpm" {
                    left.push(entry.path());
                }
            } else if meta.is_file() && meta.modified().map_or(true, |it| it > installed) {
                return true;
            }
        }
    }
    false
}

/// Outside of a repository nothing is.
fn tracked(owner: &Path, inside: &Path) -> Result<bool> {
    let git = |arguments: &[&str]| {
        let mut command = Command::new("git");
        command.arg("-C").arg(owner).args(arguments);
        for variable in ["GIT_DIR", "GIT_WORK_TREE", "GIT_INDEX_FILE", "GIT_PREFIX", "GIT_COMMON_DIR"] {
            command.env_remove(variable);
        }
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            command.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
        }
        command.stdin(Stdio::null());
        command
    };
    let known = git(&["rev-parse", "--is-inside-work-tree"]).output().context("could not run git")?;
    if !known.status.success() {
        ensure!(!owner.join(".git").exists(), "Git cannot read its repository");
        return Ok(false);
    }
    let files = git(&["--literal-pathspecs", "ls-files", "--"]).arg(inside).output()?;
    ensure!(files.status.success(), "Git cannot say what it tracks in there");
    Ok(!files.stdout.is_empty())
}

#[cfg(unix)]
fn drive(meta: &Metadata) -> Option<u64> {
    Some(std::os::unix::fs::MetadataExt::dev(meta))
}

/// Windows shows a mounted drive as a link, which is never followed.
#[cfg(not(unix))]
fn drive(_: &Metadata) -> Option<u64> {
    None
}

/// Which file it is, if it has several names.
#[cfg(unix)]
fn several(meta: &Metadata) -> Option<u64> {
    use std::os::unix::fs::MetadataExt;
    (meta.nlink() > 1).then(|| meta.ino())
}

#[cfg(not(unix))]
fn several(_: &Metadata) -> Option<u64> {
    None
}

#[cfg(unix)]
fn taken(meta: &Metadata) -> u64 {
    std::os::unix::fs::MetadataExt::blocks(meta) * 512
}

#[cfg(not(unix))]
fn taken(meta: &Metadata) -> u64 {
    meta.len()
}

#[cfg(test)]
mod tests;
