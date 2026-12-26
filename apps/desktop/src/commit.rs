//! The way of what the open thread did: commit, push, pull request, merge. The dialogs that ask on the way are in
//! the files beside this one, and how a step goes on is seen on the card of the thread.

pub mod message;
mod notes;
mod pulls;
mod usual;

use std::collections::HashSet;

use crucible_kit::{Look, Texts};
use crucible_proto::{Commit, Failure, Merging, Outgoing, ThreadId, Time, Touched, Underway};
use rune::{El, TextEdit, Tx};

use crate::app::App;
use crate::publish::{self, Publishing};

/// How long it is said that a step went well, in milliseconds.
const SAID: Time = 10_000;

/// How far a commit or a push goes on by itself.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Onward {
    #[default]
    Stay,
    Push,
    /// To a pull request.
    Open,
}

/// One of the steps on the way to the server.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Act {
    Commit(Onward),
    Push(Onward),
    Open,
    /// Takes what the server has.
    CatchUp,
    /// Puts the repository on a server.
    Publish,
}

/// What a commit takes, and where it goes.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Part {
    /// An empty one is written from what changed.
    pub message: String,
    /// `None` takes every file.
    pub paths: Option<Vec<String>>,
    /// On a branch of its own, which is named after the message.
    pub apart: bool,
}

/// What is under way right now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    Commit,
    Push,
    Open,
    /// What the server has is taken.
    CatchUp,
    /// Something with a pull request that is there already.
    Pull,
}

#[derive(Clone, Copy, Debug)]
pub struct Doing {
    pub step: Step,
    pub since: Time,
}

/// What went well a moment ago.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Did {
    Committed(Commit),
    /// The commit that was made for it, and the branch on the server.
    Pushed(Option<Commit>, String),
    Opened,
    /// How many commits came, to which branch, and from where.
    CaughtUp {
        taken: usize,
        branch: String,
        upstream: String,
    },
}

/// What has not left the open thread's folder, and the steps on its way.
#[derive(Default)]
pub struct Leaving {
    pub found: Outgoing,
    /// The dialog for a commit, while it is open.
    pub commit: Option<Committing>,
    /// What was sent from there. If it is refused, the dialog begins with it the next time.
    pub sent: Option<Committing>,
    pub kept: Option<Committing>,
    /// What would go to the branch that everyone works from, until the user said how.
    pub asked: Option<Act>,
    pub doing: Option<Doing>,
    /// What that is at.
    pub way: Underway,
    /// The commit on whose way the push is.
    pub made: Option<Commit>,
    pub did: Option<(Did, Time)>,
    pub onward: Onward,
    /// The pull request that is being written.
    pub pull: Option<Writing>,
    /// How the pull request will be merged, while that is asked.
    pub merging: Option<Merging>,
    /// The way of the repository to a server, while it is asked about.
    pub publish: Option<Publishing>,
    pub nothing: TextEdit,
}

impl Leaving {
    /// Whether a dialog about it is open.
    pub fn asks(&self) -> bool {
        self.commit.is_some()
            || self.asked.is_some()
            || self.pull.is_some()
            || self.merging.is_some()
            || self.publish.is_some()
    }

    pub fn busy(&self) -> bool {
        self.doing.is_some()
    }

    /// Whether a push goes to the branch that everyone works from.
    pub fn is_usual(&self) -> bool {
        self.found.branch.is_some() && self.found.remote.is_some() && self.found.onto.is_none()
    }

    /// The commit that must not be pushed the way it is.
    pub fn signed(&self) -> Option<&Commit> {
        self.found.commits.iter().find(|it| it.credits_agent)
    }
}

/// The message of a commit while it is written, and which files go along.
#[derive(Clone, Default)]
pub struct Committing {
    pub message: TextEdit,
    /// `None` until the daemon said which there are.
    pub files: Option<Vec<Touched>>,
    /// Their paths, as far as they stay behind.
    pub without: HashSet<String>,
    /// The files are being chosen.
    pub choosing: bool,
}

impl Committing {
    fn part(&self, apart: bool) -> Part {
        let some = self.chosen().next().is_some() && !self.has_all();
        let paths = some.then(|| self.chosen().map(|it| it.path.clone()).collect());
        Part { message: self.message.text.trim().to_owned(), paths, apart }
    }

    pub fn chosen(&self) -> impl Iterator<Item = &Touched> {
        self.files.iter().flatten().filter(|it| !self.without.contains(&it.path))
    }

    /// Whether it is known what goes along, and that is something.
    pub fn is_clear(&self) -> bool {
        if self.files.is_none() { self.without.is_empty() } else { self.chosen().next().is_some() }
    }

    pub fn has_all(&self) -> bool {
        self.files.iter().flatten().all(|it| !self.without.contains(&it.path))
    }
}

#[derive(Default)]
pub struct Writing {
    pub title: TextEdit,
    pub body: TextEdit,
    pub draft: bool,
}

impl App {
    /// The answers may arrive in another order than they were asked for. An older one would take away the message
    /// that is being written.
    pub fn outgoing_answered(&mut self, thread: ThreadId, asked: u64, found: Option<Outgoing>) {
        if self.open == Some(thread) && asked > self.leaving_known {
            self.leaving_known = asked;
            self.show_outgoing(found);
        }
    }

    /// After a commit or a push. What was asked until now may tell of the time before it.
    pub fn outgoing(&mut self, thread: ThreadId, found: Option<Outgoing>) {
        if self.open == Some(thread) {
            self.leaving_known = self.leaving_asked;
            self.show_outgoing(found);
        }
    }

    fn show_outgoing(&mut self, found: Option<Outgoing>) {
        match found {
            Some(found) => {
                let leaving = self.leaving.get_or_insert_default();
                if !found.uncommitted {
                    leaving.commit = None;
                }
                leaving.found = found;
            }
            None => self.leaving = None,
        }
    }

    /// The commit is there, and its push has begun.
    pub fn committed(&mut self, thread: ThreadId, found: Option<Outgoing>) {
        let since = (self.clock)();
        self.outgoing(thread, found);
        if self.open == Some(thread)
            && let Some(leaving) = &mut self.leaving
        {
            leaving.sent = None;
            leaving.made = leaving.found.commits.first().cloned();
            leaving.doing = Some(Doing { step: Step::Push, since });
        }
    }

    pub fn underway(&mut self, thread: ThreadId, way: Underway) {
        if let Some(leaving) = self.leaving.as_mut().filter(|_| self.open == Some(thread)) {
            leaving.way = way;
        }
    }

    /// A commit or a push ended.
    pub fn left(&mut self, thread: ThreadId, result: Result<Option<Outgoing>, Failure>) {
        let now = (self.clock)();
        let mut ended = None;
        if self.open == Some(thread)
            && let Some(leaving) = &mut self.leaving
        {
            ended = leaving.doing.take().map(|it| (it.step, leaving.made.take()));
            let sent = leaving.sent.take();
            if result.is_err() {
                leaving.onward = Onward::Stay;
                leaving.kept = sent;
            }
        }
        // The first commit makes something of the repository that worktrees and branches can start from.
        if let (Ok(Some(found)), Some(link)) = (&result, &self.link)
            && !found.fresh
            && !self.is_beyond()
            && let Some(project) = self.state.threads.get(&thread).and_then(|it| it.project)
            && self.repositories.get(&project).is_some_and(Option::is_none)
        {
            link.repository(project);
        }
        // A push may have opened its pull request or run its checks again.
        if result.is_ok() {
            self.look_at_pull();
        }
        match result {
            Ok(found) => {
                self.outgoing(thread, found);
                if let Some((step, made)) = ended {
                    self.say_what_left(step, made, now);
                }
            }
            Err(problem) => self.problem = Some(problem),
        }
        if self.open == Some(thread) {
            self.look_at_front();
        }
    }

    fn say_what_left(&mut self, step: Step, made: Option<Commit>, now: Time) {
        let Some(leaving) = &mut self.leaving else { return };
        let found = &leaving.found;
        let did = match step {
            Step::Commit => found.commits.first().cloned().map(Did::Committed),
            Step::Push => found
                .remote
                .as_ref()
                .zip(found.branch.as_ref())
                .map(|(remote, branch)| Did::Pushed(made, format!("{remote}/{branch}"))),
            Step::Open | Step::CatchUp | Step::Pull => None,
        };
        leaving.did = did.map(|it| (it, now));
    }

    /// Forgets what went well after a while. Says whether it just did.
    pub fn keep_did(&mut self, now: Time, tx: &mut Tx) -> bool {
        let Some(leaving) = &mut self.leaving else { return false };
        let Some((_, since)) = &leaving.did else { return false };
        let rest = (since + SAID).saturating_sub(now);
        if rest > 0 {
            tx.wake_after(std::time::Duration::from_millis(rest));
            return false;
        }
        leaving.did = None;
        true
    }

    /// Takes one of the steps. What would go to the branch that everyone works from is asked about first.
    pub fn take_step(&mut self, act: Act) {
        let Some(leaving) = &mut self.leaving else { return };
        let stays = matches!(act, Act::Commit(Onward::Stay) | Act::CatchUp | Act::Publish);
        if !stays && leaving.is_usual() {
            leaving.asked = Some(act);
        } else {
            self.go(act, false);
        }
    }

    /// With `apart`, a commit goes to a branch of its own.
    fn go(&mut self, act: Act, apart: bool) {
        match act {
            Act::Commit(onward) => _ = self.commit(Part { apart, ..Part::default() }, onward),
            Act::Push(onward) => self.push_and(onward),
            Act::Open => self.open_pull(String::new(), String::new(), false),
            Act::CatchUp => self.catch_up(),
            Act::Publish => self.start_publish(),
        }
    }

    /// Opens the pull request once everything that goes into it is on the server.
    pub fn go_onward(&mut self) {
        let waits = |it: &Leaving| it.onward == Onward::Open && !it.busy();
        let there = |it: &Leaving| it.found.commits.is_empty();
        if self.leaving.as_ref().is_some_and(|it| waits(it) && there(it)) && self.can_open_pull() {
            self.go(Act::Open, false);
        }
    }

    /// Says whether it is on its way.
    fn commit(&mut self, part: Part, onward: Onward) -> bool {
        let (ready, since) = (self.can_commit(), (self.clock)());
        let (Some(thread), Some(link), Some(leaving)) = (self.spot(), &self.link, &mut self.leaving) else {
            return false;
        };
        if ready {
            link.commit(thread, part, onward != Onward::Stay);
            (leaving.doing, leaving.did) = (Some(Doing { step: Step::Commit, since }), None);
            leaving.onward = onward;
        }
        ready
    }

    fn push_and(&mut self, onward: Onward) {
        let since = (self.clock)();
        if let (Some(thread), Some(link), Some(leaving)) = (self.spot(), &self.link, &mut self.leaving)
            && !leaving.busy()
        {
            link.push(thread);
            (leaving.doing, leaving.did) = (Some(Doing { step: Step::Push, since }), None);
            leaving.onward = onward;
        }
    }

    fn catch_up(&mut self) {
        let since = (self.clock)();
        if let (Some(thread), Some(link), Some(leaving)) = (self.spot(), &self.link, &mut self.leaving)
            && !leaving.busy()
        {
            link.catch_up(thread);
            (leaving.doing, leaving.did) = (Some(Doing { step: Step::CatchUp, since }), None);
        }
    }

    /// What the server had is here, or the branch could not take it.
    pub fn caught_up(&mut self, thread: ThreadId, result: Result<(usize, Option<Outgoing>), Failure>) {
        let now = (self.clock)();
        if self.open != Some(thread) {
            if let Err(problem) = result {
                self.problem = Some(problem);
            }
            return;
        }
        if let Some(leaving) = &mut self.leaving {
            leaving.doing = None;
        }
        match result {
            Ok((taken, found)) => {
                self.outgoing(thread, found);
                if let Some(leaving) = &mut self.leaving {
                    let branch = leaving.found.branch.clone().unwrap_or_default();
                    let upstream = leaving.found.upstream.clone().unwrap_or_default();
                    leaving.did = Some((Did::CaughtUp { taken, branch, upstream }, now));
                }
            }
            Err(problem) => self.problem = Some(problem),
        }
        self.look_at_front();
    }

    /// Also while an agent works.
    pub fn can_commit(&self) -> bool {
        self.side_in_front().can_commit()
    }
}

/// Why no push goes out for now, if so: a commit names an agent as its author, or holds what GitHub refuses.
pub fn kept(leaving: &Leaving, texts: &Texts) -> Option<String> {
    let signed = leaving.signed().map(|it| format!("{} {}", texts.commit_signed, it.title));
    signed.or_else(|| notes::in_commits(&leaving.found, texts).filter(|_| leaving.found.github))
}

/// The question that is open, if there is one.
pub fn dialogs(app: &App, look: &Look, layer: &mut Vec<El>) {
    let Some(leaving) = &app.leaving else { return };
    if let Some(publishing) = &leaving.publish {
        publish::dialog(publishing, look, layer);
    } else if let Some(committing) = &leaving.commit {
        message::dialog(app, leaving, committing, look, layer);
    } else if let Some(act) = leaving.asked {
        usual::dialog(leaving, act, look, layer);
    } else if let Some(writing) = &leaving.pull {
        pulls::write(app, leaving, writing, look, layer);
    } else if let (Some(how), Some(pull)) = (leaving.merging, app.unmerged_pull()) {
        pulls::merge(leaving, how, pull, look, layer);
    }
}
