//! What there is to show about a thread in its row.

use std::borrow::Cow;

use crucible_proto::{
    Account, Checks, Issue, LinkKey, Linked, LinkedItem, Project, Pull, PullState, RequestKind, Terminal,
    TerminalPlace, Thread, ThreadId, Time, ToolClass,
};
use rune::Icon;

use super::layout::Part;
use crate::app::App;
use crate::others::{Reach, Thing};
use crate::overview::{self, Status, Wants};

/// So much of what a thread waits for is worth drawing.
const LINE: usize = 160;

pub struct Facts<'a> {
    /// Empty for a new one.
    pub title: &'a str,
    /// `None` for one that is not there yet.
    pub thread: Option<ThreadId>,
    pub pinned: bool,
    pub unread: bool,
    /// What it wants of the user, and in which words it says so.
    pub wants: Wants,
    pub asks: Option<Cow<'a, str>>,
    pub branch: Option<&'a str>,
    pub project: Option<&'a Project>,
    pub status: Status,
    /// Something was written in it and not sent, which its field shows if it is open.
    pub unsent: bool,
    /// It works on a computer that cannot be reached now, `true` once the connection is given up.
    pub away: Option<bool>,
    /// Its turn is over, and what still works for it brings it back to work: a subagent or another thread.
    pub expects: bool,
    /// It works until its goal is reached.
    pub goal: bool,
    /// It was put off and is back, and nobody looked at it since.
    pub woke: bool,
    /// It is the open one, or chosen together with others.
    pub lit: bool,
    pub machine: (&'static Icon, String),
    /// That is another one than this.
    pub far: bool,
    /// Since when it is as it is.
    pub since: Time,
    /// What its agent did last.
    pub step: Option<&'a str>,
    /// A program runs in a terminal of its own.
    pub terminals: bool,
    /// How many threads work for it.
    pub helpers: usize,
    /// The pull request of its branch and those it is linked to. As long as one is open, the others are only counted
    /// in `ended`.
    pub pulls: Vec<Tied>,
    pub ended: usize,
    /// The issues it is linked to, as they are known now.
    pub issues: Vec<Issue>,
    /// Whose agent works in it.
    pub account: Option<&'a Account>,
    pub now: Time,
}

/// A pull request that belongs to a thread.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Tied {
    pub number: u64,
    pub title: String,
    pub state: PullState,
    pub checks: Checks,
    /// Where it is, unless it is that of the thread's own branch.
    pub linked: Option<LinkKey>,
}

/// Whether a program runs in it, and it belongs to that thread.
pub fn of_thread(terminal: &Terminal, id: ThreadId) -> bool {
    terminal.place == TerminalPlace::Thread { thread: id } && !terminal.ended
}

impl<'a> Facts<'a> {
    pub fn of(app: &'a App, thread: &'a Thread) -> Self {
        let id = thread.id;
        let home = app.home_of(Thing::Thread(id));
        let (pulls, ended) = pulls(app, thread);
        let helps = |(of, giver): &(&_, &_)| **giver == id && app.state.active_turn(**of).is_some();
        let (status, helpers) = (overview::status(app, thread), app.tasks.iter().filter(helps).count());
        let agents = || thread.background.iter().any(|it| it.class == ToolClass::Task);
        Self {
            title: &thread.title,
            thread: Some(id),
            pinned: thread.pinned,
            unread: thread.unread,
            wants: overview::wants(app, thread),
            asks: asks(app, thread),
            branch: branch(app, thread),
            project: overview::project(app, thread),
            status,
            expects: matches!(status, Status::Idle(_)) && (helpers > 0 || agents()),
            unsent: app.open != Some(id) && app.has_unsent(id),
            away: match app.steady_reach(&home) {
                Reach::Connected => None,
                Reach::Connecting => Some(false),
                Reach::Lost(_) | Reach::Off => Some(true),
            },
            goal: crate::goal::pursued(thread),
            woke: app.open != Some(id) && overview::woke(app, thread),
            lit: app.open == Some(id) || app.list.marks.has(id) || app.is_swept(id),
            machine: (app.picture_of(&home), app.name_of(&home)),
            far: home.is_some(),
            since: overview::since(app, thread),
            step: app.list.steps.get(&id).map(String::as_str),
            terminals: app.terminals.iter().any(|it| of_thread(it, id)),
            helpers,
            pulls,
            ended,
            issues: thread.links.iter().filter_map(|it| issue(app, it.key())).collect(),
            account: app.account_of(thread),
            now: app.now,
        }
    }

    pub fn has(&self, part: Part) -> bool {
        match part {
            Part::ProjectName => self.project.is_some(),
            Part::Branch => self.branch.is_some(),
            Part::Step => self.step.is_some(),
            Part::Terminals => self.terminals,
            Part::PullRequest => !self.pulls.is_empty(),
            Part::Issues => !self.issues.is_empty(),
            Part::Agent => self.account.is_some(),
            Part::Subagents => self.helpers > 0,
            Part::Title | Part::ProjectIcon | Part::Environment | Part::Time | Part::Spacer => true,
        }
    }

    /// Whether nothing asks for a look at it, so that it steps back behind the others.
    pub fn recedes(&self) -> bool {
        !self.lit
            && !self.unsent
            && match self.status {
                Status::Working(_) => true,
                Status::Question | Status::Plan | Status::Limited | Status::Failed => false,
                Status::Idle(_) if self.expects => true,
                Status::Permission | Status::Idle(_) => !self.unread && !self.woke,
            }
    }
}

/// The branch it works on: its own, or the one its folder is on.
pub fn branch<'a>(app: &'a App, thread: &'a Thread) -> Option<&'a str> {
    let ran_on = || thread.ran_on.as_deref().filter(|_| app.has_drifted(thread));
    let shared = || app.repositories.get(&thread.project?)?.as_ref()?.branch.as_deref();
    thread.branch.as_deref().or_else(ran_on).or_else(shared)
}

/// The one of its own branch first, then those it is linked to. Those that are done count only while others are not.
fn pulls(app: &App, thread: &Thread) -> (Vec<Tied>, usize) {
    let tied = |pull: &Pull, linked| Tied {
        number: pull.number,
        title: pull.title.clone(),
        state: pull.state,
        checks: pull.checks,
        linked,
    };
    let own = app.list.pulls.get(&thread.id);
    let mut all: Vec<Tied> = own.map(|it| tied(it, None)).into_iter().collect();
    for key in thread.links.iter().map(Linked::key).filter(|it| !it.issue) {
        let twice = own.is_some_and(|it| it.number == key.number) && thread.project == Some(key.project);
        if let (false, Some(LinkedItem::Pull(it))) = (twice, app.linked_item(key)) {
            all.push(tied(&it, Some(key)));
        }
    }
    let goes_on = |it: &Tied| matches!(it.state, PullState::Open | PullState::Draft);
    if !all.iter().any(goes_on) {
        return (all, 0);
    }
    let count = all.len();
    all.retain(goes_on);
    let ended = count - all.len();
    (all, ended)
}

/// The command that waits for a yes, the question, the secret that is missing, or why the last turn failed.
fn asks<'a>(app: &'a App, thread: &Thread) -> Option<Cow<'a, str>> {
    if let Some(request) = app.state.requests_of(thread.id).next() {
        return match &request.kind {
            RequestKind::Permission { tool, title, .. } => first(title).or_else(|| first(tool)),
            RequestKind::Question { questions } => line_of(&questions.first()?.text),
            RequestKind::Secret(wish) => line_of(&wish.label),
            RequestKind::Plan { plan } => line_of(plan),
        };
    }
    line_of(app.state.turns.get(&thread.id)?.error.as_deref()?)
}

/// The first line of a command that says something.
fn first(text: &str) -> Option<Cow<'_, str>> {
    let line = text.lines().map(str::trim).find(|it| !it.is_empty())?;
    Some(cut(line).into())
}

/// The same of what an agent wrote, without the marks of Markdown in it.
fn line_of(text: &str) -> Option<Cow<'_, str>> {
    let mut lines = text.lines().filter(|it| !it.trim_start().starts_with("```"));
    let line = lines.find_map(|it| {
        let bare = it.trim_start_matches(|it: char| it.is_whitespace() || "#>*+|`-".contains(it)).trim_end();
        (!bare.is_empty()).then_some(bare)
    })?;
    let (line, marked) = (cut(line), line.contains("**") || line.contains('`'));
    Some(if marked { line.replace("**", "").replace('`', "").into() } else { line.into() })
}

fn cut(line: &str) -> &str {
    &line[..line.char_indices().nth(LINE).map_or(line.len(), |it| it.0)]
}

fn issue(app: &App, key: LinkKey) -> Option<Issue> {
    match app.linked_item(key).filter(|_| key.issue)? {
        LinkedItem::Issue(it) => Some(*it),
        LinkedItem::Pull(_) => None,
    }
}

#[cfg(test)]
mod tests {
    use super::{first, line_of};

    #[test]
    fn a_long_text_is_said_in_its_first_line() {
        assert_eq!(line_of("\n```sh\n## Move **all** of `src`  \nand more").unwrap(), "Move all of src");
        assert_eq!(line_of("--- \n\n"), None);
        assert_eq!(first("\n  `date` > now.txt\nls").unwrap(), "`date` > now.txt");
        assert_eq!(line_of(&"ä".repeat(500)).unwrap().chars().count(), super::LINE);
    }
}
