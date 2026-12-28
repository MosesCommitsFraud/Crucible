//! Which threads the sidebar shows, in what order and in which state.

use std::cmp::Reverse;
use std::collections::{BTreeSet, HashMap};

use crucible_kit::Texts;
use crucible_proto::{
    Project, ProjectId, Request, RequestKind, Thread, ThreadId, ThreadState, Time, Turn, TurnState,
};
use serde::{Deserialize, Serialize};

use crate::app::App;
use crate::handing::Home;
use crate::others::Thing;

/// After so long without the user what was new before is new no longer.
const PAUSE: Time = 6 * 3_600_000;
/// How exactly it is known when they did something last.
const EXACT: Time = 60_000;

/// The one state a thread is shown with.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    Permission,
    Question,
    /// A plan that waits for a yes.
    Plan,
    /// Since when the agent works.
    Working(Time),
    /// The subscription is used up for now.
    Limited,
    Failed,
    /// Since when nothing happens.
    Idle(Time),
}

impl Status {
    pub fn waits(self) -> bool {
        matches!(self, Self::Permission | Self::Question | Self::Plan)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Grouping {
    #[default]
    Project,
    /// By what a thread needs of the user, see [`Section`].
    #[serde(rename = "flat", alias = "status")]
    State,
}

/// The parts of the list, from above. What was put away comes below them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Section {
    Pinned,
    /// What waits for the user or has news for them.
    Needs,
    Working,
    /// New threads that were not sent.
    Drafts,
    Idle,
}

impl Section {
    /// Those with threads.
    const FILLED: [Self; 4] = [Self::Pinned, Self::Needs, Self::Working, Self::Idle];
}

/// What a thread wants of the user.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Wants {
    /// It goes on once the user did something.
    Answer,
    Failed,
    /// There is something new to see.
    Look,
    Nothing,
}

impl Wants {
    pub fn of(status: Status, news: bool) -> Self {
        match status {
            Status::Permission | Status::Question | Status::Plan | Status::Limited => Self::Answer,
            Status::Failed => Self::Failed,
            Status::Idle(_) if news => Self::Look,
            Status::Idle(_) | Status::Working(_) => Self::Nothing,
        }
    }
}

/// What the projects go by.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Order {
    /// Where the user last wrote something comes first.
    #[default]
    Written,
    /// The newest first.
    Made,
    /// As the user dragged them.
    Own,
}

impl Order {
    pub const ALL: [Self; 3] = [Self::Written, Self::Made, Self::Own];
}

/// What the list is limited to.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Only {
    /// All of them if it names none.
    pub projects: Vec<ProjectId>,
    pub account: Option<String>,
    /// The computers it leaves out. See [`App::leaves_out`].
    pub without: Vec<Home>,
    /// The projects of the chosen area. All of them without one, see [`App::limits`].
    pub area: Option<BTreeSet<ProjectId>>,
}

impl Only {
    pub fn any(&self) -> bool {
        *self != Self::default()
    }

    pub fn has_project(&self, project: Option<ProjectId>) -> bool {
        let has = |it: ProjectId| self.projects.is_empty() || self.projects.contains(&it);
        match (project, &self.area) {
            (Some(it), area) => has(it) && area.as_ref().is_none_or(|area| area.contains(&it)),
            (None, area) => self.projects.is_empty() && area.is_none(),
        }
    }

    pub fn has(&self, thread: &Thread) -> bool {
        self.has_project(thread.project) && self.account.as_ref().is_none_or(|it| thread.account == *it)
    }
}

/// Where a thread is listed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shelf {
    Active,
    Snoozed,
    Settled,
    Archived,
}

pub fn asked(request: &Request) -> Status {
    match request.kind {
        _ if request.kind.wants_input() => Status::Question,
        RequestKind::Plan { .. } => Status::Plan,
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
        Some(turn) if turn.stopped_by().is_some() => Status::Limited,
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

/// Whether a thread that was put off is back and nobody looked at it since.
pub fn woke(app: &App, thread: &Thread) -> bool {
    thread.state == ThreadState::Active && thread.snoozed_until.is_some_and(|it| it <= app.now)
}

impl App {
    /// The user did something. After a long pause the threads that finished before it no longer ask for them. They
    /// stay unread, and are listed by when they finished.
    pub fn note_use(&mut self) {
        let now = (self.clock)();
        let list = &mut self.list;
        if list.used > 0 && now >= list.used + PAUSE {
            list.stale = now;
        }
        if now >= list.used + EXACT {
            list.used = now;
        }
    }
}

/// Since when nobody looked at what is new in it, or that it is back. After a long pause of the user what came before
/// it counts no longer, unless they marked it themself. See [`App::note_use`].
pub fn news(app: &App, thread: &Thread) -> Option<Time> {
    let back = thread.snoozed_until.filter(|_| woke(app, thread));
    let since = back.or_else(|| thread.unread.then(|| ended(app, thread)))?;
    (since > app.list.stale || app.list.reminders.contains(&thread.id)).then_some(since)
}

pub fn wants(app: &App, thread: &Thread) -> Wants {
    Wants::of(status(app, thread), news(app, thread).is_some())
}

/// When its last turn was over.
fn ended(app: &App, thread: &Thread) -> Time {
    app.state.turns.get(&thread.id).and_then(|it| it.ended).unwrap_or(thread.updated)
}

/// Since when it is as it is: when it asked, when it began to work or when it was done.
pub fn since(app: &App, thread: &Thread) -> Time {
    if let Some(asked) = app.state.requests_of(thread.id).next().and_then(|it| it.id.made()) {
        return asked;
    }
    match status(app, thread) {
        Status::Working(since) | Status::Idle(since) => since,
        _ => ended(app, thread),
    }
}

/// When the user last wrote in it.
fn written(app: &App, thread: &Thread) -> Time {
    app.state.turns.get(&thread.id).map(|it| it.started).or(thread.id.made()).unwrap_or(thread.updated)
}

/// Pinned ones first, as the user put them, then those the user last wrote in, or by when they were or will be put
/// where they lie. What waits for the user is there whichever
/// agent the list is limited to, but not from a project it leaves out.
pub fn threads(app: &App, shelf_: Shelf) -> Vec<&Thread> {
    let only = app.limits();
    let wanted = |it: &&Thread| {
        let there = only.has_project(it.project) && !app.leaves_out(Thing::Thread(it.id));
        there && !app.is_side_chat(it) && (only.has(it) || status(app, it).waits())
    };
    let all = app.state.threads.values().filter(wanted);
    let all = all.filter(|it| shelf(app, it) == shelf_).collect();
    match shelf_ {
        Shelf::Active => sorted_by(app, all, |it| Reverse(written(app, it))),
        Shelf::Snoozed => sorted_by(app, all, |it| it.snoozed_until),
        Shelf::Settled => sorted_by(app, all, |it| Reverse(it.settled.unwrap_or(it.updated))),
        Shelf::Archived => sorted(app, all),
    }
}

/// Those in the folder of a project and of all that are one with it, the pinned ones first. The
/// list itself asks for all [`folders`] at once.
#[cfg(debug_assertions)]
pub fn of_project(app: &App, project: ProjectId) -> Vec<&Thread> {
    by_project(app).0.remove(&app.first_of(project)).unwrap_or_default()
}

/// The active threads by the project that stands for theirs, each as they are listed, and those whose project is
/// not in the list any more. Whoever asks for more than one project takes them from here, since it goes over all
/// threads.
fn by_project(app: &App) -> (HashMap<ProjectId, Vec<&Thread>>, Vec<&Thread>) {
    let firsts: HashMap<_, _> = app.state.projects.keys().map(|it| (*it, app.first_of(*it))).collect();
    let (mut folders, mut free) = (HashMap::<_, Vec<_>>::new(), Vec::new());
    for thread in threads(app, Shelf::Active) {
        match thread.project.and_then(|it| firsts.get(&it)) {
            Some(first) => folders.entry(*first).or_default().push(thread),
            None => free.push(thread),
        }
    }
    (folders, free)
}

/// How many threads of a project are listed below the pinned ones before the rest is asked for.
const PREVIEW: usize = 6;

/// What the folder of a project shows, and what it holds back.
pub struct Folder<'a> {
    pub shown: Vec<&'a Thread>,
    pub hidden: Vec<&'a Thread>,
    /// Whether it holds more than it shows at first.
    pub long: bool,
}

/// What it shows of its `threads`. The open one is always there, so that one sees where one is.
fn folder<'a>(app: &App, project: ProjectId, threads: Vec<&'a Thread>) -> Folder<'a> {
    // The list has room for all of them where it shows no other project.
    let alone = app.railed() == Some(app.first_of(project));
    let preview = threads.iter().filter(|it| it.pinned).count() + PREVIEW;
    let long = !alone && threads.len() > preview;
    let first = if alone {
        threads.len()
    } else if app.is_folded(project) {
        0
    } else if app.list.whole_folders.contains(&project) {
        threads.len()
    } else {
        preview
    };
    let mut folder = Folder { shown: Vec::new(), hidden: Vec::new(), long };
    for (at, thread) in threads.into_iter().enumerate() {
        let shows = at < first || app.open == Some(thread.id);
        if shows { &mut folder.shown } else { &mut folder.hidden }.push(thread);
    }
    folder
}

/// Those of one project, or of none, whatever the list is limited to.
pub fn all_of(app: &App, project: Option<ProjectId>, shelf_: Shelf) -> Vec<&Thread> {
    let of = |it: &&Thread| {
        let own = self::project(app, it).map(|it| it.id) == project;
        own && shelf(app, it) == shelf_ && !app.is_side_chat(it)
    };
    sorted(app, app.state.threads.values().filter(of).collect())
}

pub fn section(app: &App, thread: &Thread) -> Section {
    match status(app, thread) {
        _ if thread.pinned => Section::Pinned,
        Status::Working(_) if app.settings.folds_working => Section::Working,
        _ if wants(app, thread) != Wants::Nothing => Section::Needs,
        _ => Section::Idle,
    }
}

/// The active threads by what they need: first those that wait, the latest question on top, then those with news.
/// What works goes by when the user wrote in it, so that it stays where it is, and the rest by its last work.
pub fn sections(app: &App) -> [(Section, Vec<&Thread>); 4] {
    let mut sections = Section::FILLED.map(|it| (it, Vec::new()));
    for thread in threads(app, Shelf::Active) {
        let own = section(app, thread);
        sections.iter_mut().filter(|it| it.0 == own).for_each(|it| it.1.push(thread));
    }
    for (section, threads) in &mut sections {
        match section {
            Section::Needs => threads.sort_by_cached_key(|it| {
                (wants(app, it) == Wants::Look, Reverse(news(app, it).unwrap_or_else(|| since(app, it))))
            }),
            Section::Idle => threads.sort_by_key(|it| Reverse(it.updated)),
            _ => {}
        }
    }
    sections
}

/// What a section shows. In a folded one that is only the open thread, so that one sees where one is.
pub fn unfolded<'a>(app: &App, section: Section, mut threads: Vec<&'a Thread>) -> Vec<&'a Thread> {
    if app.list.folded.contains(&section) {
        threads.retain(|it| app.open == Some(it.id));
    }
    threads
}

/// How many threads are listed above the new ones that were not sent.
pub fn above_drafts(app: &App) -> usize {
    if grouping(app) == Grouping::Project || !app.list.search.text.trim().is_empty() {
        return 0;
    }
    let above = sections(app).into_iter().filter(|it| it.0 < Section::Drafts);
    above.map(|(section, threads)| unfolded(app, section, threads).len()).sum()
}

/// Everything, also archived threads, whose title, project or branch has all of the words.
pub fn found<'a>(app: &'a App, search: &str) -> Vec<&'a Thread> {
    sorted(app, app.state.threads.values().filter(|it| has_words(app, it, search)).collect())
}

pub fn has_words(app: &App, thread: &Thread, search: &str) -> bool {
    let project = project(app, thread).map_or("", |it| it.name.as_str());
    let text = format!("{} {project} {}", thread.title, thread.branch.as_deref().unwrap_or_default());
    let text = text.to_lowercase();
    search.split_whitespace().all(|word| text.contains(&word.to_lowercase()))
}

pub fn project<'a>(app: &'a App, thread: &Thread) -> Option<&'a Project> {
    app.state.projects.get(&thread.project?)
}

pub fn working(app: &App) -> impl Iterator<Item = ThreadId> {
    app.state.threads.keys().copied().filter(|it| app.state.active_turn(*it).is_some())
}

/// Pinned ones first, then by their last work.
fn sorted<'a>(app: &App, threads: Vec<&'a Thread>) -> Vec<&'a Thread> {
    sorted_by(app, threads, |it| Reverse(it.updated))
}

fn sorted_by<'a, K: Ord>(
    app: &App,
    mut threads: Vec<&'a Thread>,
    key: impl Fn(&Thread) -> K,
) -> Vec<&'a Thread> {
    let place = |it: &Thread| app.list.pins.iter().position(|id| *id == it.id).unwrap_or(usize::MAX);
    threads.sort_by_cached_key(|it| (!it.pinned, if it.pinned { place(it) } else { 0 }, key(it)));
    threads
}

/// In the order that was chosen.
pub fn projects(app: &App) -> Vec<&Project> {
    let mut projects: Vec<_> = app.state.projects.values().collect();
    let time = match app.list.order {
        Order::Own => {
            // Those that were added since come last.
            let own = &app.list.projects;
            let place = |it: &Project| own.iter().position(|id| *id == it.id).unwrap_or(usize::MAX);
            projects.sort_by_key(|it| place(it));
            return projects;
        }
        Order::Written => |app: &App, it: &Thread| written(app, it),
        Order::Made => |_: &App, it: &Thread| it.id.made().unwrap_or_default(),
    };
    let mut newest: HashMap<ProjectId, Time> = HashMap::new();
    for thread in app.state.threads.values().filter(|it| it.state != ThreadState::Archived) {
        if let Some(project) = thread.project {
            let newest = newest.entry(project).or_default();
            *newest = time(app, thread).max(*newest);
        }
    }
    let newest = |it: &Project| newest.get(&it.id).copied().or(it.id.made()).unwrap_or_default();
    projects.sort_by(|one, other| newest(other).cmp(&newest(one)).then_with(|| one.name.cmp(&other.name)));
    projects
}

/// The same with one for all that are the same repository, where the first of them stands.
pub fn groups(app: &App) -> Vec<&Project> {
    let mut groups: Vec<&Project> = Vec::new();
    for project in projects(app) {
        let first = app.first_of(project.id);
        if !groups.iter().any(|it| it.id == first) {
            groups.extend(app.state.projects.get(&first));
        }
    }
    groups
}

/// Those that one can choose from, the pinned ones first.
pub fn offered(app: &App) -> Vec<&Project> {
    let mut groups = groups(app);
    groups.retain(|it| app.alike(it.id).iter().any(|it| !it.archived));
    groups.sort_by_key(|it| !app.is_pinned(it.id));
    groups
}

/// The projects that have something to list, with what their folders show, and the threads without a project. A
/// project without threads is there while the list is limited to it, or while a thread is written for it.
pub fn folders(app: &App) -> (Vec<(&Project, Folder<'_>)>, Vec<&Thread>) {
    let chosen = app.scoped();
    let written = app.open.is_none().then(|| app.project()).flatten().map(|it| app.first_of(it));
    let (mut threads, free) = by_project(app);
    let mut folders = Vec::new();
    for project in groups(app) {
        let id = project.id;
        let named = chosen.contains(&id) || (chosen.is_empty() && written == Some(id));
        let threads = threads.remove(&id).unwrap_or_default();
        if app.lists_project(id) && (named || !threads.is_empty()) {
            folders.push((project, folder(app, id, threads)));
        }
    }
    (folders, free)
}

/// What is [`found`] within the limits of the list.
pub fn matching<'a>(app: &'a App, search: &str) -> Vec<&'a Thread> {
    let mut threads = found(app, search);
    let only = app.limits();
    threads.retain(|it| only.has(it) && !app.leaves_out(Thing::Thread(it.id)));
    threads
}

/// All pinned threads, as they are shown.
pub fn pinned(app: &App) -> Vec<&Thread> {
    sorted(app, app.state.threads.values().filter(|it| it.pinned).collect())
}

/// One project alone needs no folder, so its threads go by what they need.
pub fn grouping(app: &App) -> Grouping {
    if app.railed().is_some() { Grouping::State } else { app.list.grouping }
}

/// The threads the sidebar lists right now, from top to bottom.
pub fn listed(app: &App) -> Vec<&Thread> {
    let search = app.list.search.text.trim();
    if !search.is_empty() {
        return matching(app, search);
    }
    let mut list: Vec<_> = match grouping(app) {
        Grouping::State => {
            sections(app).into_iter().flat_map(|(section, threads)| unfolded(app, section, threads)).collect()
        }
        Grouping::Project => {
            let (folders, free) = folders(app);
            folders.into_iter().flat_map(|it| it.1.shown).chain(free).collect()
        }
    };
    for (shelf, open) in [(Shelf::Snoozed, app.list.snoozed), (Shelf::Settled, app.list.settled)] {
        if open {
            list.extend(threads(app, shelf));
        }
    }
    list
}

/// The same as [`span`], as short as a narrow place needs it.
pub fn short(since: Time, now: Time) -> Option<String> {
    let seconds = now.saturating_sub(since) / 1000;
    Some(match seconds {
        0..60 => return None,
        60..3600 => format!("{}m", seconds / 60),
        3600..86_400 => format!("{}h", seconds / 3600),
        _ => format!("{}d", seconds / 86_400),
    })
}

/// When something was, in as few letters as a line below a name has room for.
pub fn ago(at: Time, now: Time, texts: &Texts) -> String {
    let minutes = usize::try_from(now.saturating_sub(at) / 60_000).unwrap_or(usize::MAX);
    match minutes {
        0 => texts.just_now.to_owned(),
        1..60 => (texts.minutes_since)(minutes),
        60..1440 => (texts.hours_since)(minutes / 60),
        _ => (texts.days_since)(minutes / 1440),
    }
}

/// How long something runs already.
pub fn lasting(since: Time, now: Time) -> String {
    let seconds = now.saturating_sub(since) / 1000;
    match seconds {
        0..60 => format!("{seconds}s"),
        60..3600 => format!("{}m", seconds / 60),
        _ => format!("{}h {}m", seconds / 3600, seconds / 60 % 60),
    }
}

/// A span of time in its largest unit, or nothing while it is too short to matter.
pub fn span(since: Time, now: Time, texts: &Texts) -> Option<String> {
    let seconds = now.saturating_sub(since) / 1000;
    Some(match seconds {
        0..60 => return None,
        60..3600 => format!("{}{}", seconds / 60, texts.minutes_short),
        3600..86_400 => format!("{}{}", seconds / 3600, texts.hours_short),
        _ => format!("{}{}", seconds / 86_400, texts.days_short),
    })
}
