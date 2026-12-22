//! The other repositories of a project, as a thread that works in the project's folder reaches them: which ones it
//! shows, and what goes out of each.

pub mod changes;

use std::collections::{BTreeMap, HashMap};

use crucible_diff::Review;
use crucible_proto::{FolderState, Pull, ThreadId, Time, Touched, TrackedFolder};
use rune::Tx;
use rune_kit::MenuState;

use crate::app::App;
use crate::commit::Leaving;
use crate::link::{News, Spot};

/// How many are shown before the rest folds away.
pub const SHOWN: usize = 4;

/// What goes out of one repository, and what the forge knows of its branch.
#[derive(Default)]
struct Way {
    leaving: Option<Leaving>,
    asked: u64,
    known: u64,
    pull: Option<(ThreadId, Pull)>,
    no_pull: Option<ThreadId>,
}

/// The same while it is looked at.
#[derive(Clone, Copy)]
pub struct Side<'a> {
    pub app: &'a App,
    /// The path of the repository, if it is not the thread's own.
    pub within: Option<&'a str>,
    pub leaving: Option<&'a Leaving>,
    pub pull: Option<&'a Pull>,
    /// The forge says that there is none.
    pub no_pull: bool,
}

/// One repository in the card.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Shown {
    pub path: String,
    pub name: String,
    /// The user added it. The others are there because the thread changed them.
    pub pinned: bool,
}

#[derive(Default)]
pub struct Beyond {
    /// What the user added to threads.
    pub pins: BTreeMap<ThreadId, Vec<TrackedFolder>>,
    /// The one that is unfolded.
    open: Option<String>,
    /// More than the first few are shown.
    pub all: bool,
    pub picking: MenuState,
    /// The menu of the steps in the one that is unfolded.
    pub steps: MenuState,
    /// The one whose changes are shown.
    looked: Option<changes::Looked>,
    choosing: MenuState,
    /// How much is not committed in each.
    lines: HashMap<String, (usize, usize)>,
    /// What goes out of those that are not in front.
    ways: HashMap<Option<String>, Way>,
    /// The one that [`App::leaving`] is about, if it is not the thread's own. Only while something is asked about it.
    front: Option<String>,
}

impl Beyond {
    pub fn is_open(&self, path: &str) -> bool {
        self.open.as_deref() == Some(path)
    }

    pub fn unfolded(&self) -> Option<&str> {
        self.open.as_deref()
    }

    pub fn lines(&self, path: &str) -> Option<(usize, usize)> {
        self.lines.get(path).copied()
    }

    /// Nothing but what the user added outlives the look at a thread.
    pub fn clear(&mut self) {
        *self = Self { pins: std::mem::take(&mut self.pins), ..Self::default() };
    }

    /// Whether its changes are shown in place of those of the thread's own.
    pub fn looks(&self) -> bool {
        self.looked.is_some()
    }

    /// The changes of the one that is shown.
    pub fn review(&mut self) -> Option<&mut Review> {
        self.looked.as_mut().map(|it| &mut it.review)
    }

    pub fn busy(&self) -> bool {
        self.ways.values().any(|it| it.leaving.as_ref().is_some_and(Leaving::busy))
    }
}

/// Whether the file lies in the folder. Agents write the same path in more than one way.
fn holds(folder: &str, file: &str) -> bool {
    let plain = |path: &str| {
        let path = path.replace('\\', "/");
        let on_drive = path.as_bytes().get(1) == Some(&b':');
        if on_drive { path.to_lowercase() } else { path }
    };
    let (folder, file) = (plain(folder), plain(file));
    file.strip_prefix(folder.trim_end_matches('/')).is_some_and(|it| it.starts_with('/'))
}

/// The one the file belongs to is the innermost.
fn owner<'a>(folders: &[&'a TrackedFolder], file: &str) -> Option<&'a TrackedFolder> {
    folders.iter().filter(|it| holds(&it.path, file)).max_by_key(|it| it.path.len()).copied()
}

impl App {
    /// The repository in front, seen from the open thread.
    pub fn spot(&self) -> Option<Spot> {
        self.open.map(|thread| Spot { thread, within: self.beyond.front.clone() })
    }

    pub fn front(&self) -> Option<&str> {
        self.beyond.front.as_deref()
    }

    pub fn is_beyond(&self) -> bool {
        self.beyond.front.is_some()
    }

    /// Whether the open thread works where the project's other repositories are, and there are any.
    pub fn reaches_beyond(&self) -> bool {
        let project = self.thread().filter(|it| it.branch.is_none()).and_then(|it| it.project);
        project.and_then(|it| self.state.projects.get(&it)).is_some_and(|it| !it.tracked.is_empty())
    }

    pub fn side<'a>(&'a self, within: Option<&'a str>) -> Side<'a> {
        let (leaving, pull, no_pull) = if self.beyond.front.as_deref() == within {
            (self.leaving.as_ref(), self.pull.as_ref(), self.no_pull)
        } else {
            let way = self.beyond.ways.iter().find(|it| it.0.as_deref() == within).map(|it| it.1);
            let leaving = way.and_then(|it| it.leaving.as_ref());
            (leaving, way.and_then(|it| it.pull.as_ref()), way.and_then(|it| it.no_pull))
        };
        let pull = pull.filter(|(thread, _)| self.open == Some(*thread)).map(|(_, it)| it);
        Side { app: self, within, leaving, pull, no_pull: self.open.is_some() && no_pull == self.open }
    }

    fn bring_to_front(&mut self, within: Option<String>) {
        if self.beyond.front == within {
            return;
        }
        let coming = self.beyond.ways.remove(&within).unwrap_or_default();
        let going = Way {
            leaving: std::mem::replace(&mut self.leaving, coming.leaving),
            asked: std::mem::replace(&mut self.leaving_asked, coming.asked),
            known: std::mem::replace(&mut self.leaving_known, coming.known),
            pull: std::mem::replace(&mut self.pull, coming.pull),
            no_pull: std::mem::replace(&mut self.no_pull, coming.no_pull),
        };
        let before = std::mem::replace(&mut self.beyond.front, within);
        self.beyond.ways.insert(before, going);
    }

    /// Does something with one of the repositories. If a dialog opens for that, it stays in front.
    pub fn at<T>(&mut self, within: Option<&str>, act: impl FnOnce(&mut Self) -> T) -> T {
        let before = self.beyond.front.clone();
        self.bring_to_front(within.map(str::to_owned));
        let done = act(self);
        if !self.leaving.as_ref().is_some_and(Leaving::asks) {
            self.bring_to_front(before);
        }
        done
    }

    /// The thread's own repository is in front again once nothing is asked about another one.
    pub fn settle_front(&mut self) {
        if self.beyond.front.is_some() && !self.leaving.as_ref().is_some_and(Leaving::asks) {
            self.bring_to_front(None);
        }
    }

    /// Something about another repository of the open thread's project.
    pub fn learn_beyond(&mut self, within: &str, news: News) {
        let Some(news) = self.looked_known(within, news) else { return };
        if let News::Uncommitted(thread, Ok(files)) = &news
            && self.open == Some(*thread)
        {
            let sum = |of: fn((u32, u32)) -> u32| {
                files.iter().filter_map(|it: &Touched| it.lines).map(of).sum::<u32>()
            };
            self.beyond.lines.insert(within.to_owned(), (sum(|it| it.0) as usize, sum(|it| it.1) as usize));
        }
        self.at(Some(within), |app| {
            app.learn(news);
            app.go_onward();
        });
    }

    /// Something about what is not another repository, while one may be in front.
    pub fn learn_here(&mut self, news: News) {
        match news {
            News::Within(within, news) => self.learn_beyond(&within, *news),
            // The dialog in front asked for that.
            News::ForgeHosts(_) => self.learn(news),
            _ if self.is_beyond() => self.at(None, |app| app.learn(news)),
            _ => self.learn(news),
        }
        self.settle_front();
    }

    /// The repositories the card shows, those that were changed last first.
    pub fn beyond(&self) -> Vec<Shown> {
        let Some(thread) = self.open.filter(|_| self.reaches_beyond()) else { return Vec::new() };
        let folders: Vec<_> = self.others_of_project();
        let pins = self.beyond.pins.get(&thread).map_or(&[][..], Vec::as_slice);
        let pinned = |path: &str| pins.iter().any(|it| it.path == path);
        let mut shown = Vec::<Shown>::new();
        let mut add = |it: &TrackedFolder, pinned| {
            if shown.iter().all(|other| other.path != it.path) {
                shown.push(Shown { path: it.path.clone(), name: it.name.clone(), pinned });
            }
        };
        let folders: Vec<_> = folders.iter().collect();
        self.chat.edited().filter_map(|it| owner(&folders, it)).for_each(|it| add(it, false));
        folders.iter().filter(|it| pinned(&it.path)).for_each(|it| add(it, true));
        shown
    }

    /// All that can be reached, first those the card shows.
    pub fn all_beyond(&self) -> Vec<TrackedFolder> {
        let shown = self.beyond().into_iter().map(|it| TrackedFolder { path: it.path, name: it.name });
        shown.chain(self.more_beyond().unwrap_or_default()).collect()
    }

    /// Those that can be reached, as far as they are known.
    fn others_of_project(&self) -> Vec<TrackedFolder> {
        let project = self.thread().and_then(|it| it.project);
        let root = project.and_then(|it| self.state.projects.get(&it)).map(|it| it.root.as_str());
        let listed = project.and_then(|it| self.tracked.of(it));
        let folders = listed.into_iter().flat_map(|it| &it.folders);
        folders
            .filter(|it| it.state == FolderState::Git && Some(it.path.as_str()) != root)
            .map(|it| TrackedFolder { path: it.path.clone(), name: it.name.clone() })
            .collect()
    }

    /// What can still be added. `None` as long as nobody knows.
    pub fn more_beyond(&self) -> Option<Vec<TrackedFolder>> {
        let project = self.thread()?.project?;
        self.tracked.of(project)?;
        let shown = self.beyond();
        let there = |it: &TrackedFolder| shown.iter().any(|other| other.path == it.path);
        Some(self.others_of_project().into_iter().filter(|it| !there(it)).collect())
    }

    pub fn pin_repository(&mut self, folder: TrackedFolder) {
        let Some(thread) = self.open else { return };
        let path = folder.path.clone();
        self.beyond.pins.entry(thread).or_default().push(folder);
        // It would be folded away at once.
        self.beyond.all |= self.beyond().len() > SHOWN;
        self.beyond.open = None;
        self.unfold_repository(&path);
    }

    pub fn unpin_repository(&mut self, path: &str) {
        let Some(thread) = self.open else { return };
        if let Some(pins) = self.beyond.pins.get_mut(&thread) {
            pins.retain(|it| it.path != path);
        }
        self.beyond.pins.retain(|_, it| !it.is_empty());
    }

    /// Only one is unfolded at a time.
    pub fn unfold_repository(&mut self, path: &str) {
        let closes = self.beyond.is_open(path);
        self.beyond.open = (!closes).then(|| path.to_owned());
        if !closes {
            self.look_at_repository(path, true);
        }
    }

    /// Asks what the others are at. Those that are folded away are left alone.
    pub fn look_beyond(&mut self) {
        if !self.reaches_beyond() {
            return;
        }
        self.look_at_looked();
        let project = self.thread().and_then(|it| it.project);
        if let Some(project) = project.filter(|it| self.tracked.of(*it).is_none()) {
            return self.look_at_tracked(project);
        }
        let most = if self.beyond.all { usize::MAX } else { SHOWN };
        for it in self.beyond().into_iter().take(most) {
            self.look_at_repository(&it.path, false);
        }
    }

    /// With `fetch`, its server is asked too.
    fn look_at_repository(&mut self, path: &str, fetch: bool) {
        let open = self.beyond.is_open(path);
        self.at(Some(path), |app| {
            let Some(at) = app.spot() else { return };
            app.leaving_asked += 1;
            let Some(link) = &app.link else { return };
            link.outgoing(at.clone(), app.leaving_asked, false);
            link.uncommitted(at.clone());
            if open {
                link.pull(at.clone());
            }
            if fetch {
                app.leaving_asked += 1;
                link.outgoing(at, app.leaving_asked, true);
            }
        });
    }

    /// What went well there is forgotten after a while too.
    pub fn keep_beyond(&mut self, now: Time, tx: &mut Tx) -> bool {
        self.settle_front();
        match self.beyond.open.clone() {
            Some(path) => self.at(Some(&path), |app| app.keep_did(now, tx)),
            None => false,
        }
    }

    /// After something was done in the repository in front.
    pub fn look_at_front(&mut self) {
        match self.beyond.front.clone() {
            Some(path) => self.look_at_repository(&path, false),
            None => self.look_at_changes(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_belongs_to_the_innermost_folder_it_lies_in() {
        let folder = |path: &str| TrackedFolder { path: path.into(), name: "it".into() };
        let all = [folder(r"C:\work\tools"), folder(r"C:\work\tools\inner"), folder("/srv/a")];
        let all: Vec<_> = all.iter().collect();
        let owner = |file: &str| owner(&all, file).map(|it| it.path.as_str());
        assert_eq!(owner("c:/work/Tools/src/a.rs"), Some(r"C:\work\tools"));
        assert_eq!(owner(r"C:\work\tools\inner\b.rs"), Some(r"C:\work\tools\inner"));
        assert_eq!(owner(r"C:\work\toolshed\b.rs"), None);
        assert_eq!(owner("/srv/A/b.rs"), None);
        assert_eq!(owner("src/main.rs"), None);
    }
}
