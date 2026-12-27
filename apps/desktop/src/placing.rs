//! A project goes to another computer: that one clones its repository, and gets the files that Git ignores and the user
//! chose. They only go over this window, and nothing of what is in them is shown or written down.

mod address;
mod further;
pub mod view;

use std::collections::{BTreeMap, BTreeSet};

use crucible_proto::{Cloning, Defaults, Failure, IgnoredFile, ProjectFolder, ProjectId, Reason, ThreadId};
use rune::{TextEdit, Tx};

use crate::app::App;
use crate::defaults::by_host;
use crate::environments::balance::Spread;
use crate::handing::Home;
use crate::link::copy::{Place, Uncopied};
use crate::making::{Kind, name_of};
use crate::others::{Reach, Thing};
use crate::reason::said;
use crate::toasts::Tone;
use address::{Way, over, way_of};

/// The files that Git ignores, or why nobody knows them. The last says whether there are more.
pub type Listed = Result<(Vec<IgnoredFile>, bool), Failure>;

/// What the user says about it before it begins.
pub struct Placing {
    pub project: ProjectId,
    pub to: Home,
    way: Option<Way>,
    pub folder: TextEdit,
    /// The user wrote it, so that it stays when they choose another computer.
    written: bool,
    pub words: TextEdit,
    all: Option<Listed>,
    /// Those with the words that were looked for last.
    found: Option<(String, Listed)>,
    /// `None` until the user changed something about it.
    chosen: Option<BTreeMap<String, u64>>,
    /// The other repositories of the project, once they are known.
    more: Option<Vec<ProjectFolder>>,
    /// The paths of those that stay here.
    left: BTreeSet<String>,
    /// Those that are cloned as soon as the project is there.
    begun: Vec<Cloning>,
    pub problem: Option<String>,
    /// The thread that is to go there once the project does.
    pub then: Option<ThreadId>,
}

/// Nearly everybody needs these on another computer as well.
fn is_usual(path: &str) -> bool {
    let name = path.rsplit('/').next().unwrap_or(path);
    let env =
        name.strip_prefix(".env").is_some_and(|it| it.is_empty() || it.starts_with('.') && it.len() > 1);
    env || matches!(name, ".envrc" | ".dev.vars")
}

fn fits(file: &IgnoredFile) -> bool {
    file.bytes <= IgnoredFile::LARGEST
}

impl Placing {
    /// Those that are taken along.
    pub fn taken(&self) -> BTreeMap<String, u64> {
        if let Some(chosen) = &self.chosen {
            return chosen.clone();
        }
        let all = self.all.as_ref().and_then(|it| it.as_ref().ok());
        let usual = all.into_iter().flat_map(|it| &it.0).filter(|it| fits(it) && is_usual(&it.path));
        usual.map(|it| (it.path.clone(), it.bytes)).collect()
    }

    /// Those to choose from, the usual ones first so that nobody overlooks what is chosen already.
    pub fn shown(&self) -> Option<Result<(Vec<&IgnoredFile>, bool), &Failure>> {
        let words = self.words.text.trim();
        let listed = match &self.found {
            _ if words.is_empty() => self.all.as_ref()?,
            Some((of, found)) if of == words => found,
            _ => return None,
        };
        Some(listed.as_ref().map(|(files, cut)| {
            let (usual, rest): (Vec<_>, Vec<_>) = files.iter().partition(|it| is_usual(&it.path));
            (usual.into_iter().chain(rest).collect(), *cut)
        }))
    }

    pub fn total(&self) -> usize {
        self.all.as_ref().and_then(|it| it.as_ref().ok()).map_or(0, |it| it.0.len())
    }

    /// Whether some are missing in the list, so that one has to look for them.
    pub fn cut(&self) -> bool {
        self.all.as_ref().and_then(|it| it.as_ref().ok()).is_some_and(|it| it.1)
    }

    /// Whether the user saw what would be taken along.
    pub fn is_listed(&self) -> bool {
        self.all.is_some() && self.more.is_some()
    }

    pub fn take(&mut self, path: &str, bytes: u64) {
        let mut taken = self.taken();
        if taken.remove(path).is_none() && taken.len() < IgnoredFile::MOST {
            taken.insert(path.to_owned(), bytes);
        }
        self.chosen = Some(taken);
    }

    /// All that are shown, or none of them if all are chosen.
    pub fn take_all(&mut self) {
        let shown = self.shown().and_then(Result::ok).map(|it| it.0).unwrap_or_default();
        let shown: Vec<_> =
            shown.into_iter().filter(|it| fits(it)).map(|it| (it.path.clone(), it.bytes)).collect();
        let mut taken = self.taken();
        if shown.iter().all(|it| taken.contains_key(&it.0)) {
            taken.retain(|path, _| shown.iter().all(|it| it.0 != *path));
        } else {
            for (path, bytes) in shown {
                if taken.len() < IgnoredFile::MOST {
                    taken.insert(path, bytes);
                }
            }
        }
        self.chosen = Some(taken);
    }
}

/// Those that are on their way.
#[derive(Default)]
pub struct Placed {
    all: BTreeMap<ProjectId, Placing>,
    /// Other repositories of a project that is there, by the ids they have while they are cloned.
    beside: BTreeSet<ProjectId>,
}

impl Placed {
    pub fn contains(&self, project: ProjectId) -> bool {
        self.all.contains_key(&project) || self.beside.contains(&project)
    }
}

impl App {
    /// The computers that could get the project, by their names.
    pub fn could_place(&self, project: ProjectId) -> Vec<Home> {
        if self.clone_address(project).is_none() {
            return Vec::new();
        }
        let has: BTreeSet<Home> =
            self.places_of(project).into_iter().map(|it| self.home_of(Thing::Project(it))).collect();
        let mut all: Vec<_> = self
            .homes()
            .into_iter()
            .filter(|it| !has.contains(it) && self.reach_of(it) == Reach::Connected)
            .collect();
        all.sort_by_cached_key(|it| self.name_of(it).to_lowercase());
        all
    }

    /// An older daemon only says where its pages are.
    fn clone_address(&self, project: ProjectId) -> Option<String> {
        let repository = self.repositories.get(&project)?.as_ref()?;
        let pages = || repository.home.as_ref().map(|it| format!("https://{it}.git"));
        repository.address.clone().or_else(pages)
    }

    fn defaults_at(&self, home: &Home) -> &Defaults {
        let other = home.as_deref().and_then(|it| self.others.get(it));
        other.map_or(&self.state.defaults, |it| &it.defaults)
    }

    /// Where the copy goes if the user does not say it.
    fn usual_place(&self, project: ProjectId, to: &Home) -> String {
        self.usual_place_of(&self.clone_address(project).unwrap_or_default(), to)
    }

    fn usual_place_of(&self, address: &str, to: &Home) -> String {
        let keeps = self.defaults_at(to);
        let name = by_host(address).filter(|_| keeps.by_host);
        let name = name.map(|it| it.to_string_lossy().replace('\\', "/"));
        let name = name.or_else(|| name_of(Kind::Clone, address)).unwrap_or_default();
        let folder = keeps.folder.trim().trim_end_matches(['/', '\\']);
        format!("{}/{name}", if folder.is_empty() { "~" } else { folder })
    }

    pub fn ask_to_place(&mut self, project: ProjectId, tx: &mut Tx) {
        self.choosing_place = None;
        self.details.folders = false;
        let Some(to) = self.could_place(project).into_iter().next() else { return };
        self.placing = Some(Placing {
            project,
            way: way_of(&self.clone_address(project).unwrap_or_default()),
            folder: TextEdit::new(self.usual_place(project, &to)),
            to,
            written: false,
            words: TextEdit::default(),
            all: None,
            found: None,
            chosen: None,
            more: None,
            left: BTreeSet::new(),
            begun: Vec::new(),
            problem: None,
            then: None,
        });
        if let Some(link) = &self.link {
            link.clonable(project);
            link.ignored(project, String::new());
        }
        tx.focus_when_shown(view::FOLDER, false);
    }

    pub(super) fn place_on(&mut self, to: Home) {
        let Some(project) = self.placing.as_ref().map(|it| it.project) else { return };
        let usual = self.usual_place(project, &to);
        if let Some(placing) = &mut self.placing {
            if !placing.written {
                placing.folder = TextEdit::new(usual);
            }
            (placing.to, placing.problem) = (to, None);
        }
    }

    /// What it is cloned from now, and whether there is a choice.
    pub(super) fn place_from(&self) -> Option<(String, bool)> {
        let placing = self.placing.as_ref()?;
        let address = self.clone_address(placing.project)?;
        let choice = over(&address, Way::Shell).is_some() && over(&address, Way::Https).is_some();
        Some((placing.way.and_then(|it| over(&address, it)).unwrap_or(address), choice))
    }

    pub fn look_for_ignored(&self) {
        let Some(placing) = &self.placing else { return };
        let words = placing.words.text.trim();
        if let Some(link) = self.link.as_ref().filter(|_| !words.is_empty()) {
            link.ignored(placing.project, words.to_owned());
        }
    }

    pub fn ignored_known(&mut self, project: ProjectId, words: String, listed: Listed) {
        let Some(placing) = self.placing.as_mut().filter(|it| it.project == project) else { return };
        if words.is_empty() {
            placing.all = Some(listed);
        } else if placing.words.text.trim() == words {
            placing.found = Some((words, listed));
        }
    }

    /// The user saw which files go along, and wants it.
    pub fn clone_there(&mut self) {
        let texts = self.texts(self.language.as_deref());
        let from = self.place_from().map(|it| it.0);
        let (Some(placing), Some(address)) = (&mut self.placing, from) else { return };
        let folder = placing.folder.text.trim().to_owned();
        if !placing.is_listed() {
            return;
        }
        if folder.is_empty() {
            placing.problem = Some(texts.place_no_folder.into());
            return;
        }
        let beside = self.chosen_further();
        let Some(mut placing) = self.placing.take() else { return };
        let within = self.repositories.get(&placing.project).and_then(|it| it.as_ref()?.within.clone());
        let project = ProjectId::new();
        // Whatever is said about it from now on is about that computer.
        if let Some(address) = &placing.to {
            self.others.homes.put(Thing::Project(project), address);
            beside.iter().for_each(|it| self.others.homes.put(Thing::Project(it.clone), address));
        }
        let begun = beside.iter().map(|it| Cloning {
            project: it.clone,
            name: it.name.clone(),
            folder: it.folder.clone(),
            percent: 0,
        });
        placing.begun = begun.collect();
        let name = self.state.projects.get(&placing.project).map(|it| it.name.clone()).unwrap_or_default();
        self.clones.push(Cloning { project, name, folder: folder.clone(), percent: 0 });
        if let Some(link) = &self.link {
            let files = placing.taken().into_keys().collect();
            let source = (self.home_of(Thing::Project(placing.project)), placing.project);
            let target = (placing.to.clone(), project);
            let within = within.unwrap_or_default();
            link.place(Place { source, target, address, folder, within, files, beside });
        }
        self.placed.all.insert(project, placing);
    }

    /// The project is on the other computer, perhaps without some of the files, or it will not be.
    pub fn placed(&mut self, project: ProjectId, result: Result<Vec<Uncopied>, Failure>) {
        self.cloned.insert(project);
        self.clones.retain(|it| it.project != project);
        let Some(mut placing) = self.placed.all.remove(&project) else { return };
        let texts = self.texts(self.language.as_deref());
        let failed = match result {
            Ok(failed) => failed,
            Err(problem) if problem.reason == Some(Reason::Stopped) => return,
            Err(problem) => {
                let why = said(&problem, texts);
                if self.placing.is_none() {
                    placing.problem = Some(why);
                    self.placing = Some(placing);
                } else {
                    self.say(texts.place_failed.into(), Some(why), Tone::Warning);
                }
                return;
            }
        };
        self.begin_beside(std::mem::take(&mut placing.begun));
        let name = self.name_of(&placing.to);
        if failed.is_empty() {
            let title = texts.placed.replacen("{}", &name, 1);
            self.say(title, None, Tone::Good);
        } else {
            let title = (texts.place_uncopied)(failed.len());
            let lines: Vec<_> =
                failed.iter().map(|it| format!("{}: {}", it.path, said(&it.why, texts))).collect();
            self.say(title, Some(lines.join("\n")), Tone::Warning);
        }
        if let Some(thread) = placing.then.filter(|it| self.open == Some(*it) && self.handing.is_none()) {
            return self.hand_over_to(thread, placing.to);
        }
        // The new thread it was asked for from goes along, unless the user is somewhere else by now.
        if self.open.is_none() && self.project() == Some(placing.project) {
            self.choose_project(Some(project));
            self.environments.spread = Spread::No;
            self.wished = true;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file(path: &str, bytes: u64) -> IgnoredFile {
        IgnoredFile { path: path.into(), bytes }
    }

    fn placing(files: Vec<IgnoredFile>) -> Placing {
        Placing {
            project: ProjectId::new(),
            to: None,
            way: None,
            folder: TextEdit::default(),
            written: false,
            words: TextEdit::default(),
            all: Some(Ok((files, false))),
            found: None,
            chosen: None,
            more: Some(Vec::new()),
            left: BTreeSet::new(),
            begun: Vec::new(),
            problem: None,
            then: None,
        }
    }

    #[test]
    fn small_files_with_variables_are_chosen_and_come_first() {
        let big = IgnoredFile::LARGEST + 1;
        let mut placing = placing(vec![
            file("a.log", 1),
            file("web/.env.local", 2),
            file(".env", big),
            file(".environment", 1),
        ]);
        assert_eq!(placing.taken().into_iter().collect::<Vec<_>>(), [("web/.env.local".into(), 2)]);
        let shown = |it: &Placing| {
            it.shown().unwrap().unwrap().0.iter().map(|it| it.path.clone()).collect::<Vec<_>>()
        };
        assert_eq!(shown(&placing), ["web/.env.local", ".env", "a.log", ".environment"]);
        placing.take_all();
        assert_eq!(placing.taken().len(), 3, "without the one that is too large");
        placing.take_all();
        assert!(placing.taken().is_empty());
        placing.take("a.log", 1);
        // What is chosen stays while one looks for something else.
        placing.words = TextEdit::new("env");
        assert!(placing.shown().is_none());
        placing.found = Some(("env".into(), Ok((vec![file(".environment", 1)], false))));
        placing.take_all();
        assert_eq!(placing.taken().into_keys().collect::<Vec<_>>(), [".environment", "a.log"]);
    }
}
