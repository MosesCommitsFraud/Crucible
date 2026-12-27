//! The current state, changed only by events.

use std::collections::{BTreeMap, BTreeSet};

use crucible_proto::{
    Background, Clearing, Command, Defaults, Delivery, Event, Idle, Item, ItemId, ItemKind, Overview,
    Project, ProjectId, Repos, Request, RequestId, Terms, Thread, ThreadId, ThreadState, Time, ToolState,
    Trees, Turn, TurnId, TurnState,
};
use serde::{Deserialize, Serialize};

use crate::Input;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct State {
    pub projects: BTreeMap<ProjectId, Project>,
    pub threads: BTreeMap<ThreadId, Thread>,
    /// The latest turn of each thread.
    pub turns: BTreeMap<ThreadId, Turn>,
    pub requests: BTreeMap<RequestId, Request>,
    /// Items that still change: running tools and unfinished thoughts.
    pub open_items: BTreeMap<ItemId, Item>,
    /// The calls of the turns under way, and of what goes on in the background, by their names.
    pub(crate) calls: BTreeMap<ThreadId, BTreeMap<String, Call>>,
    pub terms: Terms,
    pub defaults: Box<Defaults>,
    pub trees: Box<Trees>,
    pub repos: Box<Repos>,
}

/// Where a call was made.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Call {
    pub turn: TurnId,
    /// The call of the subagent that made it.
    parent: Option<String>,
}

/// A worktree of threads in which nobody works or waits.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Resting<'a> {
    pub folder: &'a str,
    pub threads: Vec<ThreadId>,
    /// When somebody last did something there.
    pub used: Time,
    /// What the user wants of it.
    pub rules: Clearing,
    /// It has rested long enough to go.
    pub due: bool,
}

/// Whether so many days are over since then. With zero they never are.
fn over(days: u32, since: Time, now: Time) -> bool {
    days > 0 && now.saturating_sub(since) >= Time::from(days) * 24 * 60 * 60 * 1000
}

/// A limit that started over longer ago than this is no reason to go on any more.
const OVERDUE: Time = 24 * 60 * 60 * 1000;
/// What an agent hears whose turn was stopped or cut off.
const GO_ON: &str = "Continue where you left off.";
/// What an agent hears that a limit stopped, or its subagents.
const AFTER_LIMIT: &str = "Continue where you left off. The usage limit that stopped you is over. If it stopped \
    subagents too, send each of them a message so that it goes on from where it stopped, instead of starting a new one.";
/// What an agent hears whose turn ended with the daemon.
const CUT_SHORT: &str = "Continue where you left off. Your last turn was cut short, so a command or other action \
    it started may have finished or may still be running. Before you repeat one that changes state, confirm it did \
    not take effect and is not still running; if you cannot tell, say so instead of repeating it.";

fn carry_on(thread: ThreadId, text: &str) -> Command {
    Command::Send { thread, text: text.into(), attachments: Vec::new(), delivery: Delivery::Queue }
}

/// A turn that ended with the daemon, and whether its agent had not even begun with it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct CutShort(pub ThreadId, pub TurnId, #[serde(default)] pub bool);

impl State {
    /// The threads' own worktrees that nobody has worked in for a while, because every thread in them is done.
    pub fn unused_worktrees(&self, now: Time) -> BTreeSet<&str> {
        let done = |it: &Thread| {
            // Settled before this was remembered, its last work has to do.
            let since = it.settled.unwrap_or(it.updated);
            it.state != ThreadState::Active
                && it.queue.is_empty()
                && it.background.is_empty()
                && over(self.terms.clean, since, now)
                && self.active_turn(it.id).is_none()
        };
        let keeps = |it: &Thread| {
            it.project.and_then(|it| self.projects.get(&it)).is_some_and(|project| project.keep_builds)
        };
        let mut unused: BTreeSet<&str> = BTreeSet::new();
        let own = self.threads.values().filter(|it| it.branch.is_some() && !keeps(it));
        unused.extend(own.map(|it| it.workdir.as_str()));
        for thread in self.threads.values().filter(|it| !done(it)) {
            unused.remove(thread.workdir.as_str());
        }
        for project in self.projects.values() {
            unused.remove(project.root.as_str());
        }
        unused
    }

    /// The threads' own worktrees that could go.
    pub fn resting_worktrees(&self, now: Time) -> Vec<Resting<'_>> {
        let passed = |days: u32, since: Time| {
            now.saturating_sub(since) >= Time::from(days).saturating_mul(24 * 60 * 60 * 1000)
        };
        let rests = |it: &Thread| {
            it.queue.is_empty()
                && it.background.is_empty()
                && it.gone.is_none()
                && self.active_turn(it.id).is_none()
                && self.requests_of(it.id).next().is_none()
                && !self.resumes(it.id).is_some_and(|it| it.1)
        };
        let mut folders: BTreeMap<&str, Vec<&Thread>> = BTreeMap::new();
        for thread in self.threads.values() {
            folders.entry(&thread.workdir).or_default().push(thread);
        }
        for project in self.projects.values() {
            folders.remove(project.root.as_str());
        }
        let own = folders
            .into_iter()
            .filter(|(_, it)| it.iter().any(|it| it.branch.is_some()) && it.iter().all(|it| rests(it)));
        let resting = own.map(|(folder, threads)| {
            let rules = self.trees.of(threads.iter().find_map(|it| it.project)).2;
            let used = threads.iter().map(|it| it.updated.max(it.revived.unwrap_or_default())).max();
            let used = used.unwrap_or_default();
            let done = threads.iter().all(|it| it.state != ThreadState::Active);
            // Settled before this was remembered, its last work has to do.
            let settled = threads.iter().map(|it| it.settled.unwrap_or(it.updated)).max().filter(|_| done);
            let due = rules.idle.is_some_and(|it| passed(it, used))
                || rules.settled.zip(settled).is_some_and(|(days, since)| passed(days, since));
            Resting { folder, threads: threads.iter().map(|it| it.id).collect(), used, rules, due }
        });
        resting.collect()
    }

    /// Whether the thread's worktree goes with it, as nobody else works there and the user wants that.
    pub fn takes_worktree(&self, thread: ThreadId) -> bool {
        self.threads.get(&thread).is_some_and(|it| {
            it.branch.is_some()
                && self.trees.of(it.project).2.deleted
                && !self.threads.values().any(|other| other.id != it.id && other.workdir == it.workdir)
        })
    }

    /// Threads that nobody needed for a long time. Never one that works, waits for the user or a message, or
    /// that the user pinned or put off until later.
    pub fn stale(&self, now: Time) -> Vec<ThreadId> {
        let stale = self.threads.values().filter(|it| {
            let used = [Some(it.updated), it.snoozed_until, it.revived].into_iter().flatten().max();
            self.rests(it) && used.is_some_and(|used| over(self.terms.settle, used, now))
        });
        stale.map(|it| it.id).collect()
    }

    /// Threads on a branch of their own that may be settled once its pull request is merged or closed. The same as
    /// for [`stale`](Self::stale), without the time.
    pub fn may_settle_by_pull(&self) -> Vec<&Thread> {
        let put_off = |it: &Thread| it.snoozed_until.is_some();
        self.threads.values().filter(|it| it.branch.is_some() && !put_off(it) && self.rests(it)).collect()
    }

    /// Whether the thread goes on by itself once the limit starts over that stopped its last turn, and when that
    /// is. `None` if no limit did, or nobody knows until when.
    pub fn resumes(&self, thread: ThreadId) -> Option<(Time, bool)> {
        let (thread, turn) = (self.threads.get(&thread)?, self.turns.get(&thread)?);
        let resets = turn.stopped_by()?.resets?;
        // One that was over before the turn failed says nothing about when it could work again.
        (resets > turn.ended.unwrap_or(turn.started)).then(|| {
            let said = thread.resumes.filter(|it| it.0 == turn.id).map(|it| it.1);
            (resets, said.unwrap_or(self.terms.resume))
        })
    }

    /// What is to be done about the threads that a limit stopped: to put them off, or to go on.
    pub fn after_limits(&self, now: Time) -> Vec<Command> {
        let mut commands = Vec::new();
        for thread in self.threads.values() {
            let Some((resets, resumes)) = self.resumes(thread.id) else { continue };
            let turn = self.turns.get(&thread.id);
            let ended = turn.and_then(|it| it.ended);
            let asked = thread.resumes.is_some_and(|it| it.1 && turn.is_some_and(|turn| turn.id == it.0));
            let away = thread.snoozed_until.is_some_and(|it| it > now);
            if thread.state != ThreadState::Active
                || thread.gone.is_some()
                || away
                || self.requests_of(thread.id).next().is_some()
            {
                continue;
            }
            if resets > now {
                // The user may have brought it back already.
                if self.terms.put_off && thread.snoozed_until.is_none() && thread.revived <= ended {
                    commands.push(Command::Snooze { thread: thread.id, until: Some(resets) });
                }
            } else if resumes && (now - resets <= OVERDUE || asked) {
                commands.push(carry_on(thread.id, AFTER_LIMIT));
            }
        }
        commands
    }

    /// Goes on with the last turn if it was stopped, cut off or ended by a limit. `None` if its agent never began,
    /// for then there is nothing to go on with.
    pub fn carry_on(&self, thread: ThreadId) -> Option<Command> {
        let (thread, turn) = (self.threads.get(&thread)?, self.turns.get(&thread)?);
        let short = matches!(turn.state, TurnState::Stopped | TurnState::Interrupted);
        let asks = self.requests_of(thread.id).next().is_some();
        let limited = turn.stopped_by().is_some();
        ((short || limited) && thread.native.is_some() && !asks)
            .then(|| carry_on(thread.id, if limited { AFTER_LIMIT } else { GO_ON }))
    }

    /// The conversations to sum up now, because their providers forget them soon.
    /// `own` is what is set for an account alone.
    pub fn to_compact(&self, now: Time, own: impl Fn(&str) -> Option<Idle>) -> Vec<Command> {
        /// It takes a while until the agent begins, and the state is only looked at now and then.
        const AHEAD: Time = 3 * 60 * 1000;
        let due = self.threads.values().filter(|it| {
            if own(&it.account).unwrap_or(self.terms.idle) != Idle::Expiring {
                return false;
            }
            let Some(turn) = self.turns.get(&it.id) else { return false };
            let usage = turn.usage.as_ref();
            let large = usage.and_then(|it| it.context).is_some_and(|it| it.used >= Idle::LEAST);
            let soon = usage.and_then(|it| it.kept).is_some_and(|it| now < it && it - now <= AHEAD);
            // With another model, nothing of it is at hand anyway.
            let same = turn.using.as_ref().is_some_and(|using| using.model == it.model);
            let rests = turn.state == TurnState::Finished && it.queue.is_empty() && it.background.is_empty();
            let here = it.state == ThreadState::Active && it.gone.is_none();
            let away = it.snoozed_until.is_some_and(|it| it > now);
            large
                && soon
                && same
                && rests
                && here
                && !away
                && !turn.compacts
                && it.side.is_none()
                && it.rewound.is_none()
                && self.requests_of(it.id).next().is_none()
        });
        due.map(|it| Command::Compact { thread: it.id, idle: true }).collect()
    }

    /// Threads whose turn just ends with the daemon, and that could go on without the user.
    pub fn cut_short(&self) -> Vec<CutShort> {
        let cut = self.turns.values().filter(|it| {
            matches!(it.state, TurnState::Starting | TurnState::Running)
                && !it.compacts
                && self.requests_of(it.thread).next().is_none()
        });
        cut.map(|it| CutShort(it.thread, it.id, it.state == TurnState::Starting)).collect()
    }

    /// What makes them go on, if nothing else happened in them since then.
    pub fn go_on(&self, cut: &[CutShort], now: Time) -> Vec<Input> {
        let same = |CutShort(thread, turn, _): &&CutShort| {
            let left = self.turns.get(thread);
            self.terms.carry_on
                && left.is_some_and(|it| it.id == *turn && it.state == TurnState::Interrupted)
                && self.threads.get(thread).is_some_and(|it| {
                    it.state == ThreadState::Active
                        && it.gone.is_none()
                        && it.snoozed_until.is_none_or(|it| it <= now)
                })
        };
        let input = |&CutShort(thread, turn, unheard): &CutShort| match unheard {
            true => Input::Again { thread, turn },
            false => Input::Command(carry_on(thread, CUT_SHORT)),
        };
        cut.iter().filter(same).map(input).collect()
    }

    /// Nothing works or waits there, and the user neither pinned it nor keeps it from settling.
    fn rests(&self, it: &Thread) -> bool {
        it.state == ThreadState::Active
            && !it.pinned
            && !it.stays
            && it.queue.is_empty()
            && self.active_turn(it.id).is_none()
            && self.requests_of(it.id).next().is_none()
    }

    pub fn new(overview: Overview) -> Self {
        Self {
            projects: overview.projects.into_iter().map(|it| (it.id, it)).collect(),
            threads: overview.threads.into_iter().map(|it| (it.id, it)).collect(),
            turns: overview.turns.into_iter().map(|it| (it.thread, it)).collect(),
            requests: overview.requests.into_iter().map(|it| (it.id, it)).collect(),
            open_items: BTreeMap::new(),
            calls: BTreeMap::new(),
            terms: overview.terms,
            defaults: overview.defaults,
            trees: overview.trees,
            repos: overview.repos,
        }
    }

    pub fn overview(&self) -> Overview {
        Overview {
            projects: self.projects.values().cloned().collect(),
            threads: self.threads.values().cloned().collect(),
            turns: self.turns.values().cloned().collect(),
            requests: self.requests.values().cloned().collect(),
            terms: self.terms,
            defaults: self.defaults.clone(),
            trees: self.trees.clone(),
            repos: self.repos.clone(),
        }
    }

    pub fn active_turn(&self, thread: ThreadId) -> Option<&Turn> {
        self.turns.get(&thread).filter(|turn| turn.state.is_active())
    }

    /// Requests of one thread, oldest first.
    pub fn requests_of(&self, thread: ThreadId) -> impl Iterator<Item = &Request> {
        self.requests.values().filter(move |request| request.thread == thread)
    }

    pub fn apply(&mut self, event: &Event) {
        match event {
            Event::Project(project) => {
                self.projects.insert(project.id, project.clone());
            }
            Event::ProjectRemoved(project) => {
                self.projects.remove(project);
            }
            Event::Terms(terms) => self.terms = *terms,
            Event::Defaults(defaults) => self.defaults.clone_from(defaults),
            Event::Trees(trees) => self.trees.clone_from(trees),
            Event::Repos(repos) => self.repos.clone_from(repos),
            Event::Thread(thread) => {
                let old = self.threads.insert(thread.id, thread.clone());
                if old.is_some_and(|it| it.background != thread.background) {
                    self.forget_calls(thread.id);
                }
            }
            Event::ThreadRemoved(thread) => {
                self.threads.remove(thread);
                self.turns.remove(thread);
                self.requests.retain(|_, it| it.thread != *thread);
                self.open_items.retain(|_, it| it.thread != *thread);
                self.calls.remove(thread);
            }
            Event::Turn(turn) => {
                self.turns.insert(turn.thread, turn.clone());
                if !turn.state.is_active() {
                    self.forget_calls(turn.thread);
                }
            }
            // The one before is only in the conversation. What cuts begins another one at once.
            Event::Cut { thread, .. } => {
                self.turns.remove(thread);
            }
            Event::Unsaid { item, .. } => {
                self.open_items.remove(item);
            }
            Event::Item(item) => {
                if let ItemKind::Tool(tool) = &item.kind {
                    let call = Call { turn: item.turn, parent: tool.parent.clone() };
                    self.calls.entry(item.thread).or_default().insert(tool.call.clone(), call);
                }
                if is_open(&item.kind) || item.unread() {
                    self.open_items.insert(item.id, item.clone());
                } else {
                    self.open_items.remove(&item.id);
                }
            }
            Event::Append { item, text, .. } => {
                if let Some(item) = self.open_items.get_mut(item) {
                    append(&mut item.kind, text);
                }
            }
            Event::RequestOpened(request) => {
                self.requests.insert(request.id, request.clone());
            }
            Event::RequestClosed { request, .. } => {
                self.requests.remove(request);
            }
        }
    }

    /// Whether this call, or one that it was made for, goes on in the background.
    pub(crate) fn goes_on(&self, thread: ThreadId, background: &[Background], call: &str) -> bool {
        let calls = self.calls.get(&thread);
        let above = |it: &&str| calls?.get(*it)?.parent.as_deref();
        // No agent lets its subagents go deeper, and a circle must not hold it up.
        let mut chain = std::iter::successors(Some(call), above).take(64);
        chain.any(|it| background.iter().any(|task| task.call.as_deref() == Some(it)))
    }

    /// The turn of a subagent that works in the background, if this is something it does or says.
    pub(crate) fn turn_of_helper(&self, thread: &Thread, kind: &ItemKind) -> Option<TurnId> {
        let parent = parent(kind).filter(|it| self.goes_on(thread.id, &thread.background, it))?;
        Some(self.calls.get(&thread.id)?.get(parent)?.turn)
    }

    /// Nothing more is told of calls whose turn is over, unless they go on.
    fn forget_calls(&mut self, thread: ThreadId) {
        let active = self.active_turn(thread).map(|it| it.id);
        let background = self.threads.get(&thread).map_or(&[][..], |it| &it.background);
        let Some(calls) = self.calls.get(&thread) else { return };
        let stays =
            |(call, it): &(&String, &Call)| Some(it.turn) == active || self.goes_on(thread, background, call);
        let left: BTreeMap<_, _> =
            calls.iter().filter(stays).map(|it| (it.0.clone(), it.1.clone())).collect();
        if left.is_empty() {
            self.calls.remove(&thread);
        } else {
            self.calls.insert(thread, left);
        }
    }

    /// Turns a provider still owned when the daemon went away.
    pub(crate) fn active_threads(&self) -> Vec<ThreadId> {
        self.turns.values().filter(|turn| turn.state.is_active()).map(|turn| turn.thread).collect()
    }
}

/// The call of the subagent that did or said this.
pub(crate) fn parent(kind: &ItemKind) -> Option<&str> {
    match kind {
        ItemKind::Tool(tool) => tool.parent.as_deref(),
        ItemKind::Said { parent, .. } => Some(parent),
        _ => None,
    }
}

/// Whether the item can still change on its own.
pub(crate) fn is_open(kind: &ItemKind) -> bool {
    match kind {
        ItemKind::Tool(tool) => tool.state == ToolState::Running,
        ItemKind::Thinking { done, .. } => !done,
        ItemKind::Retry(retry) => retry.state == ToolState::Running,
        ItemKind::Flow(flow) => flow.state == ToolState::Running,
        _ => false,
    }
}

/// Adds streamed text to an item, the same way in the daemon, its store and every client.
pub fn append(kind: &mut ItemKind, more: &str) {
    match kind {
        ItemKind::Text { text } | ItemKind::Thinking { text, .. } => text.push_str(more),
        ItemKind::Tool(tool) => tool.output.push_str(more),
        ItemKind::User { .. }
        | ItemKind::Said { .. }
        | ItemKind::Notice { .. }
        | ItemKind::Page(_)
        | ItemKind::Retry(_)
        | ItemKind::Flow(_)
        | ItemKind::Unknown => {}
    }
}

/// The item as it stays when its turn ended in `state`.
pub(crate) fn closed(mut item: Item, state: TurnState, now: Time) -> Item {
    item.ended = Some(now);
    match &mut item.kind {
        ItemKind::Tool(tool) if state == TurnState::Finished => tool.state = ToolState::Done,
        ItemKind::Tool(tool) => tool.state = ToolState::Cancelled,
        ItemKind::Thinking { done, .. } => *done = true,
        ItemKind::Retry(retry) => {
            retry.state = match state {
                TurnState::Finished => ToolState::Done,
                TurnState::Failed => ToolState::Failed,
                _ => ToolState::Cancelled,
            }
        }
        ItemKind::Flow(flow) => flow.end(ToolState::Cancelled, Some(now)),
        _ => {}
    }
    item
}
