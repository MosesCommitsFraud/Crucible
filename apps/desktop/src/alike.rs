//! Projects that are the same repository, on one computer or on several. For the user they are one, unless they want
//! them apart. How they are put together and what they are called then follows DevBench, see tools/licenses.toml.

use std::collections::BTreeSet;

use crucible_proto::{Command, Project, ProjectId, Repository};
use serde::{Deserialize, Serialize};

use crate::app::App;
use crate::others::{Reach, Thing};
use crate::overview::Only;

/// With which others a project is one.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Rule {
    /// All of the same repository.
    Repository,
    /// Those in the same folder of it.
    Path,
    Apart,
}

impl Rule {
    pub const ALL: [Self; 3] = [Self::Repository, Self::Path, Self::Apart];
}

/// What tells which projects are the same. It is kept, so that they are one again as soon as the window opens.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Kin {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub home: Option<String>,
    /// The folder of the project in its repository, empty if it is the whole of it.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub within: String,
}

impl Kin {
    pub fn of(repository: Option<&Repository>) -> Self {
        let Some(it) = repository else { return Self::default() };
        Self { home: it.home.clone(), within: it.within.clone().unwrap_or_default() }
    }

    /// The owner and the name.
    fn path(&self) -> Option<&str> {
        self.home.as_deref()?.split_once('/').map(|it| it.1)
    }
}

/// The only one there is, if they are all the same.
fn only<'a>(all: impl Iterator<Item = &'a str>) -> Option<&'a str> {
    let all: BTreeSet<_> = all.filter(|it| !it.is_empty()).collect();
    all.first().copied().filter(|_| all.len() == 1)
}

/// Whether the user gave it another name than that of its folder.
fn is_renamed(project: &Project) -> bool {
    project.root.rsplit(['/', '\\']).find(|it| !it.is_empty()) != Some(project.name.as_str())
}

impl App {
    /// What was decided for this project alone.
    pub fn own_rule(&self, project: ProjectId) -> Option<Rule> {
        self.list.rules.get(&project).copied()
    }

    pub fn usual_rule(&self) -> Rule {
        if self.settings.joins_projects { Rule::Repository } else { Rule::Apart }
    }

    pub fn choose_rule(&mut self, project: ProjectId, rule: Option<Rule>) {
        match rule {
            Some(rule) => _ = self.list.rules.insert(project, rule),
            None => _ = self.list.rules.remove(&project),
        }
    }

    /// Projects with the same are one.
    fn mark(&self, project: ProjectId) -> Option<(&str, &str)> {
        let rule = self.own_rule(project).unwrap_or_else(|| self.usual_rule());
        let kin = self.list.kin.get(&project).filter(|_| rule != Rule::Apart)?;
        Some((kin.home.as_deref()?, if rule == Rule::Path { &kin.within } else { "" }))
    }

    pub fn is_same(&self, one: ProjectId, other: ProjectId) -> bool {
        one == other
            || matches!((self.mark(one), self.mark(other)), (Some(one), Some(other))
                if one.0.eq_ignore_ascii_case(other.0) && one.1 == other.1)
    }

    /// All that are one with it, and itself.
    pub fn alike(&self, project: ProjectId) -> Vec<&Project> {
        self.state.projects.values().filter(|it| self.is_same(project, it.id)).collect()
    }

    fn is_whole(&self, project: ProjectId) -> bool {
        self.list.kin.get(&project).is_none_or(|it| it.within.is_empty())
    }

    /// The one that stands for all of them: on this computer if there is one, and the whole repository rather than a
    /// folder of it.
    pub fn first_of(&self, project: ProjectId) -> ProjectId {
        let away = |it: &&Project| self.home_of(Thing::Project(it.id)).is_some();
        let all = self.alike(project).into_iter();
        all.min_by_key(|it| (away(it), !self.is_whole(it.id))).map_or(project, |it| it.id)
    }

    /// Where a new thread in it starts: where the user is now, or on the same computer, or in the first of them.
    pub fn starts_in(&self, project: ProjectId) -> ProjectId {
        let here = self.in_front();
        let home = here.map(|it| self.home_of(Thing::Project(it)));
        let away = |it: &&Project| home != Some(self.home_of(Thing::Project(it.id)));
        let first = self.first_of(project);
        let all = self.alike(project).into_iter().filter(|it| !it.archived);
        let best = all.min_by_key(|it| {
            // The list would not show a thread there.
            let hidden = self.leaves_out(Thing::Project(it.id));
            (hidden, Some(it.id) != here, away(it), !self.is_whole(it.id), it.id != first)
        });
        best.map_or(project, |it| it.id)
    }

    /// One of them for each computer that has any, this computer first.
    pub fn places_of(&self, project: ProjectId) -> Vec<ProjectId> {
        let mut places: Vec<ProjectId> = Vec::new();
        let mut all = self.alike(project);
        all.retain(|it| !it.archived || it.id == project);
        // The one that is chosen stands for its computer.
        all.sort_by_key(|it| (it.id != project, !self.is_whole(it.id)));
        for it in all {
            let home = self.home_of(Thing::Project(it.id));
            if places.iter().all(|other| self.home_of(Thing::Project(*other)) != home) {
                places.push(it.id);
            }
        }
        places.sort_by_cached_key(|it| {
            let home = self.home_of(Thing::Project(*it));
            (home.is_some(), self.name_of(&home))
        });
        places
    }

    /// What they are called together.
    pub fn title_of(&self, project: &Project) -> String {
        let all = self.alike(project.id);
        if all.len() < 2 {
            return project.name.clone();
        }
        let kin = |it: &Project| self.list.kin.get(&it.id);
        let whole = self.mark(project.id).is_some_and(|it| it.1.is_empty());
        // The name of a folder in it is not that of the repository.
        let named = |it: &&&Project| is_renamed(it) && !(whole && !self.is_whole(it.id));
        if let Some(name) = only(all.iter().filter(named).map(|it| it.name.as_str())) {
            return name.to_owned();
        }
        let path = |it: &&Project| kin(it).and_then(Kin::path);
        let short = |it: &str| it.rsplit('/').next().unwrap_or_default().to_owned();
        let paths: Vec<&str> = all.iter().filter_map(path).collect();
        let shorts: Vec<String> = paths.iter().map(|it| short(it)).collect();
        if let Some(name) = only(all.iter().map(|it| it.name.as_str()))
            && (all.iter().any(|it| is_renamed(it))
                || !(paths.contains(&name) || shorts.iter().any(|it| it == name)))
        {
            return name.to_owned();
        }
        let known = only(paths.iter().copied()).or_else(|| only(shorts.iter().map(String::as_str)));
        known.or_else(|| kin(project)?.path().filter(|_| whole)).unwrap_or(&project.name).to_owned()
    }

    /// Its own name, with the computer it is on where another project has the same.
    pub fn told_apart(&self, project: &Project) -> String {
        let same = self.state.projects.values().any(|it| it.id != project.id && it.name == project.name);
        let home = self.home_of(Thing::Project(project.id));
        if same { format!("{} ({})", project.name, self.name_of(&home)) } else { project.name.clone() }
    }

    /// Whether the user put it first where one chooses a project.
    pub fn is_pinned(&self, project: ProjectId) -> bool {
        self.alike(project).iter().any(|it| it.pinned)
    }

    /// Does the same to all of them, each on its computer.
    pub fn run_for_alike(&self, project: ProjectId, command: impl Fn(ProjectId) -> Command) {
        self.alike(project).into_iter().for_each(|it| self.run(command(it.id)));
    }

    /// What the list is limited to, with all projects that are one with those that were chosen.
    pub fn limits(&self) -> Only {
        let only = &self.list.only;
        let all = self.state.projects.keys().copied();
        let has = |it: &ProjectId| only.projects.iter().any(|chosen| self.is_same(*chosen, *it));
        let mut projects = only.projects.clone();
        projects.extend(all.filter(|it| has(it) && !only.projects.contains(it)));
        Only { projects, area: self.in_area(), ..only.clone() }
    }

    /// The same after a connection was made, when answers that were on their way are lost.
    pub fn ask_kin(&mut self) {
        self.list.asked.clear();
        self.look_at_kin();
    }

    /// Asks what the projects are that nobody looked at yet. An answer is kept, so this happens once for each.
    pub fn look_at_kin(&mut self) {
        let Some(link) = &self.link else { return };
        for id in self.state.projects.keys() {
            let home = self.home_of(Thing::Project(*id));
            let answers = home.is_none() || self.reach_of(&home) == Reach::Connected;
            if answers && !self.list.kin.contains_key(id) && !self.list.asked.contains(id) {
                link.repository(*id);
                self.list.asked.insert(*id);
            }
        }
    }
}
