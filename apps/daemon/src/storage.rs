//! Build folders in the projects and worktrees: how much they take, and deleting one that the user chose.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::UNIX_EPOCH;

use anyhow::{Context, Result};
use crucible_core::State;
use crucible_proto::{BuildFolder, ProjectId, ThreadId, Time};
use tokio::sync::Mutex;

/// A project's folder or a worktree.
#[derive(Clone, Debug, Default)]
pub struct Owner {
    pub project: Option<ProjectId>,
    /// Who works in exactly this folder.
    pub threads: Vec<ThreadId>,
    /// A turn is running in it, below it or above it.
    pub busy: bool,
}

/// Every place where a build folder may belong to, as of now.
pub struct Owners {
    folders: BTreeMap<PathBuf, Owner>,
    /// Where the worktrees are. Some may be left over from threads that are gone.
    worktrees: PathBuf,
    /// Held while a worktree is made or removed.
    pub placing: Arc<Mutex<()>>,
    /// What the next turns of the threads wait for.
    pub keeping: BTreeMap<ThreadId, Arc<Mutex<()>>>,
}

impl Owners {
    pub fn new(
        state: &State,
        worktrees: &Path,
        placing: Arc<Mutex<()>>,
        mut keeping: impl FnMut(ThreadId) -> Arc<Mutex<()>>,
    ) -> Self {
        let mut folders: BTreeMap<PathBuf, Owner> = BTreeMap::new();
        for project in state.projects.values() {
            folders.entry(PathBuf::from(&project.root)).or_default().project = Some(project.id);
        }
        // A thread without a project may work anywhere, also in the home folder, which is not searched.
        for thread in state.threads.values().filter(|it| it.project.is_some()) {
            let owner = folders.entry(PathBuf::from(&thread.workdir)).or_default();
            owner.project = owner.project.or(thread.project);
            owner.threads.push(thread.id);
        }
        let working = state.threads.values().filter(|it| state.active_turn(it.id).is_some());
        for used in working.map(|it| Path::new(&it.workdir)) {
            for (folder, owner) in &mut folders {
                owner.busy |= used.starts_with(folder) || folder.starts_with(used);
            }
        }
        let keeping =
            folders.values().flat_map(|it| it.threads.clone()).map(|it| (it, keeping(it))).collect();
        Self { folders, worktrees: worktrees.to_owned(), placing, keeping }
    }

    /// The innermost one that `folder` is in.
    pub fn of(&self, folder: &Path) -> Option<(&Path, &Owner)> {
        let within = self.folders.iter().filter(|(it, _)| folder.starts_with(it) && folder != it.as_path());
        within.max_by_key(|(it, _)| it.components().count()).map(|(it, owner)| (it.as_path(), owner))
    }

    fn with_leftovers(mut self) -> Self {
        for entry in std::fs::read_dir(&self.worktrees).into_iter().flatten().flatten() {
            if entry.file_type().is_ok_and(|it| it.is_dir()) {
                self.folders.entry(entry.path()).or_default();
            }
        }
        self
    }

    /// Searches and measures, which can take minutes. The largest comes first.
    pub fn measure(self) -> Vec<BuildFolder> {
        let owners = self.with_leftovers();
        let found =
            owners.folders.keys().filter(|it| it.is_dir()).flat_map(|it| crucible_disk::build_folders(it));
        // A worktree may be inside its project.
        let mut found: Vec<PathBuf> = found.collect();
        found.sort();
        found.dedup();
        let measured = found.into_iter().filter_map(|path| {
            let (owner, about) = owners.of(&path)?;
            let size = crucible_disk::size(&path);
            let since = |it: std::time::SystemTime| it.duration_since(UNIX_EPOCH).ok();
            Some(BuildFolder {
                kept: kept(owner, about, &path, size.mounts),
                owner: owner.to_string_lossy().into_owned(),
                path: path.to_string_lossy().into_owned(),
                project: about.project,
                threads: about.threads.clone(),
                bytes: size.bytes,
                used: size.used.and_then(since).map(|it| it.as_millis() as Time),
            })
        });
        let mut folders: Vec<BuildFolder> = measured.collect();
        folders.sort_by_key(|it| std::cmp::Reverse(it.bytes));
        folders
    }

    /// Deletes one and says how much it took. The caller makes sure that nobody starts to work there.
    pub fn clean(self, path: &Path) -> Result<u64> {
        let owners = self.with_leftovers();
        let (owner, about) = owners.of(path).context("this folder belongs to no project")?;
        anyhow::ensure!(!about.busy, WORKING);
        let bytes = crucible_disk::size(path).bytes;
        crucible_disk::delete(owner, path)?;
        Ok(bytes)
    }
}

const WORKING: &str = "an agent is working there";

/// Why it cannot be deleted.
fn kept(owner: &Path, about: &Owner, path: &Path, mounts: bool) -> Option<String> {
    if about.busy {
        return Some(WORKING.into());
    }
    if mounts {
        return Some("another drive is mounted in it".into());
    }
    crucible_disk::check(owner, path).err().map(|error| format!("{error:#}"))
}
