//! Which threads the sidebar shows, in what order and in which state.

use crucible_proto::{
    Project, ProjectId, Request, RequestKind, Thread, ThreadId, ThreadState, Time, Turn, TurnState,
};
use serde::{Deserialize, Serialize};

use crate::app::App;

/// The one state a thread is shown with.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    Permission,
    Question,
    /// Since when the agent works.
    Working(Time),
    Failed,
    /// Since when nothing happens.
    Idle(Time),
}

impl Status {
    pub fn waits(self) -> bool {
        matches!(self, Self::Permission | Self::Question)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Grouping {
    #[default]
    Project,
    Status,
}

/// What stands below the title of a thread.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Below {
    #[default]
    Nothing,
    Branch,
    Step,
}

/// What the list is limited to.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Only {
    pub project: Option<ProjectId>,
    pub account: Option<String>,
}

impl Only {
    pub fn any(&self) -> bool {
        *self != Self::default()
    }

    pub fn has(&self, thread: &Thread) -> bool {
        self.project.is_none_or(|it| thread.project == Some(it))
            && self.account.as_ref().is_none_or(|it| thread.account == *it)
    }
}

/// Where a thread is listed.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Shelf {
    Active,
    Snoozed,
    Settled,
    Archived,
}

pub fn asked(request: &Request) -> Status {
    match request.kind {
        RequestKind::Question { .. } => Status::Question,
        _ => Status::Permission,
    }
}

pub fn status(app: &App, thread: &Thread) -> Status {
    let state = &app.state;
    if let Some(request) = state.requests_of(thread.id).next() {
        return asked(request);
    }
    match state.turns.get(&thread.id) {
        Some(turn) if turn.state.is_active() => Status::Working(turn.started),
        Some(Turn { state: TurnState::Failed, .. }) => Status::Failed,
        Some(Turn { ended: Some(ended), .. }) => Status::Idle(*ended),
        _ => Status::Idle(thread.updated),
    }
}

/// What works or waits is never out of sight, however it was put away.
pub fn shelf(app: &App, thread: &Thread) -> Shelf {
    let busy = app.state.active_turn(thread.id).is_some();
    if busy || (thread.state == ThreadState::Active && thread.snoozed_until.is_none_or(|it| it <= app.now)) {
        Shelf::Active
    } else if thread.state == ThreadState::Active {
        Shelf::Snoozed
    } else if thread.state == ThreadState::Settled {
        Shelf::Settled
    } else {
        Shelf::Archived
    }
}

/// Pinned ones first, as the user put them, then by their last work. What waits for the user is there whichever
/// agent the list is limited to, but not from another project: the rail says that.
pub fn threads(app: &App, shelf_: Shelf) -> Vec<&Thread> {
    let only = &app.list.only;
    let here = |it: &&Thread| only.project.is_none_or(|project| it.project == Some(project));
    let wanted = |it: &&Thread| here(it) && (only.has(it) || status(app, it).waits());
    let all = app.state.threads.values().filter(wanted);
    sorted(app, all.filter(|it| shelf(app, it) == shelf_).collect())
}

pub fn of_project(app: &App, project: ProjectId) -> Vec<&Thread> {
    let mut threads = threads(app, Shelf::Active);
    threads.retain(|it| it.project == Some(project));
    threads
}

/// Also those whose project is not in the list any more.
pub fn without_project(app: &App) -> Vec<&Thread> {
    let mut threads = threads(app, Shelf::Active);
    threads.retain(|it| project(app, it).is_none());
    threads
}

/// Those of one project, or of none, whatever the list is limited to.
pub fn all_of(app: &App, project: Option<ProjectId>, shelf_: Shelf) -> Vec<&Thread> {
    let of = |it: &&Thread| self::project(app, it).map(|it| it.id) == project && shelf(app, it) == shelf_;
    sorted(app, app.state.threads.values().filter(of).collect())
}

/// What needs the user, what works and what rests.
pub fn by_status(app: &App) -> [Vec<&Thread>; 3] {
    let mut groups = [Vec::new(), Vec::new(), Vec::new()];
    for thread in threads(app, Shelf::Active) {
        let group = match status(app, thread) {
            Status::Permission | Status::Question | Status::Failed => 0,
            Status::Working(_) => 1,
            Status::Idle(_) => 2,
        };
        groups[group].push(thread);
    }
    groups
}

/// Everything, also archived threads, whose title, project or branch has all of the words.
pub fn found<'a>(app: &'a App, search: &str) -> Vec<&'a Thread> {
    let words: Vec<String> = search.split_whitespace().map(str::to_lowercase).collect();
    let matches = |thread: &&Thread| {
        let project = project(app, thread).map_or("", |it| it.name.as_str());
        let text = format!("{} {project} {}", thread.title, thread.branch.as_deref().unwrap_or_default());
        let text = text.to_lowercase();
        words.iter().all(|word| text.contains(word))
    };
    sorted(app, app.state.threads.values().filter(matches).collect())
}

pub fn project<'a>(app: &'a App, thread: &Thread) -> Option<&'a Project> {
    app.state.projects.get(&thread.project?)
}

/// Everything that waits for an answer, with the thread that asks.
pub fn waiting(app: &App) -> impl Iterator<Item = (&Request, &Thread)> {
    app.state.requests.values().filter_map(|it| Some((it, app.state.threads.get(&it.thread)?)))
}

pub fn working(app: &App) -> impl Iterator<Item = ThreadId> {
    app.state.threads.keys().copied().filter(|it| app.state.active_turn(*it).is_some())
}

fn sorted<'a>(app: &App, mut threads: Vec<&'a Thread>) -> Vec<&'a Thread> {
    let place = |it: &Thread| app.list.pins.iter().position(|id| *id == it.id).unwrap_or(usize::MAX);
    threads.sort_by_cached_key(|it| {
        (!it.pinned, if it.pinned { place(it) } else { 0 }, std::cmp::Reverse(it.updated))
    });
    threads
}

/// As the user put them, then those that were added since.
pub fn projects(app: &App) -> Vec<&Project> {
    let mut projects: Vec<_> = app.state.projects.values().collect();
    let place = |it: &Project| app.list.projects.iter().position(|id| *id == it.id).unwrap_or(usize::MAX);
    projects.sort_by_key(|it| place(it));
    projects
}

/// Those the list is limited to, and any others where something waits for the user.
pub fn shown_projects(app: &App) -> Vec<&Project> {
    let only = &app.list.only;
    let mut projects = projects(app);
    projects.retain(|it| !only.any() || only.project == Some(it.id) || !of_project(app, it.id).is_empty());
    projects
}

/// What is [`found`] within the limits of the list.
pub fn matching<'a>(app: &'a App, search: &str) -> Vec<&'a Thread> {
    let mut threads = found(app, search);
    threads.retain(|it| app.list.only.has(it));
    threads
}

/// All pinned threads, as they are shown.
pub fn pinned(app: &App) -> Vec<&Thread> {
    sorted(app, app.state.threads.values().filter(|it| it.pinned).collect())
}

/// The threads the sidebar lists right now, from top to bottom.
pub fn listed(app: &App) -> Vec<&Thread> {
    let search = app.list.search.text.trim();
    if !search.is_empty() {
        return matching(app, search);
    }
    let mut list = match app.list.grouping {
        Grouping::Status => by_status(app).concat(),
        Grouping::Project => {
            let open = shown_projects(app).into_iter().filter(|it| !app.list.closed.contains(&it.id));
            open.flat_map(|it| of_project(app, it.id)).chain(without_project(app)).collect()
        }
    };
    for (shelf, open) in [
        (Shelf::Snoozed, app.list.snoozed),
        (Shelf::Settled, app.list.settled),
        (Shelf::Archived, app.list.archived),
    ] {
        if open {
            list.extend(threads(app, shelf));
        }
    }
    list
}

/// A span of time in its largest unit, or nothing while it is too short to matter.
pub fn span(since: Time, now: Time) -> Option<String> {
    let seconds = now.saturating_sub(since) / 1000;
    Some(match seconds {
        0..60 => return None,
        60..3600 => format!("{} min", seconds / 60),
        3600..86_400 => format!("{} h", seconds / 3600),
        _ => format!("{} d", seconds / 86_400),
    })
}
