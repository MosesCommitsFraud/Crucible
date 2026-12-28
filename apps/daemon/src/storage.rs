//! Build folders and packages in the projects and worktrees: how much they take, and deleting one that the user chose.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use anyhow::{Context, Result};
use crucible_client::Profile;
use crucible_core::State;
use crucible_proto::{
    BuildFolder, BuildPart, Clearing, Failure, FailureKind, Measured, OwnData, ProjectId, Reason, ThreadId,
    Tidied, Time, Worktree,
};
use tokio::sync::Mutex;

use crate::builds::Builders;

/// How many folders that Crucible tidied up on its own can be looked up.
const REMEMBERED: usize = 20;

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
    /// Where the worktrees are, the daemon's own folder first. Some may be left over from threads that are gone.
    places: Vec<PathBuf>,
    roots: BTreeSet<PathBuf>,
    /// Worktrees whose threads have all been done for a while.
    pub unused: BTreeSet<PathBuf>,
    /// Those in which nobody works now, with what the user wants of them.
    pub resting: BTreeMap<PathBuf, Rest>,
    /// Held while a worktree is made or removed.
    pub placing: Arc<Mutex<()>>,
    /// What the next turns of the threads wait for.
    pub keeping: BTreeMap<ThreadId, Arc<Mutex<()>>>,
    /// Every thread, with its folder and whether a turn is running in it.
    workers: BTreeMap<ThreadId, (String, bool)>,
    /// Where the commands of the threads are, if there are any.
    pub database: Option<PathBuf>,
}

/// A worktree that could go.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rest {
    pub used: Time,
    pub rules: Clearing,
    /// It has rested long enough.
    pub due: bool,
}

impl Owners {
    pub fn new(
        state: &State,
        places: Vec<PathBuf>,
        placing: Arc<Mutex<()>>,
        now: Time,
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
        let workers = state.threads.values();
        let workers =
            workers.map(|it| (it.id, (it.workdir.clone(), state.active_turn(it.id).is_some()))).collect();
        let working = state.threads.values().filter(|it| state.active_turn(it.id).is_some());
        for used in working.map(|it| Path::new(&it.workdir)) {
            for (folder, owner) in &mut folders {
                owner.busy |= used.starts_with(folder) || folder.starts_with(used);
            }
        }
        let unused = state.unused_worktrees(now).into_iter().map(PathBuf::from);
        let within = |it: &Path| it.parent().is_some_and(|it| places.iter().any(|place| place == it));
        let unused = unused.filter(|it| within(it)).collect();
        let resting = state.resting_worktrees(now).into_iter().filter(|it| within(Path::new(it.folder)));
        let resting = resting
            .map(|it| (PathBuf::from(it.folder), Rest { used: it.used, rules: it.rules, due: it.due }))
            .collect();
        let roots = state.projects.values().map(|it| PathBuf::from(&it.root)).collect();
        let keeping =
            folders.values().flat_map(|it| it.threads.clone()).map(|it| (it, keeping(it))).collect();
        Self { folders, places, roots, placing, keeping, unused, resting, workers, database: None }
    }

    /// Who had Cargo build where. If that cannot be read, nobody is known.
    fn builders(&self) -> Builders {
        let Some(database) = &self.database else { return Builders::default() };
        let commands = crucible_store::cargo_commands(database).unwrap_or_else(|error| {
            log::warn!("the commands of the threads cannot be read: {error}");
            Vec::new()
        });
        Builders::new(commands, |it| self.workers.get(&it).map(|it| it.0.as_str()))
    }

    /// Whether somebody may work with this part of a build folder. If it is a build folder of its own, only those matter
    /// who built into it, or if nobody is known, whether something was written there lately.
    fn is_part_busy(
        &self,
        owner: &Owner,
        part: &Path,
        threads: &[ThreadId],
        used: Option<SystemTime>,
    ) -> bool {
        const LATELY: Duration = Duration::from_secs(24 * 60 * 60);
        let within = || part.ancestors().skip(1).any(crucible_disk::made_by_cargo);
        if !owner.busy || !crucible_disk::made_by_cargo(part) || !within() {
            return owner.busy;
        }
        if threads.is_empty() {
            return used.is_some_and(|it| it.elapsed().is_ok_and(|it| it < LATELY));
        }
        threads.iter().any(|it| self.workers.get(it).is_some_and(|it| it.1))
    }

    pub fn threads(&self, folder: &Path) -> &[ThreadId] {
        self.folders.get(folder).map_or(&[], |it| &it.threads)
    }

    /// The innermost one that `folder` is in.
    pub fn of(&self, folder: &Path) -> Option<(&Path, &Owner)> {
        let within = self.folders.iter().filter(|(it, _)| folder.starts_with(it) && folder != it.as_path());
        within.max_by_key(|(it, _)| it.components().count()).map(|(it, owner)| (it.as_path(), owner))
    }

    fn with_leftovers(mut self) -> Self {
        for place in self.places.clone() {
            for entry in std::fs::read_dir(&place).into_iter().flatten().flatten() {
                if entry.file_type().is_ok_and(|it| it.is_dir()) && self.may_be_ours(&entry.path()) {
                    self.folders.entry(entry.path()).or_default();
                }
            }
        }
        self
    }

    /// Whether what is in one of the places can be a worktree of Crucible's. A folder that the user chose for them may
    /// have others in it.
    fn may_be_ours(&self, folder: &Path) -> bool {
        if folder.parent() == self.places.first().map(PathBuf::as_path) {
            return true;
        }
        let Some(own) = crucible_git::own_folder(folder) else { return false };
        // Git writes down where the repository really is, but the user may have opened it through a link.
        let real = own.canonicalize().ok();
        let is_real = |root: &Path| {
            real.as_ref().is_some_and(|own| root.canonicalize().is_ok_and(|root| own.starts_with(root)))
        };
        self.roots.iter().any(|root| own.starts_with(root) || is_real(root))
    }

    /// Whether it is where worktrees are, and no project.
    fn is_worktree(&self, folder: &Path) -> bool {
        folder.parent().is_some_and(|it| self.places.iter().any(|place| place == it))
            && !self.roots.contains(folder)
    }

    /// Searches and measures, which can take minutes. The largest comes first.
    pub fn measure(self) -> Measured {
        let owners = self.with_leftovers();
        let found =
            owners.folders.keys().filter(|it| it.is_dir()).flat_map(|it| crucible_disk::build_folders(it));
        // A worktree may be inside its project.
        let mut found: Vec<PathBuf> = found.collect();
        found.sort();
        found.dedup();
        let since = |it: Option<SystemTime>| Some(it?.duration_since(UNIX_EPOCH).ok()?.as_millis() as Time);
        let builders = owners.builders();
        let measured = found.iter().filter_map(|path| {
            let (owner, about) = owners.of(path)?;
            let mut inside = crucible_disk::parts(path);
            // One alone is as good as the whole.
            if inside.len() < 2 {
                inside.clear();
            }
            let mut size = crucible_disk::size_without(path, &inside);
            let mut parts: Vec<BuildPart> = Vec::new();
            for part in inside {
                let own = crucible_disk::size(&part);
                size.bytes += own.bytes;
                size.used = size.used.max(own.used);
                size.mounts |= own.mounts;
                let threads = builders.of(&part, path, &found);
                let busy = owners.is_part_busy(about, &part, &threads, own.used);
                parts.push(BuildPart {
                    kept: kept(owner, busy, &part, own.mounts),
                    path: part.to_string_lossy().into_owned(),
                    threads,
                    bytes: own.bytes,
                    used: since(own.used),
                });
            }
            parts.sort_by_key(|it| std::cmp::Reverse(it.bytes));
            Some(BuildFolder {
                changed: crucible_disk::changed(path),
                kept: kept(owner, about.busy, path, size.mounts),
                owner: owner.to_string_lossy().into_owned(),
                path: path.to_string_lossy().into_owned(),
                project: about.project,
                threads: about.threads.clone(),
                bytes: size.bytes,
                used: since(size.used),
                parts,
            })
        });
        let mut folders: Vec<BuildFolder> = measured.collect();
        folders.sort_by_key(|it| std::cmp::Reverse(it.bytes));
        let trees = owners.folders.iter().filter(|(it, _)| owners.is_worktree(it) && it.is_dir());
        let mut worktrees: Vec<Worktree> = trees
            .map(|(folder, about)| {
                let rest = crucible_disk::size_without(folder, &found);
                let inside = folders.iter().filter(|it| Path::new(&it.owner) == folder);
                let (bytes, used) = inside.fold((rest.bytes, since(rest.used)), |(bytes, used), it| {
                    (bytes + it.bytes, used.max(it.used))
                });
                let path = folder.to_string_lossy().into_owned();
                Worktree { path, project: about.project, threads: about.threads.clone(), bytes, used }
            })
            .collect();
        worktrees.sort_by_key(|it| std::cmp::Reverse(it.bytes));
        let places = owners.folders.keys().chain(&owners.places);
        let free = places.filter_map(|it| crucible_disk::free(it)).min();
        Measured { folders, worktrees, free, ..Measured::default() }
    }

    /// Whether it is a worktree that no thread knows.
    pub fn is_left_over(&self, folder: &Path) -> bool {
        let known = self.folders.keys().any(|it| it.starts_with(folder));
        let plain = || std::fs::symlink_metadata(folder).is_ok_and(|it| it.is_dir());
        self.is_worktree(folder)
            && folder.file_name().is_some()
            && !known
            && plain()
            && self.may_be_ours(folder)
    }

    /// Deletes one and says how much it took. The caller makes sure that nobody starts to work there.
    /// On its own, Crucible only deletes what is in an unused worktree.
    pub fn clean(self, path: &Path, on_its_own: bool) -> Result<u64> {
        let owners = self.with_leftovers();
        let (owner, about) = owners.of(path).context("this folder belongs to no project")?;
        // Who uses a part only matters while somebody works around it.
        let busy = about.busy && {
            let threads = owners.builders().of(path, path, &[path]);
            owners.is_part_busy(about, path, &threads, crucible_disk::size(path).used)
        };
        if busy {
            return Err(Failure::from(Reason::Working).into());
        }
        anyhow::ensure!(!on_its_own || owners.unused.contains(owner), "its worktree is needed again");
        anyhow::ensure!(!on_its_own || !crucible_disk::changed(path), crucible_disk::Refusal::Changed);
        let bytes = crucible_disk::size(path).bytes;
        crucible_disk::delete(owner, path)?;
        Ok(bytes)
    }
}

/// What the daemon itself keeps.
pub fn own(profile: &Profile) -> OwnData {
    let file = |path: PathBuf| std::fs::metadata(path).map_or(0, |it| it.len());
    let besides = |path: PathBuf, ending: &str| {
        let mut name = path.into_os_string();
        name.push(ending);
        PathBuf::from(name)
    };
    let database = ["", "-wal", "-shm"].map(|it| file(besides(profile.database(), it)));
    OwnData {
        database: database.into_iter().sum(),
        backups: crucible_disk::size(&profile.backups()).bytes,
        attachments: crucible_disk::size(&profile.attachments()).bytes,
        folders: crucible_disk::size(&profile.folders()).bytes,
        logs: file(profile.log()) + file(profile.log().with_extension("old.log")),
    }
}

/// Puts it first. Of one folder, only the latest counts, and old news go.
pub fn remember(tidied: &mut Vec<Tidied>, news: Tidied) {
    tidied.retain(|it| it.path != news.path);
    tidied.insert(0, news);
    tidied.truncate(REMEMBERED);
}

/// What the other crates say, with the reasons that the app knows.
pub fn refused(error: anyhow::Error) -> Failure {
    use crucible_disk::Refusal as Disk;
    use crucible_git::Refusal as Git;
    let disk = error.downcast_ref().map(|it| match it {
        Disk::Building => Reason::Building,
        Disk::Mounted => Reason::Mounted,
        Disk::Tracked => Reason::Tracked,
        Disk::Changed => Reason::Changed,
    });
    let git = error.downcast_ref().map(|it| match it {
        Git::Merging => Reason::Merging,
        Git::CreditsAgent => Reason::CreditsAgent,
        Git::NoServer => Reason::NoServer,
        Git::NoBranch => Reason::NoBranch,
        Git::Moved => Reason::Moved,
        Git::NoFit => Reason::NoFit,
        Git::Taken => Reason::FolderTaken,
        Git::NoFolder => Reason::NoParent,
        Git::Stopped => Reason::Stopped,
        Git::Behind => Reason::Behind,
        Git::Protected => Reason::Protected,
        Git::LargeFile => Reason::LargeFile,
        Git::PrivateEmail => Reason::PrivateEmail,
        Git::NoPermission => Reason::NoPermission,
        Git::NoSignIn => Reason::NoSignIn,
        Git::Diverged => Reason::Diverged,
        Git::NoStart => Reason::NoStart,
    });
    match disk.or(git) {
        Some(reason) => reason.into(),
        None => {
            error.downcast().unwrap_or_else(|error| Failure::new(FailureKind::Conflict, format!("{error:#}")))
        }
    }
}

/// Why it cannot be deleted.
fn kept(owner: &Path, busy: bool, path: &Path, mounts: bool) -> Option<Failure> {
    if busy {
        return Some(Reason::Working.into());
    }
    if mounts {
        return Some(Reason::Mounted.into());
    }
    crucible_disk::check(owner, path).err().map(refused)
}

#[cfg(test)]
mod tests {
    use crucible_core::State;
    use crucible_proto::{Mode, Overview, Project, Terms, Thread, ThreadState};

    use super::*;

    const DAY: Time = 24 * 60 * 60 * 1000;

    #[test]
    fn only_the_latest_of_each_folder_is_remembered() {
        let news = |path: &str, at| Tidied { at, path: path.into(), bytes: 1, kept: None };
        let mut tidied = Vec::new();
        for (path, at) in [("a", 1), ("b", 2), ("a", 3)] {
            remember(&mut tidied, news(path, at));
        }
        assert_eq!(tidied, [news("a", 3), news("b", 2)]);
        (0..30).for_each(|at| remember(&mut tidied, news(&at.to_string(), at)));
        assert_eq!((tidied.len(), tidied[0].at), (REMEMBERED, 29));
    }

    #[test]
    fn on_its_own_only_unused_worktrees_are_cleaned() {
        let dir = tempfile::tempdir().unwrap();
        let (root, worktrees) = (dir.path().join("project"), dir.path().join("worktrees"));
        let tree = worktrees.join("one");
        let built = |folder: &Path| {
            let target = folder.join("target");
            std::fs::create_dir_all(&target).unwrap();
            let tag = "Signature: 8a477f597d28d172789f06886806bc55";
            std::fs::write(target.join("CACHEDIR.TAG"), tag).unwrap();
            std::fs::write(target.join(".rustc_info.json"), "{}").unwrap();
            target
        };
        let (own, theirs, left) = (built(&tree), built(&root), built(&worktrees.join("left-over")));
        let path = |it: &Path| it.to_string_lossy().into_owned();
        let project = Project {
            id: ProjectId::new(),
            name: "p".into(),
            root: path(&root),
            trusted: true,
            folder: None,
            keep_builds: false,
            tracked: Vec::new(),
            actions: Vec::new(),
            own_actions: false,
            setup: None,
            icon: None,
            pinned: false,
            archived: false,
        };
        let thread = Thread {
            id: ThreadId::new(),
            project: Some(project.id),
            title: String::new(),
            account: String::new(),
            model: None,
            effort: None,
            extras: Default::default(),
            mode: Mode::default(),
            workdir: path(&tree),
            branch: Some("work".into()),
            base: None,
            origin: None,
            state: ThreadState::Settled,
            pinned: false,
            links: Vec::new(),
            watching: None,
            snoozed_until: None,
            resumes: None,
            stays: false,
            revived: None,
            settled: Some(1),
            restored: false,
            moved: false,
            work_on: None,
            onward: None,
            was_away: false,
            lost: false,
            dropped: Vec::new(),
            kept: Vec::new(),
            background: Vec::new(),
            goal: None,
            unread: false,
            queue: Vec::new(),
            from: None,
            rewound: None,
            side: None,
            ahead: false,
            gone: None,
            forked: None,
            merged: Vec::new(),
            came: None,
            ran_on: None,
            brought: None,
            remote: None,
            native: None,
            generation: 0,
            created: 0,
            updated: 0,
        };
        let state = State::new(Overview {
            projects: vec![project],
            threads: vec![thread],
            turns: Vec::new(),
            requests: Vec::new(),
            terms: Terms::default(),
            defaults: Default::default(),
            trees: Default::default(),
            repos: Default::default(),
        });
        let owners =
            |now| Owners::new(&state, vec![worktrees.clone()], Arc::default(), now, |_| Arc::default());
        assert!(owners(3 * DAY).clean(&own, true).is_err() && own.exists());
        for other in [&theirs, &left] {
            assert!(owners(6 * DAY).clean(other, true).is_err() && other.exists());
        }
        // Packages go as well, but not if somebody worked on them.
        let packages = tree.join("node_modules");
        std::fs::create_dir(&packages).unwrap();
        for name in ["package.json", "yarn.lock", "node_modules/.yarn-integrity"] {
            std::fs::write(tree.join(name), "").unwrap();
        }
        let changed = std::fs::File::create(packages.join("index.js")).unwrap();
        changed.set_modified(std::time::SystemTime::now() + std::time::Duration::from_secs(60)).unwrap();
        assert!(owners(6 * DAY).clean(&packages, true).is_err() && packages.exists());
        owners(6 * DAY).clean(&packages, false).unwrap();
        owners(6 * DAY).clean(&own, true).unwrap();
        assert!(!own.exists() && tree.exists());
        // The user may delete any of them.
        owners(0).clean(&theirs, false).unwrap();
    }
}
