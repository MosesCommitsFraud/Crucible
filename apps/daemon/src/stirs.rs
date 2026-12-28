//! Tells a window when something in the folder of a thread changed, whoever did it. The window asks for that, and gets
//! its answer only then. Until it asks again, what happens is remembered. The same in Blood is `blood/src/stirs.blood`.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, SystemTime};

use crucible_proto::{Failure, Reason, Reply, ThreadId};
use notify::event::{EventKind, ModifyKind};
use notify::{Config, Event, EventKindMask, RecommendedWatcher, RecursiveMode, Watcher};
use tokio::sync::{Notify, watch};
use tokio::time::{Instant, sleep_until};

use crate::engine::Engine;

/// After the first change, so long others are waited for. Programs rarely write one file alone.
const REST: Duration = Duration::from_millis(300);
/// More paths than this are not looked at one by one.
const MOST: usize = 4_096;
/// Linux watches every folder by itself, and only so many. So those that Git ignores are left out there.
const EACH: bool = cfg!(target_os = "linux");

/// What one client watches. It is one folder at a time, the one it shows.
pub struct Stirs {
    /// Counts the requests. The last one ends those before it.
    asked: watch::Sender<u64>,
    /// Whoever has it is the request that waits.
    stir: tokio::sync::Mutex<Option<Stir>>,
}

struct Stir {
    folder: PathBuf,
    heard: Arc<Heard>,
    /// Ends when it is dropped.
    _watcher: RecommendedWatcher,
}

#[derive(Default)]
struct Heard {
    seen: Mutex<Seen>,
    /// When which of Git's own files was written last, and how long it was then.
    gits: Mutex<BTreeMap<&'static str, Option<(SystemTime, u64)>>>,
    news: Notify,
}

#[derive(Default)]
struct Seen {
    /// What changed and was not looked at yet, seen from the folder and with slashes.
    paths: BTreeSet<String>,
    /// Something changed for certain that the window wants to know.
    known: bool,
    /// When the first of it did.
    since: Option<Instant>,
    /// Not everything is heard any more, so the folder has to be watched anew.
    over: bool,
}

impl Default for Stirs {
    fn default() -> Self {
        Self { asked: watch::Sender::new(0), stir: tokio::sync::Mutex::default() }
    }
}

impl Stirs {
    /// Takes the next request. Those before it are answered, as nobody waits for them any more.
    pub fn next(
        self: &Arc<Self>,
        engine: Engine,
        thread: ThreadId,
    ) -> impl Future<Output = Result<Reply, Failure>> + use<> {
        self.asked.send_modify(|it| *it += 1);
        let (stirs, mut asked) = (self.clone(), self.asked.subscribe());
        async move {
            let mut stir = stirs.stir.lock().await;
            let folder = engine.folder_of(thread).await?;
            let usable = stir.as_ref().filter(|it| it.folder == folder).map(|it| !it.heard.seen().over);
            if usable != Some(true) {
                // The one before is let go of first.
                *stir = None;
                *stir = Some(Stir::open(folder, usable.is_some()).await.map_err(|error| {
                    log::warn!("a folder cannot be watched: {error:#}");
                    Failure::from(Reason::NoFolder)
                })?);
            }
            let Some(stir) = stir.as_ref() else { return Err(Reason::NoFolder.into()) };
            tokio::select! {
                () = stir.stirred() => {}
                _ = asked.changed() => {}
            }
            Ok(Reply::Stirred)
        }
    }
}

impl Stir {
    /// With `missed`, something may have happened that nobody heard.
    async fn open(folder: PathBuf, missed: bool) -> anyhow::Result<Self> {
        let heard = Arc::new(Heard::default());
        if missed {
            heard.note(|seen| seen.known = true);
        }
        let each = if EACH { crucible_git::files(&folder).await? } else { None };
        let (root, ear) = (folder.clone(), heard.clone());
        let watcher = tokio::task::spawn_blocking(move || watch(&root, each.as_deref(), ear)).await??;
        Ok(Self { folder, heard, _watcher: watcher })
    }

    /// Ends once something changed that Git does not ignore.
    async fn stirred(&self) {
        loop {
            let since = self.heard.seen().since;
            let Some(since) = since else {
                self.heard.news.notified().await;
                continue;
            };
            sleep_until(since + REST).await;
            let (paths, known) = {
                let mut seen = self.heard.seen();
                seen.since = None;
                (std::mem::take(&mut seen.paths), std::mem::take(&mut seen.known))
            };
            if known || !crucible_git::ignores_all(&self.folder, &paths).await {
                return;
            }
        }
    }
}

/// Without `files`, everything below the folder is watched, and else only the folders that have one of them.
fn watch(folder: &Path, files: Option<&[String]>, heard: Arc<Heard>) -> notify::Result<RecommendedWatcher> {
    let own = crucible_git::own_folder(folder);
    // Some systems name what happened by where it really is.
    let real = |it: &Path| [Some(it.to_owned()), it.canonicalize().ok()].into_iter().flatten().collect();
    let roots: Vec<_> = real(folder);
    let gits: Vec<_> = own.as_deref().map(real).unwrap_or_default();
    let each = files.is_some();
    let git = own.clone().unwrap_or_else(|| folder.join(".git"));
    for name in OF_GIT {
        heard.is_written(name, &git.join(name));
    }
    let ear = move |event: notify::Result<Event>| heard.hear(&roots, &gits, each, event);
    let mut watcher = RecommendedWatcher::new(ear, Config::default().with_event_kinds(EventKindMask::CORE))?;
    let Some(files) = files else {
        watcher.watch(folder, RecursiveMode::Recursive)?;
        if let Some(own) = own {
            // Without it, only commits and the like are not noticed.
            let _ = watcher.watch(&own, RecursiveMode::Recursive);
        }
        return Ok(watcher);
    };
    let mut folders = BTreeSet::from([Path::new("")]);
    for file in files {
        folders.extend(Path::new(file).ancestors().skip(1));
    }
    for it in folders {
        match watcher.watch(&folder.join(it), RecursiveMode::NonRecursive) {
            // One that just went. Only the folder itself has to be there.
            Err(notify::Error { kind: notify::ErrorKind::PathNotFound, .. }) if it != Path::new("") => {}
            done => done?,
        }
    }
    for it in [git.join("logs"), git] {
        let _ = watcher.watch(&it, RecursiveMode::NonRecursive);
    }
    Ok(watcher)
}

impl Heard {
    fn seen(&self) -> MutexGuard<'_, Seen> {
        self.seen.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn note(&self, what: impl FnOnce(&mut Seen)) {
        let mut seen = self.seen();
        what(&mut seen);
        if seen.since.is_none() && (seen.known || !seen.paths.is_empty()) {
            seen.since = Some(Instant::now());
            self.news.notify_one();
        }
    }

    /// Whether this file of Git was written since the last time. macOS also tells when somebody only copied it, as
    /// whoever looks at the changes does.
    fn is_written(&self, name: &'static str, path: &Path) -> bool {
        let now = path.metadata().ok().and_then(|it| Some((it.modified().ok()?, it.len())));
        let mut gits = self.gits.lock().unwrap_or_else(PoisonError::into_inner);
        gits.insert(name, now).is_none_or(|before| before != now)
    }

    fn hear_git(&self, inside: &str, path: &Path) {
        if let Some(name) = OF_GIT.into_iter().find(|it| *it == inside)
            && self.is_written(name, path)
        {
            self.note(|seen| seen.known = true);
        }
    }

    /// `roots` are the names of the folder, and `gits` those of what Git keeps for it elsewhere, if it is a worktree.
    fn hear(&self, roots: &[PathBuf], gits: &[PathBuf], each: bool, event: notify::Result<Event>) {
        let event = match event {
            Ok(event) if event.need_rescan() => return self.note(|seen| seen.known = true),
            Ok(event) => event,
            Err(_) => return self.note(|seen| (seen.known, seen.over) = (true, true)),
        };
        let written = match event.kind {
            EventKind::Access(_) => return,
            EventKind::Modify(ModifyKind::Name(_)) => false,
            EventKind::Modify(_) => true,
            _ => false,
        };
        for path in &event.paths {
            let below = |all: &[PathBuf]| {
                let path = all.iter().find_map(|it| path.strip_prefix(it).ok())?;
                Some(path.to_string_lossy().replace('\\', "/"))
            };
            if let Some(inside) = below(gits) {
                self.hear_git(&inside, path);
                continue;
            }
            let Some(inside) = below(roots) else { continue };
            if inside.is_empty() {
                // The folder itself. That something in it came or went is told by itself.
                if !path.is_dir() {
                    self.note(|seen| (seen.known, seen.over) = (true, true));
                }
                continue;
            }
            if let Some(inside) = inside.strip_prefix(".git/") {
                self.hear_git(inside, path);
                continue;
            }
            if inside.split('/').any(|it| it == ".git") || written && path.is_dir() {
                continue;
            }
            // What is made in there would not be heard.
            let new = each && !written && path.is_dir();
            self.note(|seen| {
                seen.over |= new;
                if seen.paths.len() < MOST {
                    seen.paths.insert(inside);
                } else {
                    seen.known = true;
                }
            });
        }
    }
}

/// What of all that Git keeps for itself tells of another branch, a commit or something that was staged.
const OF_GIT: [&str; 3] = ["HEAD", "index", "logs/HEAD"];

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use std::process::Command;

    use tokio::time::timeout;

    use super::*;

    fn git(folder: &Path, arguments: &[&str]) {
        let mut command = Command::new("git");
        command.arg("-C").arg(folder).args(["-c", "user.name=Ada", "-c", "user.email=ada@example.org"]);
        let done = command.args(["-c", "commit.gpgsign=false"]).args(arguments).output().unwrap();
        assert!(done.status.success(), "{}", String::from_utf8_lossy(&done.stderr));
    }

    fn repository() -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        git(dir.path(), &["init", "--quiet", "--initial-branch", "main"]);
        std::fs::create_dir_all(dir.path().join("src")).unwrap();
        std::fs::create_dir_all(dir.path().join("target")).unwrap();
        std::fs::write(dir.path().join(".gitignore"), "target/\n").unwrap();
        std::fs::write(dir.path().join("src/a"), "one").unwrap();
        git(dir.path(), &["add", "--all"]);
        git(dir.path(), &["commit", "--quiet", "--message", "first"]);
        dir
    }

    /// Both ways to watch, as only Linux has to do it folder by folder.
    async fn open(folder: &Path, each: bool) -> Stir {
        let heard = Arc::new(Heard::default());
        let files = if each { crucible_git::files(folder).await.unwrap() } else { None };
        let watcher = watch(folder, files.as_deref(), heard.clone()).unwrap();
        Stir { folder: folder.to_owned(), heard, _watcher: watcher }
    }

    async fn hears(stir: &Stir) -> bool {
        timeout(Duration::from_secs(20), stir.stirred()).await.is_ok()
    }

    async fn hears_nothing(stir: &Stir) -> bool {
        timeout(Duration::from_millis(1000), stir.stirred()).await.is_err()
    }

    /// What is still on its way from before belongs to what was heard already.
    async fn settle(stir: &Stir) {
        while !hears_nothing(stir).await {}
    }

    #[tokio::test]
    async fn what_changes_in_a_folder_is_heard_unless_git_ignores_it() {
        // Mostly this waits, so both ways are tried at once.
        tokio::join!(changing(false), changing(true));
    }

    async fn changing(each: bool) {
        let dir = repository();
        let at = |path: &str| dir.path().join(path);
        let stir = open(dir.path(), each).await;
        settle(&stir).await;
        std::fs::write(at("target/built"), "x").unwrap();
        assert!(hears_nothing(&stir).await);
        std::fs::write(at("src/a"), "two").unwrap();
        assert!(hears(&stir).await);
        std::fs::write(at("src/ü b"), "new").unwrap();
        assert!(hears(&stir).await);
        settle(&stir).await;
        std::fs::remove_file(at("src/a")).unwrap();
        assert!(hears(&stir).await);
        settle(&stir).await;
        git(dir.path(), &["add", "--all"]);
        assert!(hears(&stir).await);
        settle(&stir).await;
        git(dir.path(), &["switch", "--quiet", "--create", "other"]);
        assert!(hears(&stir).await);
        settle(&stir).await;
        // A look at what is new changes nothing itself.
        crucible_git::changes(dir.path(), "HEAD", 1000, false).await.unwrap();
        assert!(hears_nothing(&stir).await);
    }

    #[tokio::test]
    async fn a_commit_in_a_worktree_is_heard() {
        let dir = repository();
        let tree = dir.path().join("target/tree");
        git(dir.path(), &["worktree", "add", "--quiet", "-b", "tree", tree.to_str().unwrap()]);
        for each in [false, true] {
            let stir = open(&tree, each).await;
            settle(&stir).await;
            git(&tree, &["commit", "--quiet", "--allow-empty", "--message", "second"]);
            assert!(hears(&stir).await);
        }
    }

    #[tokio::test]
    async fn new_folders_are_watched_the_next_time() {
        let dir = repository();
        let stir = open(dir.path(), true).await;
        std::fs::create_dir(dir.path().join("fresh")).unwrap();
        assert!(hears(&stir).await);
        assert!(stir.heard.seen().over);
    }
}
