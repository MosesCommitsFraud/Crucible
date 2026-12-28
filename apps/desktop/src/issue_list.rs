//! The issues of all projects on a page of their own, grouped by where they are kept.
//!
//! Each project is asked apart. While an answer is on its way, what is known already is narrowed here, so that the
//! list does not go empty in between.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use crucible_kit::Look;
use crucible_proto::{
    Failure, Issue, IssueQuery, IssueRole, ProjectId, PullOptions, PullQuery, Reason, Time, is_me,
};
use rune::{TextEdit, Tx};
use rune_kit::MenuState;
use serde::{Deserialize, Serialize};

use crate::app::App;
use crate::heard::{ANSWERS, LINES};
use crate::link::{IssuesAsked, IssuesFound};
use crate::overview;
use crate::tabs::Tab;
use crate::views::{Said, Viewed, Views};
use crate::way::Board;

mod beside;
mod filters;
pub mod keeper;
mod own;
mod page;
pub mod row;

pub use beside::{ISSUES_BESIDE, beside};
use keeper::Keeper;
pub use page::page;

/// How many of each project are asked for at first, how many more then, and how many at most.
const STEP: u16 = 50;
const MOST: u16 = 500;
/// How long the user has to stop typing before the forge is asked.
const PAUSE: Time = 300;
/// How often what is in sight is asked for again.
const AGAIN: Time = 2 * 60_000;
/// How many answers to other questions are kept of each project.
const KEPT: usize = 8;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum State {
    #[default]
    Open,
    Closed,
    All,
}

/// What the user has to do with them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Part {
    #[default]
    Everyone,
    Assigned,
    Authored,
    Mentioned,
}

/// What the page shows, and what a saved view brings back.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Wanted {
    pub words: String,
    pub state: State,
    pub part: Part,
    /// The projects whose issues are left out.
    pub hidden: BTreeSet<ProjectId>,
    pub labels: Vec<String>,
    pub assignee: Option<String>,
    pub host: Option<String>,
    /// What was made last comes first, instead of what was updated last.
    pub newest: bool,
}

impl Wanted {
    fn query(&self) -> IssueQuery {
        IssueQuery {
            closed: match self.state {
                State::Open => Some(false),
                State::Closed => Some(true),
                State::All => None,
            },
            role: match self.part {
                Part::Everyone => None,
                Part::Assigned => Some(IssueRole::Assigned),
                Part::Authored => Some(IssueRole::Author),
                Part::Mentioned => Some(IssueRole::Mentioned),
            },
            words: self.words.trim().to_owned(),
            labels: self.labels.clone(),
            assignee: self.assignee.clone(),
            newest: self.newest,
        }
    }

    /// How many filters are set. Whose they are stands beside the search.
    fn filters(&self) -> usize {
        let set = [self.state != State::Open, !self.hidden.is_empty(), self.assignee.is_some()];
        set.into_iter().filter(|it| *it).count() + self.labels.len()
    }
}

impl Viewed for Wanted {
    const KEY: &'static str = "issue-views";

    fn views(app: &App) -> &Views<Self> {
        &app.issue_list.views
    }

    fn views_mut(app: &mut App) -> &mut Views<Self> {
        &mut app.issue_list.views
    }

    fn now(app: &App) -> &Self {
        &app.issue_list.wanted
    }

    fn show(self, app: &mut App) {
        app.want_issues(|wanted| *wanted = self);
    }

    fn said(look: &Look) -> Said {
        let texts = look.texts;
        Said {
            all: texts.saved_issue_views,
            save: texts.save_issue_view,
            rename: texts.rename_issue_view,
            example: texts.example_issue_view,
        }
    }

    fn suggestion(&self, look: &Look) -> &'static str {
        if self.part == Part::Assigned { look.texts.example_issue_view } else { "" }
    }
}

/// What one project answered to one question.
struct Answer {
    query: IssueQuery,
    most: u16,
    found: Option<IssuesFound>,
    failed: Option<Failure>,
    asking: bool,
    /// More than what is on its way were asked for meanwhile, so many.
    wants: u16,
}

#[derive(Default)]
pub struct IssueList {
    pub search: TextEdit,
    pub wanted: Wanted,
    pub views: Views<Wanted>,
    answers: HashMap<ProjectId, Vec<Answer>>,
    /// How many times more were asked for.
    more: HashMap<ProjectId, u16>,
    /// When what was typed is asked for.
    due: Option<Time>,
    /// When what is in sight was asked for last.
    asked: Time,
    /// The user wants to know what is new, and the answers are on their way.
    refreshing: bool,
    menus: [MenuState; 3],
    /// Which part of the filters is open beside its line, and what is looked for in it.
    part: Option<String>,
    part_search: TextEdit,
    /// Whom and what the forge offers to filter by, once it was asked.
    pub options: BTreeMap<ProjectId, Option<PullOptions>>,
    /// Nothing is asked for: the tests bring what the forge would say.
    #[cfg(test)]
    pub held: bool,
}

#[derive(Clone, Copy, Debug)]
pub struct Entry<'a> {
    pub project: ProjectId,
    pub issue: &'a Issue,
}

/// Those that are kept at one place.
struct Group<'a> {
    keeper: Keeper,
    projects: Vec<ProjectId>,
    entries: Vec<Entry<'a>>,
    failed: Vec<(ProjectId, &'a Failure)>,
    /// The projects that have more.
    more: Vec<ProjectId>,
}

struct Shown<'a> {
    groups: Vec<Group<'a>>,
    asking: bool,
    /// Why what is shown is older than it could be.
    stale: Option<&'a Failure>,
}

impl IssueList {
    /// What the next window goes on with: the last answers of each project, but none to what was searched for.
    pub fn kept(&self) -> Vec<(ProjectId, IssueQuery, Vec<Issue>, bool)> {
        let of = |(project, answers): (&ProjectId, &Vec<Answer>)| {
            let whole = answers.iter().rev().filter(|it| it.query.words.is_empty());
            let known = whole.filter_map(|it| Some((*project, it.query.clone(), it.found.as_ref()?)));
            let cut = |(project, query, found): (_, _, &IssuesFound)| {
                let some: Vec<_> = found.issues.iter().take(LINES).cloned().collect();
                let more = found.more || found.issues.len() > LINES;
                (project, query, some, more)
            };
            known.take(ANSWERS).map(cut).collect::<Vec<_>>()
        };
        self.answers.iter().flat_map(of).collect()
    }

    pub fn recall(&mut self, kept: Vec<(ProjectId, IssueQuery, Vec<Issue>, bool)>) {
        // The newest stands last.
        for (project, query, issues, more) in kept.into_iter().rev() {
            let found = Some(IssuesFound { issues, more });
            let answer = Answer { query, most: 0, found, failed: None, asking: false, wants: 0 };
            self.answers.entry(project).or_default().push(answer);
        }
    }

    fn is_held(&self) -> bool {
        #[cfg(test)]
        return self.held;
        #[cfg(not(test))]
        false
    }

    fn of(&self, project: ProjectId) -> &[Answer] {
        self.answers.get(&project).map_or(&[], Vec::as_slice)
    }

    fn known(&self, project: ProjectId) -> impl Iterator<Item = &Issue> {
        self.of(project).iter().filter_map(|it| it.found.as_ref()).flat_map(|it| &it.issues)
    }

    /// What is known of an issue, as it was last seen.
    pub fn issue(&self, project: ProjectId, number: u64) -> Option<&Issue> {
        self.known(project).filter(|it| it.number == number).max_by_key(|it| it.updated)
    }

    /// Something was done with one, and its lists need not wait for the forge to say so.
    pub fn change(&mut self, project: ProjectId, number: u64, change: impl Fn(&mut Issue)) {
        let answers = self.answers.get_mut(&project).into_iter().flatten();
        let issues = answers.filter_map(|it| it.found.as_mut()).flat_map(|it| &mut it.issues);
        issues.filter(|it| it.number == number).for_each(change);
    }
}

/// What the forge was asked for, checked here once more while its answer is on its way.
fn fits(issue: &Issue, wanted: &Wanted) -> bool {
    let state = match wanted.state {
        State::Open => !issue.closed,
        State::Closed => issue.closed,
        State::All => true,
    };
    let has = |name: &String| issue.labels.iter().any(|it| it.eq_ignore_ascii_case(name));
    let assigned = wanted.assignee.as_ref().is_none_or(|it| issue.assignees.contains(it) || is_me(it));
    let said = format!("{} {} {}", issue.called(), issue.title, issue.author).to_lowercase();
    let words = wanted.words.to_lowercase();
    // Nothing says here whether somebody has to do with it.
    let part = wanted.part == Part::Everyone;
    state
        && part
        && assigned
        && wanted.labels.iter().all(has)
        && words.split_whitespace().all(|it| said.contains(it))
}

#[cfg(any(debug_assertions, test))]
impl App {
    /// What the page wants to know, for whoever answers in place of a daemon.
    pub fn asked_issues(&self) -> Vec<(ProjectId, IssuesAsked)> {
        let query = self.issue_list.wanted.query();
        let asked = |it: ProjectId| (it, IssuesAsked { query: query.clone(), most: STEP });
        self.issue_places().map(asked).collect()
    }

    pub fn open_issue_filters(&mut self) {
        self.issue_list.menus[filters::FILTERS].open();
    }
}

impl App {
    /// The page with what it showed last.
    pub fn show_issues(&mut self) {
        self.issues.viewing = None;
        if self.board != Some(Board::Issues) {
            self.show_board(Board::Issues);
        }
        // They know who the user is there.
        if self.forges.known.is_none() {
            self.ask_forges();
        }
    }

    /// The same for whoever goes there with a press: the keyboard is in the search.
    pub fn go_to_issues(&mut self, tx: &mut Tx) {
        self.show_issues();
        self.search_issues(tx);
    }

    /// The page with those of one project that are open.
    pub fn show_issues_of(&mut self, project: ProjectId) {
        let others = self.state.projects.keys().copied().filter(|it| *it != project);
        let hidden = others.collect();
        self.issue_list.search = TextEdit::new("");
        self.issue_list.wanted =
            Wanted { hidden, newest: self.issue_list.wanted.newest, ..Wanted::default() };
        self.show_issues();
        self.look_at_issues();
    }

    /// Opens an issue where the user is: on the page, or as a tab beside the chat.
    pub fn visit_issue(&mut self, project: ProjectId, number: u64) {
        match self.board {
            Some(Board::Issues) => self.view_issue(project, number),
            None if self.open.is_some() => self.show_beside(Tab::Issue(project, number)),
            _ => self.go_to_issue(project, number),
        }
    }

    /// Opens an issue on the page, wherever the window was.
    pub fn go_to_issue(&mut self, project: ProjectId, number: u64) {
        self.show_issues();
        self.view_issue(project, number);
    }

    /// The projects whose issues are in sight.
    fn issue_places(&self) -> impl Iterator<Item = ProjectId> + '_ {
        let hidden = &self.issue_list.wanted.hidden;
        overview::projects(self).into_iter().map(|it| it.id).filter(|it| !hidden.contains(it))
    }

    /// Asks for the open pull requests and issues of the project in sight if nothing was ever heard of them, so that
    /// the pages do not begin empty.
    pub fn look_at_lists_first(&mut self) {
        let Some(project) = self.project().filter(|_| self.link.is_some()) else { return };
        if !self.pull_list.knows(project) {
            self.ask_for_pulls(project, &PullQuery::open(), STEP);
        }
        if !self.issue_list.answers.contains_key(&project) {
            self.ask_for_open_issues(project);
        }
    }

    pub fn ask_for_open_issues(&mut self, project: ProjectId) {
        self.ask_for_issues(project, &Wanted::default().query(), STEP);
    }

    /// The open ones of a project, once they are known.
    pub fn open_issues(&self, project: ProjectId) -> &[Issue] {
        let query = Wanted::default().query();
        let answer = self.issue_list.of(project).iter().find(|it| it.query == query);
        answer.and_then(|it| it.found.as_ref()).map_or(&[], |it| &it.issues)
    }

    /// Asks for what is in sight.
    pub fn look_at_issues(&mut self) {
        if self.board != Some(Board::Issues) {
            return;
        }
        let query = self.issue_list.wanted.query();
        for project in self.issue_places().collect::<Vec<_>>() {
            let more = self.issue_list.more.get(&project).copied().unwrap_or(0);
            self.ask_for_issues(project, &query, STEP.saturating_mul(more + 1).min(MOST));
        }
        (self.issue_list.asked, self.issue_list.due) = ((self.clock)(), None);
    }

    fn ask_for_issues(&mut self, project: ProjectId, query: &IssueQuery, most: u16) {
        let held = self.issue_list.is_held();
        let answers = self.issue_list.answers.entry(project).or_default();
        let at = answers.iter().position(|it| it.query == *query).unwrap_or_else(|| {
            let query = query.clone();
            answers.push(Answer { query, most: 0, found: None, failed: None, asking: false, wants: 0 });
            answers.len() - 1
        });
        let answer = &mut answers[at];
        answer.wants = answer.wants.max(most);
        if !answer.asking {
            answer.asking = true;
            if let Some(link) = self.link.as_ref().filter(|_| !held) {
                link.issues(project, IssuesAsked { query: query.clone(), most: most.max(answer.most) });
            }
        }
    }

    pub fn issues_known(
        &mut self,
        project: ProjectId,
        asked: IssuesAsked,
        found: Result<IssuesFound, Failure>,
    ) {
        let answers = self.issue_list.answers.entry(project).or_default();
        let Some(at) = answers.iter().position(|it| it.query == asked.query) else { return };
        // The newest stands last, so that the oldest go first.
        let mut answer = answers.remove(at);
        (answer.asking, answer.most) = (false, asked.most);
        let wants = std::mem::take(&mut answer.wants);
        let more = wants > asked.most && found.is_ok();
        let mut new = false;
        match found {
            Ok(found) => {
                (answer.found, answer.failed) = (Some(found), None);
                new = true;
            }
            Err(failure) => answer.failed = Some(failure),
        }
        answers.push(answer);
        while answers.len() > KEPT
            && let Some(at) = answers.iter().position(|it| !it.asking)
        {
            answers.remove(at);
        }
        if new {
            self.heard_something();
        }
        if more {
            self.ask_for_issues(project, &asked.query, wants);
        }
        let mut all = self.issue_list.answers.values().flatten();
        self.issue_list.refreshing &= all.any(|it| it.asking);
    }

    /// Asks when the user stops typing, and now and then while the page is in sight.
    pub fn keep_issues(&mut self, now: Time, tx: &mut Tx) {
        if self.board != Some(Board::Issues) {
            return;
        }
        let next = self.issue_list.asked + AGAIN;
        let due = self.issue_list.due.map_or(next, |it| it.min(next));
        if due <= now {
            self.look_at_issues();
        } else {
            tx.wake_after(std::time::Duration::from_millis(due - now));
        }
    }

    pub fn want_issues(&mut self, change: impl FnOnce(&mut Wanted)) {
        self.issue_list.views.hold(&self.issue_list.wanted);
        change(&mut self.issue_list.wanted);
        if self.issue_list.search.text != self.issue_list.wanted.words {
            self.issue_list.search = TextEdit::new(&self.issue_list.wanted.words);
        }
        self.issue_list.more.clear();
        self.look_at_issues();
    }

    fn typed_issues(&mut self) {
        let words = self.issue_list.search.text.clone();
        if words != self.issue_list.wanted.words {
            self.issue_list.views.hold(&self.issue_list.wanted);
            self.issue_list.wanted.words = words;
            self.issue_list.more.clear();
            self.issue_list.due = Some((self.clock)() + PAUSE);
        }
    }

    fn refresh_issues(&mut self) {
        self.issue_list.refreshing = true;
        self.look_at_issues();
    }

    fn more_issues(&mut self, projects: &[ProjectId]) {
        for project in projects {
            *self.issue_list.more.entry(*project).or_default() += 1;
        }
        self.look_at_issues();
    }

    /// Whom and what one can filter by is asked for once the user looks at it.
    fn look_at_issue_options(&mut self) {
        let Some(link) = &self.link else { return };
        for project in self.issue_places().collect::<Vec<_>>() {
            if let std::collections::btree_map::Entry::Vacant(it) = self.issue_list.options.entry(project) {
                it.insert(None);
                link.pull_options(project);
            }
        }
    }

    pub fn issue_choices_known(&mut self, project: ProjectId, found: Option<&PullOptions>) {
        if let Some(it) = self.issue_list.options.get_mut(&project) {
            *it = Some(found.cloned().unwrap_or_default());
        }
    }

    /// Who keeps the issues of a project, as far as that is known.
    pub fn keeper(&self, project: ProjectId) -> Option<Keeper> {
        let listed = self.issue_list.known(project).map(|it| it.url.as_str()).find(|it| !it.is_empty());
        let home = self.repositories.get(&project).and_then(Option::as_ref).and_then(|it| it.home.as_deref());
        Some(Keeper::of(listed.or(home)?))
    }

    /// What the page shows of what is known.
    fn shown_issues(&self) -> Shown<'_> {
        self.issues_for(&self.issue_list.wanted, self.issue_places())
    }

    /// The same of these projects.
    fn issues_for(&self, wanted: &Wanted, projects: impl Iterator<Item = ProjectId>) -> Shown<'_> {
        let (list, query) = (&self.issue_list, wanted.query());
        let mut groups: Vec<Group> = Vec::new();
        let (mut asking, mut stale) = (false, None);
        for project in projects {
            let exact = list.of(project).iter().find(|it| it.query == query);
            let found = exact.and_then(|it| it.found.as_ref());
            let failed = exact.and_then(|it| it.failed.as_ref());
            asking |= exact.is_none_or(|it| it.asking && it.found.is_none() && it.failed.is_none());
            // A project without a forge has none, which is no failure.
            if failed.is_some_and(|it| it.reason == Some(Reason::NoForge)) {
                continue;
            }
            if found.is_some() {
                stale = stale.or(failed);
            }
            let narrowed = list.known(project).filter(|it| found.is_none() && fits(it, wanted));
            let entries = found.into_iter().flat_map(|it| &it.issues).chain(narrowed);
            let entries: Vec<_> = entries.map(|issue| Entry { project, issue }).collect();
            if found.is_none() && failed.is_none() && entries.is_empty() {
                continue;
            }
            let keeper = self.keeper(project).unwrap_or_default();
            if wanted.host.as_ref().is_some_and(|it| *it != keeper.host) {
                continue;
            }
            let at = groups.iter().position(|it| it.keeper == keeper).unwrap_or_else(|| {
                let (projects, entries, failed, more) = Default::default();
                groups.push(Group { keeper, projects, entries, failed, more });
                groups.len() - 1
            });
            let group = &mut groups[at];
            group.projects.push(project);
            group.entries.extend(entries);
            group.failed.extend(failed.filter(|_| found.is_none()).map(|it| (project, it)));
            group.more.extend(found.is_some_and(|it| it.more).then_some(project));
        }
        groups.sort_by_key(|it| (it.keeper.host.is_empty(), it.keeper.host.clone()));
        for group in &mut groups {
            // Several projects may share a repository.
            let mut seen = HashSet::new();
            group.entries.retain(|it| {
                let url = &it.issue.url;
                seen.insert(if url.is_empty() { it.issue.called() } else { url.clone() })
            });
            let at = |it: &Issue| if query.newest { it.created } else { it.updated };
            group.entries.sort_by_key(|it| (!it.issue.pinned, std::cmp::Reverse(at(it.issue))));
        }
        Shown { groups, asking, stale }
    }

    /// Whether more of these are on their way.
    fn is_loading_more(&self, projects: &[ProjectId]) -> bool {
        let query = self.issue_list.wanted.query();
        projects.iter().any(|project| {
            let wanted = STEP.saturating_mul(self.issue_list.more.get(project).copied().unwrap_or(0) + 1);
            let answer = self.issue_list.of(*project).iter().find(|it| it.query == query);
            answer.is_some_and(|it| it.asking && it.most < wanted.min(MOST))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn more_is_asked_for_although_an_answer_was_on_its_way() {
        let mut app = App::new();
        (crate::demo::SCENES.iter().find(|it| it.0 == "harbor-issues").unwrap().1)(&mut app);
        let project = app.state.projects.values().find(|it| it.name == "harbor").unwrap().id;
        let found = |more| Ok(IssuesFound { issues: Vec::new(), more });
        let last = |app: &App| {
            let it = app.issue_list.answers[&project].last().unwrap();
            (IssuesAsked { query: it.query.clone(), most: it.most }, it.asking)
        };
        app.look_at_issues();
        let few = IssuesAsked { most: STEP, ..last(&app).0 };
        app.issues_known(project, few.clone(), found(true));
        // The page asks again by itself, and then the user wants more.
        app.look_at_issues();
        app.more_issues(&[project]);
        app.issues_known(project, few.clone(), found(true));
        assert!(last(&app).1, "the rest is asked for");
        app.issues_known(project, IssuesAsked { most: 2 * STEP, ..few }, found(false));
        assert_eq!((last(&app).0.most, last(&app).1), (2 * STEP, false));
    }
}
