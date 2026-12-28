//! The pull requests of all projects on a page of their own.
//!
//! Each project's repository is asked apart, for what the filters and the search want. While an answer is on its way,
//! what is known already is narrowed here, so that the list never goes empty in between.

use std::collections::{BTreeMap, HashMap, HashSet};

use crucible_kit::Look;
use crucible_proto::{
    Failure, LinkKey, ProjectId, Pull, PullOptions, PullQuery, PullTraits, Reason, Suggest, Time,
};
use rune::{TextEdit, Tx};
use rune_kit::MenuState;
use serde::{Deserialize, Serialize};

use crate::app::App;
use crate::heard::{ANSWERS, LINES};
use crate::issue_list::keeper;
use crate::link::{PullsAsked, PullsFound};
use crate::others::Thing;
use crate::overview;
use crate::settled::Machine;
use crate::tabs::Tab;
use crate::views::{Said, Viewed, Views};
use crate::way::Board;

mod beside;
pub mod filters;
pub mod graph;
pub mod hints;
pub mod need;
pub mod order;
pub mod page;
mod query;
pub mod quick;
pub mod row;
mod sweep;

pub use beside::{PULLS_BESIDE, beside};
use order::{Entry, Group, Part, Sort};
pub use order::{State, place};
pub use page::{above, at_end, page};
use query::Asked;

/// How many of each project are asked for at first, how many more then, and how many at most.
const STEP: u16 = 50;
const MOST: u16 = 500;
/// How long the user has to stop typing before the forge is asked.
const PAUSE: Time = 300;
/// How often what is in sight is asked for again.
const AGAIN: Time = 2 * 60_000;
/// How many answers to other questions are kept of each project.
const KEPT: usize = 8;

/// What the page shows, and what a saved view brings back.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Wanted {
    pub words: String,
    pub state: State,
    pub part: Part,
    pub traits: PullTraits,
    pub project: Option<ProjectId>,
    pub machine: Machine,
    pub host: Option<String>,
    pub sort: Sort,
    /// The graph of one project stands in place of the list.
    pub graph: bool,
}

impl Wanted {
    /// What was typed counts more than what was chosen in the menu.
    fn asked(&self) -> Asked {
        let Asked { words, traits: typed } = query::read(&self.words);
        let chosen = self.traits.clone();
        let both = |mut one: Vec<Vec<String>>, other: Vec<Vec<String>>| {
            one.extend(other);
            one
        };
        let traits = PullTraits {
            draft: typed.draft.or(chosen.draft),
            review: typed.review.or(chosen.review),
            passing: typed.passing.or(chosen.passing),
            author: typed.author.or(chosen.author),
            labels: both(typed.labels, chosen.labels),
            without: typed.without,
        };
        Asked { words, traits }
    }

    /// What the forge is asked for: without the words, and with them if there are any.
    fn searches(&self) -> (PullQuery, Option<PullQuery>) {
        let Asked { words, traits } = self.asked();
        let (which, role) = (self.state.which(), self.part.role());
        let whole = PullQuery { which, role, traits, ..PullQuery::default() };
        let found = (!words.is_empty()).then(|| PullQuery { words, ..whole.clone() });
        (whole, found)
    }

    /// Whether it leaves something out.
    fn is_narrowed(&self) -> bool {
        self.filters() > 0 || self.part != Part::All
    }

    /// How many filters are set. Whose they are stands beside the search.
    fn filters(&self) -> usize {
        let set = [
            self.state != State::Open,
            self.host.is_some(),
            self.machine != Machine::Any,
            self.project.is_some(),
            self.traits.draft.is_some(),
            self.traits.review.is_some(),
            self.traits.passing.is_some(),
            self.traits.author.is_some(),
        ];
        set.into_iter().filter(|it| *it).count() + self.traits.labels.iter().flatten().count()
    }
}

impl Viewed for Wanted {
    const KEY: &'static str = "pull-views";

    fn views(app: &App) -> &Views<Self> {
        &app.pull_list.views
    }

    fn views_mut(app: &mut App) -> &mut Views<Self> {
        &mut app.pull_list.views
    }

    fn now(app: &App) -> &Self {
        &app.pull_list.wanted
    }

    fn show(self, app: &mut App) {
        app.want_pulls(|wanted| *wanted = self);
    }

    fn said(look: &Look) -> Said {
        let texts = look.texts;
        Said {
            all: texts.saved_pull_views,
            save: texts.save_pull_view,
            rename: texts.rename_pull_view,
            example: texts.example_pull_view,
        }
    }

    fn suggestion(&self, look: &Look) -> &'static str {
        if self.part == Part::Reviewing { look.texts.example_pull_view } else { "" }
    }
}

/// How long a link waits for the projects to say where they come from.
const PATIENCE: Time = 2_000;

/// What one project answered to one question.
struct Answer {
    query: PullQuery,
    most: u16,
    found: Option<PullsFound>,
    failed: Option<Failure>,
    asking: bool,
    /// More than what is on its way were asked for meanwhile, so many.
    wants: u16,
}

/// A link that may lead to a pull request here, which shows once the projects say where they come from.
struct Following {
    address: String,
    asked: Vec<ProjectId>,
    until: Time,
}

#[derive(Default)]
pub struct PullList {
    following: Option<Following>,
    pub search: TextEdit,
    pub wanted: Wanted,
    pub views: Views<Wanted>,
    answers: HashMap<ProjectId, Vec<Answer>>,
    /// How many times more were asked for.
    more: u16,
    /// When what was typed is asked for.
    due: Option<Time>,
    /// When what is in sight was asked for last.
    asked: Time,
    /// The user wants to know what is new, and the answers are on their way.
    refreshing: bool,
    menus: [MenuState; 6],
    /// Which part of the filters is open beside its line, and what is looked for in it.
    part: Option<&'static str>,
    part_search: TextEdit,
    /// What the forge is searched for with that.
    part_of: Option<Suggest>,
    /// Whom and what the forge offers to filter by, once it was asked.
    options: BTreeMap<ProjectId, Option<PullOptions>>,
    /// The list was scrolled, so that the bar above it holds what matters most.
    pub scrolled: bool,
    /// The search is open in that bar.
    searching: bool,
    /// The groups whose lines are out of sight.
    folded: HashSet<order::Kind>,
    pub quick: quick::Quick,
}

/// What the page has to show.
struct Shown<'a> {
    groups: Vec<Group<'a>>,
    /// Some answers are still on their way.
    asking: bool,
    more: bool,
    failed: Option<&'a Failure>,
}

impl PullList {
    /// What the next window goes on with: the last answers of each project, but none to what was searched for.
    pub fn kept(&self) -> Vec<(ProjectId, PullQuery, Vec<Pull>, bool)> {
        let of = |(project, answers): (&ProjectId, &Vec<Answer>)| {
            let whole = answers.iter().rev().filter(|it| it.query.words.is_empty());
            let known = whole.filter_map(|it| Some((*project, it.query.clone(), it.found.as_ref()?)));
            let cut = |(project, query, found): (_, _, &PullsFound)| {
                let some: Vec<_> = found.pulls.iter().take(LINES).cloned().collect();
                let more = found.more || found.pulls.len() > LINES;
                (project, query, some, more)
            };
            known.take(ANSWERS).map(cut).collect::<Vec<_>>()
        };
        self.answers.iter().flat_map(of).collect()
    }

    pub fn recall(&mut self, kept: Vec<(ProjectId, PullQuery, Vec<Pull>, bool)>) {
        // The newest stands last.
        for (project, query, pulls, more) in kept.into_iter().rev() {
            let found = Some(PullsFound { pulls, more });
            let answer = Answer { query, most: 0, found, failed: None, asking: false, wants: 0 };
            self.answers.entry(project).or_default().push(answer);
        }
    }

    /// Whether anything was asked about the project, whatever came of it.
    pub fn knows(&self, project: ProjectId) -> bool {
        self.answers.contains_key(&project)
    }

    fn answer(&self, project: ProjectId, query: &PullQuery) -> Option<&Answer> {
        self.answers.get(&project)?.iter().find(|it| it.query == *query)
    }

    /// What is known of a pull request, as it was last seen.
    pub fn pull(&self, project: ProjectId, number: u64) -> Option<&Pull> {
        let found = self.answers.get(&project)?.iter().filter_map(|it| it.found.as_ref());
        found.flat_map(|it| &it.pulls).filter(|it| it.number == number).max_by_key(|it| it.updated)
    }

    /// Those of a project that wait, once they are known.
    pub fn waiting(&self, project: ProjectId) -> Option<&[Pull]> {
        Some(&self.answer(project, &PullQuery::open())?.found.as_ref()?.pulls)
    }

    /// Something was done with one, and its lists need not wait for the forge to say so.
    pub fn change(&mut self, project: ProjectId, number: u64, change: impl Fn(&mut Pull)) {
        let answers = self.answers.get_mut(&project).into_iter().flatten();
        let pulls = answers.filter_map(|it| it.found.as_mut()).flat_map(|it| &mut it.pulls);
        pulls.filter(|it| it.number == number).for_each(change);
    }
}

#[cfg(any(debug_assertions, test))]
impl PullList {
    pub fn open_filters(&mut self) {
        self.menus[filters::FILTERS].open();
    }
}

#[cfg(any(debug_assertions, test))]
impl App {
    /// What the page wants to know, for whoever answers in place of a daemon.
    pub fn asked_pulls(&self) -> Vec<(ProjectId, PullsAsked)> {
        let (whole, found) = self.pull_list.wanted.searches();
        let queries: Vec<_> = std::iter::once(whole).chain(found).collect();
        let of = |it: ProjectId| queries.iter().map(move |query| (it, query.clone()));
        let all = self.pull_places().flat_map(of);
        all.map(|(it, query)| (it, PullsAsked { query, most: STEP })).collect()
    }
}

impl App {
    /// The page with what it showed last.
    pub fn show_pulls(&mut self) {
        self.pulls.viewing = None;
        if self.board != Some(Board::Pulls) {
            self.show_board(Board::Pulls);
        }
    }

    /// The same for whoever goes there with a press: the keyboard is in the search.
    pub fn go_to_pulls(&mut self, tx: &mut Tx) {
        self.show_pulls();
        self.search_pulls(tx);
    }

    /// The page with those of one project that wait.
    pub fn show_pulls_of(&mut self, project: ProjectId) {
        self.pull_list.search = TextEdit::new("");
        let before = &self.pull_list.wanted;
        self.pull_list.wanted =
            Wanted { project: Some(project), sort: before.sort, graph: before.graph, ..Wanted::default() };
        self.show_pulls();
        self.look_at_pulls();
    }

    /// Opens a pull request where the user is: on the page, or as a tab beside the chat.
    pub fn visit_pull(&mut self, project: ProjectId, number: u64) {
        match self.board {
            Some(Board::Pulls) => self.view_pull(project, number),
            None if self.open.is_some() => self.show_beside(Tab::Pull(project, number)),
            _ => self.go_to_pull(project, number),
        }
    }

    /// Opens a pull request on the page, wherever the window was.
    pub fn go_to_pull(&mut self, project: ProjectId, number: u64) {
        self.show_pulls();
        self.view_pull(project, number);
    }

    /// The projects whose pull requests are in sight.
    pub fn pull_places(&self) -> impl Iterator<Item = ProjectId> + '_ {
        let wanted = &self.pull_list.wanted;
        let on = |it: ProjectId| match (&wanted.machine, self.machine_of(Thing::Project(it))) {
            (Machine::Any, _) | (Machine::Here, None) => true,
            (Machine::Other(wanted), Some(other)) => wanted == other,
            _ => false,
        };
        let all = overview::projects(self).into_iter().map(|it| it.id);
        all.filter(move |it| wanted.project.is_none_or(|wanted| wanted == *it) && on(*it))
    }

    /// Asks for what is in sight.
    pub fn look_at_pulls(&mut self) {
        if self.board != Some(Board::Pulls) {
            return;
        }
        if self.pull_list.wanted.graph {
            (self.pull_list.asked, self.pull_list.due) = ((self.clock)(), None);
            return self.look_at_pull_graph();
        }
        let (whole, found) = self.pull_list.wanted.searches();
        let most = (STEP * (self.pull_list.more + 1)).min(MOST);
        for project in self.pull_places().collect::<Vec<_>>() {
            for query in std::iter::once(&whole).chain(&found) {
                self.ask_for_pulls(project, query, most);
            }
        }
        (self.pull_list.asked, self.pull_list.due) = ((self.clock)(), None);
    }

    pub fn ask_for_pulls(&mut self, project: ProjectId, query: &PullQuery, most: u16) {
        let answers = self.pull_list.answers.entry(project).or_default();
        let at = answers.iter().position(|it| it.query == *query).unwrap_or_else(|| {
            let query = query.clone();
            answers.push(Answer { query, most: 0, found: None, failed: None, asking: false, wants: 0 });
            answers.len() - 1
        });
        let answer = &mut answers[at];
        answer.wants = answer.wants.max(most);
        if !answer.asking {
            answer.asking = true;
            if let Some(link) = &self.link {
                link.pulls(project, PullsAsked { query: query.clone(), most: most.max(answer.most) });
            }
        }
    }

    pub fn ask_for_open_pulls(&mut self, project: ProjectId) {
        self.ask_for_pulls(project, &PullQuery::open(), STEP);
    }

    /// For the palette: asks for those that wait in the project in sight, unless they are known or asked for.
    pub fn look_at_waiting_pulls(&mut self) {
        let Some(project) = self.project() else { return };
        let open = PullQuery::open();
        if self.pull_list.answer(project, &open).is_none_or(|it| it.failed.is_some()) {
            self.ask_for_pulls(project, &open, STEP);
        }
    }

    /// Those that wait in the project in sight, once they are known.
    pub fn waiting_pulls(&self) -> &[Pull] {
        self.project().and_then(|it| self.pull_list.waiting(it)).unwrap_or_default()
    }

    pub fn pulls_known(&mut self, project: ProjectId, asked: PullsAsked, found: Result<PullsFound, Failure>) {
        let answers = self.pull_list.answers.entry(project).or_default();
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
            && let Some(at) = answers.iter().position(|it| !it.asking && it.query != PullQuery::open())
        {
            answers.remove(at);
        }
        if new {
            self.heard_something();
        }
        if more {
            self.ask_for_pulls(project, &asked.query, wants);
        }
        let mut all = self.pull_list.answers.values().flatten();
        self.pull_list.refreshing &= all.any(|it| it.asking);
    }

    /// Asks when the user stops typing, and now and then while the page is in sight.
    pub fn keep_pulls(&mut self, now: Time, tx: &mut Tx) {
        self.keep_following(now, tx);
        if self.board != Some(Board::Pulls) {
            return;
        }
        let next = self.pull_list.asked + AGAIN;
        let due = self.pull_list.due.map_or(next, |it| it.min(next));
        if due <= now {
            self.look_at_pulls();
        } else {
            tx.wake_after(std::time::Duration::from_millis(due - now));
        }
    }

    pub fn want_pulls(&mut self, change: impl FnOnce(&mut Wanted)) {
        self.pull_list.views.hold(&self.pull_list.wanted);
        change(&mut self.pull_list.wanted);
        if self.pull_list.search.text != self.pull_list.wanted.words {
            self.pull_list.search = TextEdit::new(&self.pull_list.wanted.words);
        }
        self.pull_list.more = 0;
        self.look_at_pulls();
    }

    fn typed_pulls(&mut self) {
        let words = self.pull_list.search.text.clone();
        if words != self.pull_list.wanted.words {
            self.pull_list.views.hold(&self.pull_list.wanted);
            self.pull_list.wanted.words = words;
            (self.pull_list.more, self.pull_list.due) = (0, Some((self.clock)() + PAUSE));
        }
    }

    pub fn refresh_pulls(&mut self) {
        self.pull_list.refreshing = true;
        self.look_at_pulls();
    }

    fn more_pulls(&mut self) {
        self.pull_list.more += 1;
        self.look_at_pulls();
    }

    /// Whom and what one can filter by is asked for once the user looks at it.
    fn look_at_pull_options(&mut self) {
        let Some(link) = &self.link else { return };
        for project in self.pull_places().collect::<Vec<_>>() {
            if let std::collections::btree_map::Entry::Vacant(it) = self.pull_list.options.entry(project) {
                it.insert(None);
                link.pull_options(project);
            }
        }
    }

    pub fn pull_choices_known(&mut self, project: ProjectId, found: Option<&PullOptions>) {
        if let Some(it) = self.pull_list.options.get_mut(&project) {
            *it = Some(found.cloned().unwrap_or_default());
        }
    }

    /// What the page shows of what is known.
    fn shown_pulls(&self) -> Shown<'_> {
        self.pulls_for(&self.pull_list.wanted, self.pull_places(), self.pull_list.more)
    }

    pub fn pull_entry<'a>(&self, project: ProjectId, pull: &'a Pull) -> Entry<'a> {
        Entry { project, pull, queued: self.merges.goes_on((project, pull.number)) }
    }

    /// The same of these projects, after more were asked for so many times.
    fn pulls_for(&self, wanted: &Wanted, projects: impl Iterator<Item = ProjectId>, times: u16) -> Shown<'_> {
        let list = &self.pull_list;
        let (whole, with_words) = wanted.searches();
        let Asked { words, traits } = wanted.asked();
        let host = |pull: &Pull| {
            wanted.host.as_deref().is_none_or(|it| order::place(&pull.url).0.eq_ignore_ascii_case(it))
        };
        let fits = |pull: &&Pull| order::fits(pull, wanted.state, wanted.part, &traits) && host(pull);
        let mut entries = Vec::new();
        let (mut asking, mut more, mut failed) = (false, false, None);
        for project in projects {
            let answers = list.answers.get(&project).map_or(&[][..], Vec::as_slice);
            let exact = answers.iter().find(|it| it.query == whole);
            // Until its answer is there, all that is known already is narrowed.
            let answered = exact.is_some_and(|it| it.found.is_some());
            let known = answers.iter().rev().filter(|it| !answered || it.query == whole);
            let known = known.filter_map(|it| it.found.as_ref()).flat_map(|it| &it.pulls);
            let known = known.filter(fits).filter(|it| order::has_words(it, &words));
            // The forge also looks into what the list does not show.
            let found = with_words.as_ref().and_then(|search| answers.iter().find(|it| it.query == *search));
            let theirs = found.and_then(|it| it.found.as_ref()).map_or(&[][..], |it| &it.pulls);
            let both = theirs.iter().filter(fits).chain(known);
            entries.extend(both.map(|pull| self.pull_entry(project, pull)));
            for it in exact.into_iter().chain(found) {
                asking |= it.asking && (it.found.is_none() || times > 0 && it.most < STEP * (times + 1));
                // A project without a forge has none, which is no failure.
                failed = failed.or(it.failed.as_ref().filter(|it| it.reason != Some(Reason::NoForge)));
            }
            let last = found.or(exact);
            more |= last.and_then(|it| it.found.as_ref()).is_some_and(|it| it.more);
            asking |= last.is_none() && self.link.is_some();
        }
        let groups = order::grouped(entries, wanted.part, wanted.sort, &words);
        Shown { groups, asking, more, failed }
    }

    /// All that is known of the projects in sight, to filter by.
    pub fn known_pulls(&self) -> impl Iterator<Item = &Pull> {
        let mut seen = HashSet::new();
        let answers = self.pull_places().filter_map(|it| self.pull_list.answers.get(&it)).flatten();
        let pulls = answers.filter_map(|it| it.found.as_ref()).flat_map(|it| &it.pulls);
        pulls.filter(move |it| seen.insert(it.url.as_str()))
    }

    /// Whether its repository is nowhere that has pull requests.
    fn has_no_pulls(&self, project: ProjectId) -> bool {
        self.no_pulls_of(project).is_some_and(|it| it.reason == Some(Reason::NoForge))
    }

    /// Why a project has none to show, if it has a reason.
    pub fn no_pulls_of(&self, project: ProjectId) -> Option<&Failure> {
        let answers = self.pull_list.answers.get(&project)?;
        answers.last().and_then(|it| it.failed.as_ref())
    }

    /// Opens an issue of a project here, a pull request if the user likes that, and all else where links open.
    pub fn follow_address(&mut self, address: String, tx: &mut Tx) {
        let pull = self.settings.opens_pulls && order::number(&address).is_some();
        let ours = pull || keeper::number(&address).is_some();
        // Where a project comes from is known only once somebody looked at it.
        let unknown: Vec<_> = self.state.projects.keys().copied().collect();
        let unknown = unknown.into_iter().filter(|it| ours && !self.repositories.contains_key(it));
        let asked: Vec<_> = unknown.collect();
        if let Some(link) = &self.link {
            asked.iter().for_each(|it| link.repository(*it));
        }
        self.pull_list.following = Some(Following { address, asked, until: (self.clock)() + PATIENCE });
        self.keep_following((self.clock)(), tx);
    }

    fn keep_following(&mut self, now: Time, tx: &mut Tx) {
        let Some(following) = self.pull_list.following.take() else { return };
        let found = self.settings.opens_pulls.then(|| self.pull_at(&following.address)).flatten();
        let waits = following.asked.iter().any(|it| !self.repositories.contains_key(it));
        if let Some((project, number)) = found {
            self.visit_pull(project, number);
        } else if let Some((project, number)) = self.issue_at(&following.address) {
            self.visit_issue(project, number);
        } else if self.link.is_some() && waits && now < following.until {
            tx.wake_after(std::time::Duration::from_millis(following.until - now));
            self.pull_list.following = Some(following);
        } else {
            self.open_web(following.address, tx);
        }
    }

    /// Opens an address beside the chat, if the user likes that, else in the system's browser.
    fn open_web(&mut self, address: String, tx: &mut Tx) {
        let web = ["http://", "https://"]
            .iter()
            .any(|it| address.get(..it.len()).is_some_and(|start| start.eq_ignore_ascii_case(it)));
        if web && self.settings.browsing.links_inside && self.thread().is_some() {
            self.open_in_browser(address, tx);
        } else {
            self.open_outside(&address, tx);
        }
    }

    /// The first project here whose repository a pull request on the web is in, and its number.
    pub fn pull_at(&self, address: &str) -> Option<(ProjectId, u64)> {
        Some((self.project_at(place(address))?, order::number(address)?))
    }

    /// The same of an issue.
    fn issue_at(&self, address: &str) -> Option<(ProjectId, u64)> {
        let number = keeper::number(address)?;
        Some((self.project_at(keeper::place(address))?, number))
    }

    /// The pull request or the issue behind an address, if a project here has its repository.
    pub fn link_at(&self, address: &str) -> Option<LinkKey> {
        let pull = self.pull_at(address).map(|(project, number)| LinkKey { project, issue: false, number });
        pull.or_else(|| {
            let (project, number) = self.issue_at(address)?;
            Some(LinkKey { project, issue: true, number })
        })
    }

    /// The first project here with this repository on this host.
    pub fn project_at(&self, place: (&str, &str)) -> Option<ProjectId> {
        let same = |(host, repository): (&str, &str)| {
            host.eq_ignore_ascii_case(place.0) && repository.eq_ignore_ascii_case(place.1)
        };
        let home = |it: ProjectId| {
            let known = self.repositories.get(&it).and_then(Option::as_ref);
            known.and_then(|it| it.home.as_deref()).and_then(|it| it.split_once('/')).is_some_and(same)
        };
        let listed = |it: ProjectId| {
            let answers = self.pull_list.answers.get(&it).into_iter().flatten();
            let mut pulls = answers.filter_map(|it| it.found.as_ref()).flat_map(|it| &it.pulls);
            pulls.any(|it| same(order::place(&it.url)))
        };
        let mut projects = overview::projects(self).into_iter().map(|it| it.id);
        projects.find(|it| home(*it) || listed(*it))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn more_is_asked_for_although_an_answer_was_on_its_way() {
        let mut app = App::new();
        (crate::demo::SCENES.iter().find(|it| it.0 == "harbor-pulls-page").unwrap().1)(&mut app);
        let project = app.state.projects.values().find(|it| it.name == "harbor").unwrap().id;
        let found = |more| Ok(PullsFound { pulls: Vec::new(), more });
        let last = |app: &App| {
            let it = app.pull_list.answers[&project].last().unwrap();
            (PullsAsked { query: it.query.clone(), most: it.most }, it.asking)
        };
        app.look_at_pulls();
        let few = PullsAsked { most: STEP, ..last(&app).0 };
        app.pulls_known(project, few.clone(), found(true));
        // The page asks again by itself, and then the user wants more.
        app.look_at_pulls();
        app.more_pulls();
        app.pulls_known(project, few.clone(), found(true));
        assert!(last(&app).1, "the rest is asked for");
        app.pulls_known(project, PullsAsked { most: 2 * STEP, ..few }, found(false));
        assert_eq!((last(&app).0.most, last(&app).1), (2 * STEP, false));
    }
}
