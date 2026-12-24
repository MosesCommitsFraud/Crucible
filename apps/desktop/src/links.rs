//! The pull requests and issues that threads are linked to.
//!
//! A thread keeps its links as they were seen last. Here they are asked for again while they are in sight.

use std::collections::{BTreeMap, BTreeSet};

use crucible_kit::Texts;
use crucible_proto::{
    Command, Failure, IssueDetail, LinkKey, Linked, LinkedItem, ProjectId, Pull, PullDetail, PullState,
    Reason, Thread, ThreadId, ThreadState, Time,
};
use rune::{PointerPress, Tx};

mod dialog;
mod panel;

pub use dialog::{Linking, dialog};
pub use panel::{menu, panel};

use crate::app::App;
use crate::others::Thing;
use crate::overview;
use crate::palette::View;
use crate::tabs::Tab;

/// How often those in sight are asked for again, and how many at once.
const AGAIN: Time = 2 * 60_000;
/// The same while only the list of threads shows how they stand.
const SELDOM: Time = 10 * 60_000;
const ASKED: usize = 20;

#[derive(Default)]
pub struct Links {
    /// Whose menu is open, and where.
    menu: Option<(LinkKey, PointerPress)>,
    /// The one that is linked by its address or its number.
    pub linking: Option<Linking>,
    /// The thread whose links were asked for last, and when.
    asked: Option<(ThreadId, Time)>,
    waits: BTreeSet<LinkKey>,
    /// What a thread is linked to once it is known.
    wanted: Vec<(ThreadId, LinkKey)>,
    /// The threads whose card shows all pull requests, or all issues if `true`.
    pub spread: BTreeSet<(ThreadId, bool)>,
    /// Where the buttons for more stand in the window.
    places: BTreeMap<LinkKey, [f32; 4]>,
    /// When the last of them was answered.
    synced: Option<Time>,
    /// Issues that an agent was told about in words that are not sent yet, each with its first line.
    told: Vec<(String, ProjectId, LinkedItem)>,
}

/// Whether both say the same about it. Some of what a list says of a pull request its own page does not.
fn same(a: &LinkedItem, b: &LinkedItem) -> bool {
    match (a, b) {
        (LinkedItem::Pull(a), LinkedItem::Pull(b)) => {
            let bare = |it: &Pull| Pull { mine: false, asked: false, private: false, ..it.clone() };
            bare(a) == bare(b)
        }
        _ => a == b,
    }
}

impl App {
    /// The threads linked to it, the last used first.
    pub fn threads_linked(&self, key: LinkKey) -> Vec<&Thread> {
        let linked =
            |it: &&Thread| it.state != ThreadState::Archived && it.links.iter().any(|link| link.key() == key);
        let mut threads: Vec<_> = self.state.threads.values().filter(linked).collect();
        threads.sort_by_key(|it| std::cmp::Reverse(it.updated));
        threads
    }

    pub fn is_linked(&self, thread: ThreadId, key: LinkKey) -> bool {
        self.state.threads.get(&thread).is_some_and(|it| it.links.iter().any(|link| link.key() == key))
    }

    /// Whether a thread can be linked to something in this project: both are on the same computer.
    pub fn can_link(&self, thread: ThreadId, project: ProjectId) -> bool {
        self.home_of(Thing::Thread(thread)) == self.home_of(Thing::Project(project))
    }

    /// What is known of it now, or else when it was linked.
    pub fn linked_item(&self, key: LinkKey) -> Option<LinkedItem> {
        let LinkKey { project, issue, number } = key;
        let known = if issue {
            self.known_issue(project, number).map(|it| LinkedItem::Issue(Box::new(it.clone())))
        } else {
            self.known_pull(project, number).map(|it| LinkedItem::Pull(Box::new(it.clone())))
        };
        known.or_else(|| self.kept_link(key).map(|it| it.item.clone()))
    }

    pub fn kept_link(&self, key: LinkKey) -> Option<&Linked> {
        self.state.threads.values().flat_map(|it| &it.links).find(|it| it.key() == key)
    }

    pub fn link_thread(&self, thread: ThreadId, key: LinkKey) {
        if let Some(item) = self.linked_item(key) {
            self.run(Command::Link { thread, project: key.project, item });
        }
    }

    /// The same for one that may not be known here yet.
    pub fn link_unseen(&mut self, thread: ThreadId, key: LinkKey) {
        if self.linked_item(key).is_some() {
            self.link_thread(thread, key);
        } else if let Some(link) = &self.link {
            if key.issue {
                link.issue_detail(key.project, key.number);
            } else {
                link.pull_detail(key.project, key.number);
            }
            self.links.wanted.push((thread, key));
        }
    }

    fn wanted_known(&mut self, key: LinkKey, found: Result<LinkedItem, &Failure>) {
        let wanted = std::mem::take(&mut self.links.wanted);
        let (these, others): (Vec<_>, Vec<_>) = wanted.into_iter().partition(|it| it.1 == key);
        self.links.wanted = others;
        match found {
            Ok(item) => these.into_iter().for_each(|(thread, _)| {
                self.run(Command::Link { thread, project: key.project, item: item.clone() });
            }),
            Err(failure) if !these.is_empty() => self.problem = Some(failure.clone()),
            Err(_) => {}
        }
    }

    pub fn unlink_thread(&self, thread: ThreadId, link: LinkKey) {
        self.run(Command::Unlink { thread, link });
    }

    /// Links what is in sight to the chat beside it, or takes the link away. Without a chat it asks for a thread.
    pub fn toggle_link(&mut self, key: LinkKey, tx: &mut Tx) {
        match self.open.filter(|_| self.board.is_none()) {
            Some(thread) if self.is_linked(thread, key) => self.unlink_thread(thread, key),
            Some(thread) => self.link_thread(thread, key),
            None => self.open_palette(Some(View::LinkTo(key)), tx),
        }
    }

    /// What the button for that says.
    pub fn link_words(&self, key: LinkKey, texts: &'static Texts) -> (bool, &'static str) {
        match self.open.filter(|_| self.board.is_none()) {
            Some(thread) if self.is_linked(thread, key) => (true, texts.unlink_from_this),
            Some(_) => (false, texts.link_to_this),
            None => (false, texts.link_to_thread),
        }
    }

    /// The links of the open thread whose project is here.
    pub fn own_links(&self) -> impl Iterator<Item = &Linked> {
        let links = self.thread().map(|it| it.links.as_slice()).unwrap_or_default();
        links.iter().filter(|it| self.state.projects.contains_key(&it.project))
    }

    /// The pull request of the thread's branch, which belongs to it without a link.
    pub fn branch_link(&self) -> Option<LinkKey> {
        let number = self.thread().and(self.shown_pull())?.number;
        Some(LinkKey { project: self.project()?, issue: false, number })
    }

    /// The pull request that is on the branch of the thread's folder, if it is that of the thread. Several threads may
    /// work in the same folder: then it is only that of those that opened it, which are linked to it.
    pub fn branch_pull(&self, thread: &Thread) -> Option<&Pull> {
        let pull = self.list.pulls.get(&thread.id)?;
        let linked = |it: &Linked| {
            it.key() == LinkKey { project: it.project, issue: false, number: pull.number }
                && Some(it.project) == thread.project
        };
        let shares = |it: &Thread| {
            it.id != thread.id
                && it.workdir == thread.workdir
                && it.state != ThreadState::Archived
                && self.home_of(Thing::Thread(it.id)) == self.home_of(Thing::Thread(thread.id))
        };
        let own = thread.branch.is_some()
            || thread.links.iter().any(linked)
            || !self.state.threads.values().any(shares);
        own.then_some(pull)
    }

    /// The pull request that stands for the thread where there is only room for one: that of its branch, or else the
    /// one that was linked last.
    pub fn pull_of(&self, thread: &Thread) -> Option<Pull> {
        let last = || {
            thread.links.iter().rev().find_map(|it| match self.linked_item(it.key())? {
                LinkedItem::Pull(it) => Some(*it),
                LinkedItem::Issue(_) => None,
            })
        };
        self.branch_pull(thread).cloned().or_else(last)
    }

    /// Asks for the links of the open thread, more often while they are in sight.
    pub fn keep_links(&mut self, now: Time, tx: &mut Tx) {
        let Some(thread) = self.open else { return };
        let shown = self.beside() && self.panel.shown == Tab::Links;
        if !shown && !self.own_links().any(|it| is_open(&it.item)) {
            return;
        }
        let again = if shown { AGAIN } else { SELDOM };
        if let Some((_, at)) = self.links.asked.filter(|it| it.0 == thread && now < it.1 + again) {
            tx.wake_after(std::time::Duration::from_millis(at + again - now));
            return;
        }
        self.links.asked = Some((thread, now));
        let Some(link) = &self.link else { return };
        let mut keys: Vec<_> = self.own_links().filter(|it| is_open(&it.item)).map(Linked::key).collect();
        keys.extend(self.branch_link().filter(|_| shown));
        keys.truncate(ASKED);
        for key in &keys {
            if key.issue {
                link.issue_detail(key.project, key.number);
            } else {
                link.pull_detail(key.project, key.number);
            }
        }
        self.links.waits = keys.into_iter().collect();
    }

    pub fn linked_pull_known(
        &mut self,
        project: ProjectId,
        number: u64,
        found: &Result<PullDetail, Failure>,
    ) {
        let key = LinkKey { project, issue: false, number };
        let missing = Failure::from(Reason::NotOffered);
        let found = match found {
            Ok(it) => it.pull.clone().map(LinkedItem::Pull).ok_or(&missing),
            Err(failure) => Err(failure),
        };
        self.link_known(key, found.as_ref().ok().cloned());
        self.wanted_known(key, found.clone());
        self.linking_known(key, found);
    }

    pub fn linked_issue_known(
        &mut self,
        project: ProjectId,
        number: u64,
        found: &Result<IssueDetail, Failure>,
    ) {
        let key = LinkKey { project, issue: true, number };
        let missing = Failure::from(Reason::NotOffered);
        let found = match found {
            Ok(it) => it.issue.clone().map(LinkedItem::Issue).ok_or(&missing),
            Err(failure) => Err(failure),
        };
        self.link_known(key, found.as_ref().ok().cloned());
        self.wanted_known(key, found);
    }

    /// Keeps what a link looks like now in every thread that has it.
    fn link_known(&mut self, key: LinkKey, item: Option<LinkedItem>) {
        if self.links.waits.remove(&key) && item.is_some() {
            self.links.synced = Some((self.clock)());
        }
        let Some(item) = item else { return };
        let old = |it: &&Thread| it.links.iter().any(|it| it.key() == key && !same(&it.item, &item));
        for thread in self.state.threads.values().filter(old) {
            self.run_unasked(Command::Link { thread: thread.id, project: key.project, item: item.clone() });
        }
    }

    /// An agent is told about an issue. Its thread is linked once these words are sent.
    pub fn link_when_sent(&mut self, first: String, project: ProjectId, item: LinkedItem) {
        self.links.told.retain(|it| it.0 != first);
        self.links.told.push((first, project, item));
    }

    pub fn link_told(&mut self, thread: ThreadId, text: &str) {
        let (sent, kept) = std::mem::take(&mut self.links.told)
            .into_iter()
            .partition(|it| text.lines().any(|line| line == it.0));
        self.links.told = kept;
        let sent: Vec<(String, ProjectId, LinkedItem)> = sent;
        for (_, project, item) in sent {
            self.run(Command::Link { thread, project, item });
        }
    }

    /// The threads a link can be added to, the last used first.
    pub fn linkable(&self, project: ProjectId) -> Vec<&Thread> {
        let mut threads: Vec<_> = self.state.threads.values().collect();
        threads.retain(|it| {
            it.state != ThreadState::Archived && !self.is_side_chat(it) && self.can_link(it.id, project)
        });
        threads.sort_by_key(|it| std::cmp::Reverse(it.updated));
        threads
    }

    pub fn thread_place(&self, thread: &Thread) -> &str {
        overview::project(self, thread).map_or("", |it| it.name.as_str())
    }
}

/// Whether it can still change much.
fn is_open(item: &LinkedItem) -> bool {
    match item {
        LinkedItem::Pull(it) => matches!(it.state, PullState::Open | PullState::Draft),
        LinkedItem::Issue(it) => !it.closed,
    }
}

#[cfg(any(debug_assertions, test))]
impl App {
    /// The menu of the first link, for a picture.
    pub fn open_link_menu(&mut self, at: PointerPress) {
        let first = self.own_links().next().map(|it| it.key());
        self.links.menu = first.map(|it| (it, at));
    }
}
