//! What a new user sees first: the agents that are here, and the projects in which these worked before, with their
//! conversations. All of it can be skipped, and the settings lead back here.

pub mod groups;
mod projects;
mod view;

use std::collections::{BTreeSet, VecDeque};

use crucible_kit::Texts;
use crucible_proto::{Command, Failure, KnownProject, ProjectId};

use crate::app::{App, Connection};
use crate::toasts::Tone;
pub use view::page;

/// The agents whose programs keep conversations that can be brought in.
const SOURCES: [(&str, &str); 2] = [("claude", "Claude Code"), ("codex", "Codex")];

#[derive(Default)]
pub struct Start {
    /// Until the user has begun or added a project.
    pub wanted: bool,
    /// The user came back to it, though there are projects.
    pub again: bool,
    /// Whether looking for projects also allows to read what the agents used.
    pub no_usage: bool,
    pub found: Found,
    /// The folders the user chose, once anything was changed about what is suggested.
    pub chosen: Option<BTreeSet<String>>,
    pub reviewing: bool,
    /// The groups that are closed, and whether the folders without a repository are shown.
    pub closed: BTreeSet<String>,
    pub others: bool,
    /// Whether the agents that can be added are shown. By itself they are if there is no other.
    pub more: Option<bool>,
    pub bringing: Option<Bringing>,
    /// The records that nobody decided about are to be read, as soon as it is known which these are.
    allowing: bool,
}

fn is_source(provider: &str) -> bool {
    SOURCES.iter().any(|it| it.0 == provider)
}

/// What is known of the projects.
#[derive(Default)]
pub enum Found {
    /// The user has not asked for them.
    #[default]
    Unasked,
    Looking,
    Failed(Failure),
    Known(Vec<KnownProject>),
}

/// The projects that are brought in, one after the other.
#[derive(Default)]
pub struct Bringing {
    waiting: VecDeque<(ProjectId, String)>,
    /// The one that is open afterwards: the first with threads, or else the first.
    lands: Option<(ProjectId, bool)>,
    threads: u32,
    /// Conversations that could not be read.
    failed: u32,
    /// Whether anything went wrong with a whole project.
    lost: bool,
}

pub fn shown(app: &App) -> bool {
    let start = &app.start;
    let first = start.wanted && (app.state.projects.is_empty() || start.bringing.is_some());
    (first || start.again) && app.connection == Connection::Connected && app.open.is_none()
}

impl App {
    /// Opens the page again. `projects` looks for these at once.
    pub fn start_again_with(&mut self, projects: bool) {
        self.new_thread(None);
        self.start = Start { again: true, reviewing: projects, ..Start::default() };
        if projects {
            self.find_projects();
        }
    }

    fn find_projects(&mut self) {
        let Some(link) = &self.link else { return };
        link.known_projects();
        self.start.found = Found::Looking;
    }

    /// The button also allows what the box below it says.
    fn ask_for_projects(&mut self) {
        self.find_projects();
        if !self.start.no_usage {
            self.start.allowing = true;
            self.ask_spent_of(None);
        }
    }

    pub fn allow_undecided(&mut self) {
        if std::mem::take(&mut self.start.allowing) {
            let undecided: Vec<_> = self.spending.of(None).undecided().map(|it| it.account.clone()).collect();
            let named = |id: &String| self.accounts.iter().any(|it| it.id == *id && is_source(&it.provider));
            for account in undecided.into_iter().filter(named).collect::<Vec<_>>() {
                self.allow_records(None, &account, true);
            }
        }
    }

    pub fn projects_found(&mut self, found: Result<Vec<KnownProject>, Failure>) {
        self.start.found = found.map_or_else(Found::Failed, Found::Known);
    }

    fn is_project(&self, root: &str) -> bool {
        self.state.projects.values().any(|it| groups::same(&it.root, root))
    }

    fn found_projects(&self) -> &[KnownProject] {
        if let Found::Known(known) = &self.start.found { known } else { &[] }
    }

    /// What the page suggests, or what the user made of it.
    fn chosen_projects(&self) -> BTreeSet<String> {
        let suggested = || groups::recent(self.found_projects(), |it| self.is_project(it), (self.clock)());
        self.start.chosen.clone().unwrap_or_else(suggested)
    }

    fn choose_usual(&mut self) {
        let chosen = if self.chosen_projects().is_empty() {
            groups::usual(self.found_projects(), |it| self.is_project(it), (self.clock)())
        } else {
            BTreeSet::new()
        };
        self.start.chosen = Some(chosen);
    }

    fn choose_roots(&mut self, roots: &[String], on: bool) {
        let mut chosen = self.chosen_projects();
        for root in roots {
            if on {
                chosen.insert(root.clone());
            } else {
                chosen.remove(root);
            }
        }
        self.start.chosen = Some(chosen);
    }

    fn choose_every(&mut self, on: bool) {
        let all: Vec<_> = self.found_projects().iter().map(|it| it.root.clone()).collect();
        self.choose_roots(&all, on);
    }

    /// Leaves the page, after the chosen projects came.
    fn begin(&mut self) {
        let chosen = self.chosen_projects();
        // In the order of the list, so that the latest one is open afterwards.
        let (repositories, other) = groups::groups(self.found_projects());
        let listed = repositories.iter().flat_map(|it| &it.projects).chain(&other);
        let listed = listed.map(|it| it.root.clone()).filter(|it| chosen.contains(it));
        let known = |root: &str| self.state.projects.values().find(|it| groups::same(&it.root, root));
        let waiting: VecDeque<_> =
            listed.map(|it| (known(&it).map_or_else(ProjectId::new, |it| it.id), it)).collect();
        self.start.chosen = Some(chosen);
        self.start.bringing = Some(Bringing { waiting, ..Bringing::default() });
        self.bring_next();
    }

    fn bring_next(&mut self) {
        let Some(bringing) = &self.start.bringing else { return };
        let (Some((id, root)), Some(link)) = (bringing.waiting.front(), &self.link) else {
            return self.brought_all();
        };
        let add = (!self.state.projects.contains_key(id)).then(|| {
            let name = groups::split(root).1.trim_end_matches(['/', '\\']).to_owned();
            Command::AddProject { id: *id, name, root: root.clone() }
        });
        link.bring_threads(*id, add);
    }

    /// `Err` also says that the project itself could not be added.
    pub fn threads_brought(&mut self, project: ProjectId, result: Result<(u32, u32), Failure>) {
        let Some(bringing) = &mut self.start.bringing else { return };
        if bringing.waiting.front().is_none_or(|it| it.0 != project) {
            return;
        }
        bringing.waiting.pop_front();
        match result {
            Ok((threads, failed)) => {
                bringing.threads += threads;
                bringing.failed += failed;
                if bringing.lands.is_none_or(|it| !it.1 && threads > 0) {
                    bringing.lands = Some((project, threads > 0));
                }
            }
            Err(failure) => {
                eprintln!("a project was not brought in: {failure:?}");
                bringing.lost = true;
            }
        }
        self.bring_next();
    }

    fn brought_all(&mut self) {
        let Some(bringing) = std::mem::take(&mut self.start).bringing else { return };
        let texts = self.texts(self.language.as_deref());
        if let Some((project, _)) = bringing.lands {
            self.new_thread(Some(project));
            // It may still be on its way.
            self.project = Some(project);
        }
        let Bringing { threads, failed, lost, .. } = bringing;
        let (some, none) = ((texts.threads_brought)(threads as usize), threads == 0);
        if failed == 0 && !lost {
            if !none {
                self.say(some, None, Tone::Good);
            }
            return;
        }
        let why = match failed {
            0 if none => texts.no_history_brought.to_owned(),
            0 => format!("{some}. {}", texts.history_missing),
            _ if none => (texts.threads_not_brought)(failed as usize),
            _ => format!("{some}. {}", (texts.threads_not_brought)(failed as usize)),
        };
        self.say(texts.history_partly.into(), Some(why), Tone::Warning);
    }

    /// The agents whose records are read, as the page names them. `None` if there are none.
    fn sources(&self, texts: &Texts) -> Option<String> {
        let on = |of: &str| {
            self.accounts.iter().any(|it| it.provider == of && !it.own && !it.off() && !it.missing)
        };
        let names = SOURCES.into_iter().filter(|it| on(it.0)).map(|it| it.1.to_owned());
        names.reduce(|one, other| texts.both_of.replacen("{}", &one, 1).replacen("{}", &other, 1))
    }
}
