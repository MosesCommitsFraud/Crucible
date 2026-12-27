//! Decides what an input changes. Nothing here reads a clock, a file or a process.

use std::collections::BTreeMap;

use crucible_proto::{
    Answer, Attachment, COMPACT, COMPACTS_FIRST, COMPACTS_IDLE, Came, Command, Conversation, Delivery, Event,
    Extra, FRESH, Failure, FailureKind, GoalWish, Gone, HandoverId, Item, ItemId, ItemKind, LOST, Linked,
    Merged, Origin, Point, Project, ProjectAction, ProjectId, Queued, Reason, Request, RequestKind, Rewound,
    Thread, ThreadId, ThreadState, Time, TrackedFolder, Trees, Turn, TurnId, TurnState, Usage, Using,
    Watching, with_key_names, without_quotes,
};

use serde::{Deserialize, Serialize};

use crate::provider::{Ended, ProviderEvent};
use crate::state::{State, closed, is_open, parent};

const TITLE_LENGTH: usize = 60;
/// All links are sent with every change of their thread.
const MOST_LINKS: usize = 200;

/// What the decision needs to know from outside.
#[derive(Clone, Copy, Debug, Default)]
pub struct Context {
    pub now: Time,
    /// The thread's provider takes messages into a running turn.
    pub steer: bool,
    /// Whether it says when it has read one.
    pub reads: bool,
    pub goals: Goals,
}

/// How a thread's provider takes a message about its goal, see [`GoalWish`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Goals {
    /// Like any other message.
    #[default]
    Unknown,
    /// Only while it rests, and it cannot pause one.
    Resting,
    /// At any time.
    Always,
}

#[derive(Clone, Debug)]
pub enum Input {
    Command(Command),
    /// [`Command::GoBack`] or [`Command::Fork`], with the conversation it is about.
    InConversation {
        command: Command,
        conversation: Conversation,
        /// Where the new thread works, if not in the same folder.
        workdir: Option<String>,
    },
    /// [`Command::MergeBack`], with what is to be told.
    MergeBack {
        thread: ThreadId,
        story: String,
    },
    Provider {
        thread: ThreadId,
        generation: u64,
        event: ProviderEvent,
    },
    /// The daemon started and finds what the last one left behind.
    Recover,
    /// A turn that ended with the daemon before its agent began gets its message once more.
    Again {
        thread: ThreadId,
        turn: TurnId,
    },
    /// The folder of a project is this one now.
    Folder {
        project: ProjectId,
        folder: String,
    },
    /// What the folder of a thread is on, now that it works there.
    RanOn {
        thread: ThreadId,
        branch: Option<String>,
    },
    /// The files of a thread at rest went back to an earlier state.
    Restored {
        thread: ThreadId,
    },
    /// A thread at rest works in this folder from now on, perhaps on a branch of its own.
    Moved {
        thread: ThreadId,
        /// The one it belongs to now.
        project: Option<ProjectId>,
        workdir: String,
        branch: Option<String>,
    },
    /// The folder of a project is this one from now on. It may hold anything, so it is not trusted yet.
    Rooted {
        project: ProjectId,
        root: String,
    },
    /// The branch `was` of a thread has another name now.
    Branched {
        thread: ThreadId,
        was: String,
        branch: String,
    },
    /// The provider did not confirm a stop in time.
    StopTimedOut {
        thread: ThreadId,
        turn: TurnId,
    },
    /// Locks a thread at rest for a handover. Asked again with the same id, nothing changes.
    HandOut {
        thread: ThreadId,
        id: HandoverId,
    },
    /// The handover did not happen. The thread is free again.
    HandBack {
        thread: ThreadId,
        id: HandoverId,
    },
    /// The thread goes on at `to`. Here it is only read from now on.
    HandedOver {
        thread: ThreadId,
        id: HandoverId,
        to: String,
    },
    /// A thread from another computer, unpacked in `workdir`. Locked until [`Input::Arrived`].
    TakenOver {
        thread: Box<Thread>,
    },
    /// A conversation that the agent's program had before Crucible, with everything that was said in it.
    Brought {
        thread: Box<Thread>,
        turns: Vec<Turn>,
        items: Vec<Item>,
    },
    /// The computer the thread came from gave it up.
    Arrived {
        thread: ThreadId,
        id: HandoverId,
    },
}

/// Something to do outside, after the events are stored.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "effect", rename_all = "snake_case")]
pub enum Effect {
    /// Give the provider a message, opening or resuming the session first if needed.
    Deliver {
        thread: ThreadId,
        turn: TurnId,
        text: String,
        #[serde(default)]
        attachments: Vec<Attachment>,
    },
    /// Give it the message this turn began with once more, because nothing came of it.
    Again {
        thread: ThreadId,
        turn: TurnId,
    },
    /// Add a message to the running turn.
    Steer {
        thread: ThreadId,
        text: String,
        #[serde(default)]
        attachments: Vec<Attachment>,
    },
    Answer {
        thread: ThreadId,
        native: String,
        answer: Answer,
    },
    /// From now on the agents of the thread's account may use this tool of Crucible in its project without asking.
    Remember {
        thread: ThreadId,
        tool: String,
    },
    Interrupt {
        thread: ThreadId,
        turn: TurnId,
    },
    StopBackground {
        thread: ThreadId,
        id: String,
    },
    /// End the session's process. Its exit arrives as [`ProviderEvent::Exited`].
    Kill {
        thread: ThreadId,
    },
    /// Close an idle session.
    Close {
        thread: ThreadId,
    },
    /// Removes what was kept of the files in `folder` for a thread that is gone.
    Forget {
        thread: ThreadId,
        folder: String,
    },
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Decision {
    pub events: Vec<Event>,
    pub effects: Vec<Effect>,
}

impl Decision {
    fn event(event: Event) -> Self {
        Self { events: vec![event], effects: Vec::new() }
    }
}

/// What the user wrote and attached.
type Message = (String, Vec<Attachment>);

type Decided = Result<Decision, Failure>;

fn conflict(message: &str) -> Failure {
    Failure::new(FailureKind::Conflict, message)
}

fn invalid(message: &str) -> Failure {
    Failure::new(FailureKind::Invalid, message)
}

impl State {
    /// What `input` changes. A refused input changes nothing.
    pub fn decide(&self, context: Context, input: Input) -> Decided {
        let mut decision = self.decided(context, input)?;
        self.mark_shared(&mut decision);
        self.end_late(context.now, &mut decision);
        Ok(decision)
    }

    /// A workflow or a subagent goes on in the background, until its session is over.
    fn end_late(&self, now: Time, decision: &mut Decision) {
        let over = |event: &Event| match event {
            Event::Thread(it) => {
                self.threads.get(&it.id).is_some_and(|old| old.generation != it.generation).then_some(it.id)
            }
            _ => None,
        };
        let over: Vec<_> = decision.events.iter().filter_map(over).collect();
        if over.is_empty() {
            return;
        }
        // The end of a turn closes its own.
        let told = |it: &Item| {
            decision.events.iter().any(|event| matches!(event, Event::Item(told) if told.id == it.id))
        };
        let late = self.open_items.values().filter(|it| over.contains(&it.thread) && is_open(&it.kind));
        let ended: Vec<_> = late
            .filter(|it| !told(it))
            .map(|it| Event::Item(closed(it.clone(), TurnState::Interrupted, now)))
            .collect();
        // Before a turn that they are in is cut out.
        decision.events.splice(0..0, ended);
    }

    /// A turn that begins while another thread works in the same folder shares what changes there, and so does the
    /// other one.
    fn mark_shared(&self, decision: &mut Decision) {
        let mut others = Vec::new();
        for event in &mut decision.events {
            let Event::Turn(turn) = event else { continue };
            let known = self.turns.get(&turn.thread).is_some_and(|it| it.id == turn.id);
            let Some(thread) = self.threads.get(&turn.thread).filter(|_| !known) else { continue };
            for other in self.threads.values() {
                if other.id != thread.id
                    && other.workdir == thread.workdir
                    && let Some(active) = self.active_turn(other.id)
                {
                    turn.shared = true;
                    if !active.shared {
                        others.push(Event::Turn(Turn { shared: true, ..active.clone() }));
                    }
                }
            }
        }
        decision.events.extend(others);
    }

    fn decided(&self, context: Context, input: Input) -> Decided {
        match input {
            Input::Command(command) => self.command(context, command),
            Input::InConversation { command, conversation, workdir } => match command {
                Command::GoBack { thread, turn: Some(turn) } => {
                    free(self.thread(thread)?)?;
                    self.go_back(thread, turn, &conversation)
                }
                Command::Fork { id, thread, before, branch, side } => {
                    let place = workdir.zip(branch);
                    self.fork(context, id, (thread, before, side), place, conversation)
                }
                command => self.command(context, command),
            },
            Input::MergeBack { thread, story } => self.merge_back(thread, story),
            Input::Provider { thread, generation, event } => {
                Ok(self.provider(context, thread, generation, event))
            }
            Input::Recover => {
                let mut decision = Decision::default();
                for id in self.active_threads() {
                    let Some(thread) = self.threads.get(&id) else { continue };
                    // Nobody can answer the agent any more, but it can be told the answers.
                    let asks = |it: &Request| matches!(it.kind, RequestKind::Question { .. });
                    let stays = |it: &&Request| asks(it) && thread.side.is_none();
                    let stay: Vec<_> = self.requests_of(id).filter(stays).map(|it| it.id).collect();
                    let (mut ended, next) = (Decision::default(), cut_off(thread));
                    self.end_turn(&mut ended, context, next, TurnState::Interrupted, None, None);
                    ended.events.retain(
                        |it| !matches!(it, Event::RequestClosed { request, .. } if stay.contains(request)),
                    );
                    decision.events.extend(ended.events);
                    decision.effects.extend(ended.effects);
                }
                let idle = self.threads.values().filter(|it| self.active_turn(it.id).is_none());
                for thread in idle {
                    let asks = self.background_asks(thread).next().is_some();
                    if asks || !thread.background.is_empty() {
                        self.lose_background(&mut decision, thread);
                        decision.events.push(Event::Thread(cut_off(thread)));
                    }
                }
                Ok(decision)
            }
            Input::Again { thread, turn } => {
                let last = self.turns.get(&thread).filter(|it| it.id == turn);
                let last = last.filter(|it| it.state == TurnState::Interrupted);
                let last = last.ok_or_else(|| Failure::from(Reason::NothingRuns))?;
                free(self.thread(thread)?)?;
                let begins = Turn { state: TurnState::Starting, ended: None, error: None, ..last.clone() };
                Ok(Decision {
                    events: vec![Event::Turn(begins)],
                    effects: vec![Effect::Again { thread, turn }],
                })
            }
            Input::Folder { project, folder } => {
                let project = self.project(project)?;
                // The first one seen is the one that was trusted.
                let trusted = project.folder.as_ref().is_none_or(|it| *it == folder);
                if !project.trusted || trusted && project.folder.is_some() {
                    return Ok(Decision::default());
                }
                let folder = trusted.then_some(folder);
                let setup = project.setup.clone().filter(|_| trusted);
                Ok(Decision::event(Event::Project(Project { trusted, folder, setup, ..project.clone() })))
            }
            Input::Moved { thread, project, workdir, branch } => {
                free(self.thread(thread)?)?;
                if let Some(project) = project {
                    self.project(project)?;
                }
                if self.active_turn(thread).is_some() {
                    return Err(Failure::from(Reason::Running));
                }
                self.change(thread, |it| {
                    // An agent without a session knows no other folder.
                    it.moved |= it.native.is_some() && it.workdir != workdir;
                    (it.workdir, it.branch, it.base, it.origin) = (workdir, branch, None, None);
                    it.project = project;
                })
            }
            Input::Rooted { project, root } => {
                let known = self.project(project)?;
                if self.projects.values().any(|it| it.root == root) {
                    return Err(Failure::from(Reason::KnownProject));
                }
                Ok(Decision::event(Event::Project(Project {
                    root,
                    trusted: false,
                    folder: None,
                    setup: None,
                    ..known.clone()
                })))
            }
            Input::Branched { thread, was, branch } => {
                // Others may work in the same worktree.
                let folder = &self.thread(thread)?.workdir;
                let there = self
                    .threads
                    .values()
                    .filter(|it| it.workdir == *folder && it.branch.as_ref() == Some(&was));
                let renamed = there.map(|it| Thread { branch: Some(branch.clone()), ..it.clone() });
                Ok(Decision { events: renamed.map(Event::Thread).collect(), ..Decision::default() })
            }
            Input::RanOn { thread, branch } => match self.thread(thread)? {
                it if it.ran_on != branch => self.change(thread, |it| it.ran_on = branch),
                _ => Ok(Decision::default()),
            },
            // An agent without a session has seen no files yet.
            Input::Restored { thread } => match self.thread(thread)? {
                it if it.native.is_some() && !it.restored => self.change(thread, |it| it.restored = true),
                _ => Ok(Decision::default()),
            },
            input @ (Input::HandOut { .. }
            | Input::HandBack { .. }
            | Input::HandedOver { .. }
            | Input::TakenOver { .. }
            | Input::Arrived { .. }) => self.hand_over(input),
            Input::Brought { thread, turns, items } => {
                let same = |it: &&Thread| it.account == thread.account && it.native == thread.native;
                if thread.native.is_none() || self.threads.values().any(|it| same(&it)) {
                    return Ok(Decision::default());
                }
                if let Some(project) = thread.project {
                    self.project(project)?;
                }
                let turns = turns.into_iter().map(Event::Turn);
                let events = std::iter::once(Event::Thread(*thread)).chain(turns);
                let events = events.chain(items.into_iter().map(Event::Item)).collect();
                Ok(Decision { events, ..Decision::default() })
            }
            Input::StopTimedOut { thread, turn } => {
                let stuck = self
                    .turns
                    .get(&thread)
                    .is_some_and(|it| it.id == turn && it.state == TurnState::Stopping);
                let effects = if stuck { vec![Effect::Kill { thread }] } else { Vec::new() };
                Ok(Decision { effects, ..Decision::default() })
            }
        }
    }

    fn thread(&self, id: ThreadId) -> Result<&Thread, Failure> {
        self.threads.get(&id).ok_or_else(|| Failure::from(Reason::NoThread))
    }

    /// Changes one thread's record.
    fn hand_over(&self, input: Input) -> Decided {
        match input {
            Input::HandOut { thread, id } => {
                let known = self.thread(thread)?;
                match &known.gone {
                    Some(gone) if gone.id == id && gone.to.is_none() => return Ok(Decision::default()),
                    Some(gone) if gone.to.is_some() => return Err(Failure::from(Reason::HandedOver)),
                    Some(_) => return Err(Failure::from(Reason::OtherHandover)),
                    None => {}
                }
                free(known)?;
                if self.active_turn(thread).is_some() {
                    return Err(Failure::from(Reason::Running));
                }
                if self.requests_of(thread).next().is_some() {
                    return Err(Failure::from(Reason::Asking));
                }
                self.change(thread, |it| it.gone = Some(Gone { id, to: None }))
            }
            Input::HandBack { thread, id } => match &self.thread(thread)?.gone {
                Some(gone) if gone.id == id && gone.to.is_none() => self.change(thread, |it| it.gone = None),
                Some(gone) if gone.id == id => Err(Failure::from(Reason::HandedOver)),
                // Given back already.
                _ => Ok(Decision::default()),
            },
            Input::HandedOver { thread, id, to } => match &self.thread(thread)?.gone {
                Some(gone) if gone.id == id && gone.to.as_ref() == Some(&to) => Ok(Decision::default()),
                Some(gone) if gone.id == id && gone.to.is_none() => {
                    self.change(thread, |it| (it.gone, it.onward) = (Some(Gone { id, to: Some(to) }), None))
                }
                _ => Err(Failure::from(Reason::OtherHandover)),
            },
            Input::TakenOver { thread } => {
                if let Some(known) = self.threads.get(&thread.id) {
                    // Asked again after an answer that got lost.
                    let same = known.came.as_ref().map(|it| it.id) == thread.came.as_ref().map(|it| it.id);
                    return if same {
                        Ok(Decision::default())
                    } else {
                        Err(conflict("this thread already exists"))
                    };
                }
                if let Some(project) = thread.project {
                    self.project(project)?;
                }
                Ok(Decision::event(Event::Thread(*thread)))
            }
            Input::Arrived { thread, id } => match &self.thread(thread)?.came {
                Some(came) if came.id == id && !came.open => {
                    self.change(thread, |it| it.came = Some(Came { open: true, ..came.clone() }))
                }
                Some(came) if came.id == id => Ok(Decision::default()),
                _ => Err(Failure::from(Reason::OtherHandover)),
            },
            _ => Ok(Decision::default()),
        }
    }

    fn change(&self, id: ThreadId, change: impl FnOnce(&mut Thread)) -> Decided {
        let mut thread = self.thread(id)?.clone();
        change(&mut thread);
        Ok(Decision::event(Event::Thread(thread)))
    }

    fn command(&self, context: Context, command: Command) -> Decided {
        match command {
            Command::AddProject { id, name, root } => {
                if root.trim().is_empty() || name.trim().is_empty() {
                    return Err(invalid("a project needs a name and a folder"));
                }
                if self.projects.contains_key(&id) || self.projects.values().any(|it| it.root == root) {
                    return Err(Failure::from(Reason::KnownProject));
                }
                Ok(Decision::event(Event::Project(Project {
                    id,
                    name,
                    root,
                    trusted: false,
                    folder: None,
                    keep_builds: false,
                    tracked: Vec::new(),
                    actions: Vec::new(),
                    own_actions: false,
                    setup: None,
                    icon: None,
                    pinned: false,
                    archived: false,
                })))
            }
            Command::TrustProject { project, trusted } => {
                let known = self.project(project)?;
                let works = |it: &Thread| it.project == Some(project) && self.active_turn(it.id).is_some();
                if !trusted && self.threads.values().any(works) {
                    return Err(Failure::from(Reason::Running));
                }
                // Whoever gets trust again is asked again.
                let setup = known.setup.clone().filter(|_| trusted);
                Ok(Decision::event(Event::Project(Project { trusted, folder: None, setup, ..known.clone() })))
            }
            Command::RemoveProject { project } => {
                self.project(project)?;
                let used = |it: &Thread| it.project == Some(project) && it.state != ThreadState::Archived;
                if self.threads.values().any(used) {
                    return Err(Failure::from(Reason::ThreadsLeft));
                }
                Ok(Decision::event(Event::ProjectRemoved(project)))
            }
            Command::RenameProject { project, name } => {
                let name = name.trim().to_owned();
                if name.is_empty() {
                    return Err(invalid("a project needs a name"));
                }
                let project = Project { name, ..self.project(project)?.clone() };
                Ok(Decision::event(Event::Project(project)))
            }
            Command::SetIcon { project, icon } => {
                if icon.as_ref().is_some_and(|it| !it.is_usable()) {
                    return Err(invalid("nothing can be drawn of this"));
                }
                let project = Project { icon, ..self.project(project)?.clone() };
                Ok(Decision::event(Event::Project(project)))
            }
            Command::PinProject { project, pinned } => {
                let project = Project { pinned, ..self.project(project)?.clone() };
                Ok(Decision::event(Event::Project(project)))
            }
            Command::ArchiveProject { project, archived } => {
                let project = Project { archived, ..self.project(project)?.clone() };
                Ok(Decision::event(Event::Project(project)))
            }
            Command::KeepBuilds { project, keep } => {
                let project = Project { keep_builds: keep, ..self.project(project)?.clone() };
                Ok(Decision::event(Event::Project(project)))
            }
            Command::TrackFolders { project, folders } => {
                if !TrackedFolder::are_usable(&folders) {
                    return Err(invalid("a folder needs a path of its own and a name"));
                }
                let project = Project { tracked: folders, ..self.project(project)?.clone() };
                Ok(Decision::event(Event::Project(project)))
            }
            Command::SetActions { project, actions } => {
                if !ProjectAction::are_usable(&actions) {
                    return Err(invalid("an action needs a command and a name of its own"));
                }
                let project = Project { actions, own_actions: true, ..self.project(project)?.clone() };
                Ok(Decision::event(Event::Project(project)))
            }
            Command::ShareActions { project } => {
                let known = self.project(project)?.clone();
                let project = Project { actions: Vec::new(), own_actions: false, ..known };
                Ok(Decision::event(Event::Project(project)))
            }
            Command::AgreeToSetup { project, setup } => {
                let known = self.project(project)?;
                if !known.trusted {
                    return Err(Failure::from(Reason::Untrusted));
                }
                let setup = (!setup.is_empty()).then_some(setup);
                Ok(Decision::event(Event::Project(Project { setup, ..known.clone() })))
            }
            Command::SetTerms { terms } => Ok(Decision::event(Event::Terms(terms))),
            Command::SetDefaults { defaults } => {
                Ok(Decision::event(Event::Defaults(Box::new(defaults.sound()))))
            }
            Command::SetTrees { trees } => {
                if !Trees::is_place(trees.folder.trim()) {
                    return Err(Failure::from(Reason::NoWholePath));
                }
                Ok(Decision::event(Event::Trees(Box::new(self.trees.followed_by(*trees)))))
            }
            Command::SetRepos { repos } => Ok(Decision::event(Event::Repos(Box::new(repos.sound())))),
            Command::CreateThread {
                id,
                project,
                account,
                workdir,
                branch,
                base,
                origin,
                beside,
                remote,
                model,
                effort,
                mode,
            } => {
                if self.threads.contains_key(&id) {
                    return Err(conflict("this thread already exists"));
                }
                if account.is_empty() || workdir.is_empty() {
                    return Err(invalid("a thread needs an account and a folder"));
                }
                if base.is_some() && branch.is_none() {
                    return Err(invalid("only a branch of its own can start somewhere"));
                }
                if let Some(project) = project {
                    self.project(project)?;
                }
                if let Some(beside) = beside {
                    let theirs = self.thread(beside)?;
                    if theirs.project.is_none() || theirs.project != project || origin.is_some() {
                        return Err(invalid("only a worktree of the same project can be shared"));
                    }
                }
                if let Some(origin) = origin {
                    let theirs = self.thread(origin.thread)?.project;
                    if branch.is_none() || base.is_some() || theirs.is_none() || theirs != project {
                        return Err(invalid("only a branch in the same project can start at another thread"));
                    }
                }
                Ok(Decision::event(Event::Thread(Thread {
                    id,
                    project,
                    title: String::new(),
                    account,
                    model,
                    effort,
                    extras: Default::default(),
                    mode,
                    workdir,
                    branch,
                    base,
                    origin,
                    state: ThreadState::Active,
                    pinned: false,
                    watching: None,
                    snoozed_until: None,
                    resumes: None,
                    stays: false,
                    revived: None,
                    settled: None,
                    restored: false,
                    moved: false,
                    links: Vec::new(),
                    work_on: None,
                    was_away: false,
                    onward: None,
                    lost: false,
                    dropped: Vec::new(),
                    kept: Vec::new(),
                    background: Vec::new(),
                    goal: None,
                    unread: false,
                    queue: Vec::new(),
                    native: None,
                    from: None,
                    rewound: None,
                    side: None,
                    ahead: false,
                    gone: None,
                    forked: None,
                    merged: Vec::new(),
                    came: None,
                    ran_on: None,
                    brought: None,
                    remote,
                    generation: 0,
                    created: context.now,
                    updated: context.now,
                })))
            }
            Command::Send { thread, text, attachments, delivery } => {
                self.send(context, thread, (text, attachments), delivery)
            }
            Command::Compact { thread, idle } => self.compact(context, thread, idle),
            Command::GoBack { thread, turn: None } => {
                free(self.thread(thread)?)?;
                self.change(thread, |it| it.rewound = None)
            }
            Command::GoBack { .. } | Command::Fork { .. } | Command::MergeBack { .. } => {
                Err(invalid("the conversation is missing"))
            }
            Command::Unqueue { thread, turn } => {
                self.change(thread, |it| it.queue.retain(|queued| queued.turn != turn))
            }
            Command::ChangeQueued { thread, turn, text, attachments } => {
                if text.trim().is_empty() && attachments.is_empty() {
                    return Err(invalid("the message is empty"));
                }
                let at = self.queued(thread, turn)?;
                self.change(thread, |it| {
                    let waiting = &mut it.queue[at];
                    (waiting.text, waiting.attachments) = (text, attachments);
                })
            }
            Command::MoveQueued { thread, turn, before } => {
                let at = self.queued(thread, turn)?;
                let next = before.map(|it| self.queued(thread, it)).transpose()?;
                self.change(thread, |it| {
                    let moved = it.queue.remove(at);
                    // Whatever stood behind it has moved up by one.
                    let to = next.map_or(it.queue.len(), |next| next - usize::from(next > at));
                    it.queue.insert(to, moved);
                })
            }
            Command::Answer { thread, request, answer } => {
                let request = self
                    .requests
                    .get(&request)
                    .filter(|it| it.thread == thread)
                    .ok_or_else(|| Failure::from(Reason::Closed))?;
                let lives = self.thread(thread)?.generation == request.generation;
                match answer {
                    answer if lives || self.active_turn(thread).is_some() => self.answer(request, answer),
                    Answer::Deny { .. } => {
                        Ok(Decision::event(Event::RequestClosed { thread, request: request.id }))
                    }
                    // The session that asked is gone.
                    Answer::Choices { choices } => {
                        let text = answered(request, &choices)?;
                        self.send(context, thread, (text, Vec::new()), Delivery::Queue)
                    }
                    _ => Err(Failure::from(Reason::SessionEnded)),
                }
            }
            Command::Stop { thread } => {
                self.thread(thread)?;
                let Some(turn) = self.active_turn(thread) else {
                    return Err(Failure::from(Reason::NothingRuns));
                };
                if turn.state == TurnState::Stopping {
                    return Ok(Decision::default());
                }
                let mut decision = Decision::default();
                self.close_requests(&mut decision, thread);
                decision.events.push(Event::Turn(Turn { state: TurnState::Stopping, ..turn.clone() }));
                decision.effects.push(Effect::Interrupt { thread, turn: turn.id });
                Ok(decision)
            }
            Command::StopBackground { thread, id } => {
                if !self.thread(thread)?.background.iter().any(|it| it.id == id) {
                    return Err(Failure::from(Reason::NothingRuns));
                }
                Ok(Decision { effects: vec![Effect::StopBackground { thread, id }], ..Decision::default() })
            }
            Command::Rename { thread, title } => {
                let title = title.trim();
                if title.is_empty() {
                    return Err(invalid("a title cannot be empty"));
                }
                self.change(thread, |it| it.title = title.into())
            }
            Command::Configure { thread, model, effort, mode } => self.change(thread, |it| {
                it.model = model;
                it.effort = effort;
                it.mode = mode;
            }),
            Command::WorkOn { thread, on } => self.change(thread, |it| {
                // An agent that was never told of a machine needs no word that it is here.
                it.was_away |= it.work_on.is_some() && it.native.is_some();
                it.work_on = on;
            }),
            Command::Onward { thread, to } => self.change(thread, |it| it.onward = to),
            Command::SetExtras { thread, extras } => self.change(thread, |it| it.extras = extras),
            Command::KeepFiles { thread, turn, keep } => self.change(thread, |it| {
                it.kept.retain(|known| *known != turn);
                if keep {
                    it.kept.push(turn);
                }
            }),
            Command::Pin { thread, pinned } => self.change(thread, |it| it.pinned = pinned),
            Command::Watch { thread, on } => self.change(thread, |it| {
                if !on {
                    it.watching = None;
                } else if it.watching.is_none() {
                    it.watching = Some(Watching { since: context.now, ..Watching::default() });
                }
            }),
            Command::Told { thread, told, since } => {
                if self.thread(thread)?.watching.is_none() {
                    return Err(invalid("the thread is not watched"));
                }
                self.change(thread, |it| {
                    let watching = it.watching.get_or_insert_default();
                    watching.told.extend(told);
                    watching.since = watching.since.max(since);
                })
            }
            Command::Snooze { thread, until } => self.change(thread, |it| {
                // Nobody touched it meanwhile, and it is not done with only because of that.
                if until.is_none() && it.snoozed_until.is_some() {
                    it.revived = Some(context.now);
                }
                it.snoozed_until = until;
            }),
            Command::Resume { thread, turn, resumes } => {
                if self.turns.get(&thread).is_none_or(|it| it.id != turn || it.stopped_by().is_none()) {
                    return Err(invalid("no limit stopped this turn"));
                }
                self.change(thread, |it| it.resumes = Some((turn, resumes)))
            }
            Command::SetState { thread, state } => {
                if state != ThreadState::Active && self.active_turn(thread).is_some() {
                    return Err(Failure::from(Reason::Running));
                }
                let mut decision = self.change(thread, |it| {
                    if state == ThreadState::Active && it.state != state {
                        it.revived = Some(context.now);
                    }
                    // Archiving a settled thread does not start over.
                    it.settled = match state {
                        ThreadState::Active => None,
                        _ => it.settled.or(Some(context.now)),
                    };
                    it.state = state;
                })?;
                if state != ThreadState::Active {
                    decision.effects.push(Effect::Close { thread });
                }
                Ok(decision)
            }
            Command::MarkRead { thread } => self.change(thread, |it| it.unread = false),
            Command::MarkUnread { thread } => self.change(thread, |it| it.unread = true),
            Command::Link { thread, project, item } => {
                if !self.projects.contains_key(&project) {
                    return Err(invalid("there is no such project"));
                }
                let mut link = Linked { project, item, at: context.now };
                let known = self.thread(thread)?.links.iter().position(|it| it.key() == link.key());
                if known.is_none() && self.thread(thread)?.links.len() >= MOST_LINKS {
                    return Err(invalid("the thread has too many links"));
                }
                self.change(thread, |it| match known {
                    Some(at) => {
                        link.at = it.links[at].at;
                        it.links[at] = link;
                    }
                    None => it.links.push(link),
                })
            }
            Command::Unlink { thread, link } => {
                self.change(thread, |it| it.links.retain(|it| it.key() != link))
            }
            Command::SettleAlone { thread, on } => self.change(thread, |it| it.stays = !on),
            Command::Restart { thread } => {
                let id = self.thread(thread)?.id;
                if self.active_turn(id).is_some() {
                    return Err(Failure::from(Reason::Running));
                }
                Ok(Decision { events: Vec::new(), effects: vec![Effect::Close { thread: id }] })
            }
            Command::DeleteThread { thread } => self.delete(thread),
        }
    }

    fn delete(&self, id: ThreadId) -> Decided {
        let thread = self.thread(id)?;
        if self.active_turn(id).is_some() {
            return Err(Failure::from(Reason::Running));
        }
        let mut effects = vec![Effect::Close { thread: id }];
        // Another one may still have to start with these files.
        if !self.threads.values().any(|it| it.origin.is_some_and(|it| it.thread == id)) {
            let project = thread.project.and_then(|it| self.projects.get(&it));
            let folder = project.map_or(&thread.workdir, |it| &it.root).clone();
            effects.push(Effect::Forget { thread: id, folder });
        }
        Ok(Decision { events: vec![Event::ThreadRemoved(id)], effects })
    }

    /// At which place a message waits. It may have been sent a moment ago.
    fn queued(&self, thread: ThreadId, turn: TurnId) -> Result<usize, Failure> {
        let at = self.thread(thread)?.queue.iter().position(|it| it.turn == turn);
        at.ok_or_else(|| Failure::from(Reason::NotQueued))
    }

    fn project(&self, id: ProjectId) -> Result<&Project, Failure> {
        self.projects.get(&id).ok_or_else(|| Failure::from(Reason::NoProject))
    }

    fn send(&self, context: Context, id: ThreadId, message: Message, delivery: Delivery) -> Decided {
        let thread = self.thread(id)?;
        free(thread)?;
        if message.0.trim().is_empty() && message.1.is_empty() {
            return Err(invalid("the message is empty"));
        }
        if let Some(project) = thread.project
            && !self.projects.get(&project).is_some_and(|it| it.trusted)
        {
            return Err(Failure::from(Reason::Untrusted));
        }
        let wish = GoalWish::read(&message.0).filter(|_| message.1.is_empty());
        let wish = wish.filter(|_| context.goals == Goals::Resting);
        if matches!(wish, Some(GoalWish::Pause | GoalWish::Resume)) {
            return Err(Failure::from(Reason::GoalStays));
        }
        let Some(turn) = self.active_turn(id) else {
            let mut decision = Decision::default();
            let thread = cut(&mut decision, thread.clone());
            let fresh = delivery == Delivery::Fresh;
            // A question may have outlived the session that asked it. What works in the background still waits.
            let over = self.requests_of(id).filter(|it| fresh || it.generation != thread.generation);
            decision
                .events
                .extend(over.map(|request| Event::RequestClosed { thread: id, request: request.id }));
            start_turn(&mut decision, context.now, thread, TurnId::new(), message, fresh);
            return Ok(decision);
        };
        // A turn that starts has no agent yet who could be told something.
        let listens = matches!(turn.state, TurnState::Running | TurnState::Waiting);
        if wish.is_some() {
            // The work toward a goal ends only with the goal, so waiting for that would be waiting forever.
            let text = message.0;
            let mut decision = self.change(id, |it| {
                let queued = Queued { turn: TurnId::new(), text, attachments: Vec::new(), fresh: false };
                it.queue.insert(0, queued);
            })?;
            let stop = self.command(context, Command::Stop { thread: id })?;
            decision.events.extend(stop.events);
            decision.effects.extend(stop.effects);
            return Ok(decision);
        }
        if delivery == Delivery::Steer && context.steer && listens && !turn.compacts {
            let item = said(id, turn.id, message.clone());
            let item = Item { started: context.reads.then_some(context.now), ..item };
            let (text, attachments) = message;
            return Ok(Decision {
                events: vec![Event::Item(item)],
                effects: vec![Effect::Steer { thread: id, text, attachments }],
            });
        }
        let (text, attachments) = message;
        self.change(id, |it| {
            it.queue.push(Queued {
                turn: TurnId::new(),
                text,
                attachments,
                fresh: delivery == Delivery::Fresh,
            })
        })
    }

    fn compact(&self, context: Context, id: ThreadId, idle: bool) -> Decided {
        let thread = self.thread(id)?;
        free(thread)?;
        if self.active_turn(id).is_some() {
            return Err(Failure::from(Reason::Running));
        }
        let mut decision = Decision::default();
        let thread = cut(&mut decision, thread.clone());
        let turn = TurnId::new();
        // Neither a new time nor a place among the active ones: the user did nothing in it.
        let begun = Turn { on_its_own: true, compacts: true, ..new_turn(&thread, turn, context.now) };
        decision.events.push(Event::Turn(begun));
        let text = if idle { COMPACTS_IDLE } else { COMPACTS_FIRST };
        let kind = ItemKind::Notice { text: text.into() };
        let item = Item { id: ItemId::new(), thread: id, turn, started: None, ended: None, kind };
        decision.events.push(Event::Item(item));
        let text = COMPACT.to_owned();
        decision.effects.push(Effect::Deliver { thread: id, turn, text, attachments: Vec::new() });
        Ok(decision)
    }

    fn go_back(&self, id: ThreadId, turn: TurnId, conversation: &Conversation) -> Decided {
        if self.active_turn(id).is_some() {
            return Err(Failure::from(Reason::Running));
        }
        let to = point_before(&conversation.turns, Some(turn))?;
        self.change(id, |it| it.rewound = Some(Rewound { turn, to }))
    }

    /// The new thread says the same until then. It works in the same folder, unless it gets a place of its own.
    fn fork(
        &self,
        context: Context,
        id: ThreadId,
        (from, before, side): (ThreadId, Option<TurnId>, bool),
        place: Option<(String, String)>,
        mut conversation: Conversation,
    ) -> Decided {
        if self.threads.contains_key(&id) {
            return Err(conflict("this thread already exists"));
        }
        let source = self.thread(from)?;
        let before = before.or(source.rewound.as_ref().map(|it| it.turn));
        if before.is_none() && self.active_turn(from).is_some() {
            return Err(Failure::from(Reason::Running));
        }
        let point = point_before(&conversation.turns, before)?;
        if let Some(before) = before {
            crate::conversation::cut(&mut conversation, before);
        }
        let mut thread = source.clone();
        // Only those files are from before that turn.
        thread.ahead = before.is_some() && place.is_none();
        if let Some((workdir, branch)) = place {
            (thread.workdir, thread.branch, thread.base) = (workdir, Some(branch), None);
            thread.origin = before.map(|turn| Origin { thread: from, turn });
            (thread.restored, thread.moved) = (false, true);
        }
        let mut decision = Decision::default();
        let empty = conversation.turns.is_empty();
        decision.events.push(Event::Thread(Thread {
            id,
            title: if empty || side { String::new() } else { numbered(&source.title) },
            side: side.then_some(from),
            state: ThreadState::Active,
            pinned: false,
            watching: None,
            snoozed_until: None,
            resumes: None,
            stays: false,
            revived: None,
            settled: None,
            kept: Vec::new(),
            unread: false,
            queue: Vec::new(),
            background: Vec::new(),
            goal: None,
            native: None,
            from: point,
            rewound: None,
            gone: None,
            forked: (!side).then_some(from),
            merged: Vec::new(),
            came: None,
            ran_on: None,
            brought: None,
            remote: None,
            generation: 0,
            created: context.now,
            updated: context.now,
            ..thread
        }));
        let mut turns = BTreeMap::new();
        for turn in conversation.turns {
            let new = TurnId::new();
            turns.insert(turn.id, new);
            // What it cost is counted where it was spent.
            let usage =
                turn.usage.map(|it| Usage { context: it.context, setup: it.setup, ..Usage::default() });
            decision.events.push(Event::Turn(Turn { id: new, thread: id, usage, ..turn }));
        }
        let items = conversation.items.into_iter().filter_map(|it| {
            let turn = *turns.get(&it.turn)?;
            // What still goes on does so there, and nobody would tell of its end here.
            let goes_on = is_open(&it.kind) && it.ended.is_none();
            let it = if goes_on { closed(it, TurnState::Interrupted, context.now) } else { it };
            Some(Event::Item(Item { id: ItemId::new(), thread: id, turn, ..it }))
        });
        decision.events.extend(items);
        Ok(decision)
    }

    fn merge_back(&self, from: ThreadId, story: String) -> Decided {
        let source = self.thread(from)?;
        free(source)?;
        let to = source.forked.and_then(|it| self.threads.get(&it));
        let Some(to) = to.filter(|it| it.state != ThreadState::Archived) else {
            return Err(Failure::from(Reason::NoFork));
        };
        free(to)?;
        if self.active_turn(from).is_some() {
            return Err(Failure::from(Reason::Running));
        }
        // It would count as told with the next sign of work there.
        if self.active_turn(to.id).is_some() || !to.queue.is_empty() {
            return Err(Failure::from(Reason::OriginWorks));
        }
        if story.trim().is_empty() {
            return Err(Failure::from(Reason::NothingNew));
        }
        self.change(to.id, |it| {
            it.merged.retain(|it| it.from != from);
            it.merged.push(Merged { from, title: source.title.clone(), story });
        })
    }

    fn answer(&self, request: &Request, answer: Answer) -> Decided {
        let thread = self.thread(request.thread)?;
        if thread.generation != request.generation {
            return Err(Failure::from(Reason::SessionEnded));
        }
        let fits = match (&request.kind, &answer) {
            (_, Answer::Deny { .. }) => true,
            (RequestKind::Question { questions }, Answer::Choices { choices }) => {
                questions.len() == choices.len()
            }
            (RequestKind::Permission { .. } | RequestKind::Plan { .. }, Answer::Allow) => true,
            (RequestKind::Secret(_), Answer::Saved { .. }) => true,
            (RequestKind::Permission { lasting, .. }, Answer::AllowSession) => *lasting,
            // Only a project can keep it.
            (RequestKind::Permission { always, .. }, Answer::AllowAlways) => {
                always.is_some() && thread.project.is_some()
            }
            _ => false,
        };
        if !fits {
            return Err(invalid("this answer does not fit the request"));
        }
        let mut decision = Decision::event(Event::RequestClosed { thread: thread.id, request: request.id });
        self.resume_if_answered(&mut decision, request);
        // To the agent it is a yes to this one call.
        let answer = match (answer, &request.kind) {
            (Answer::AllowAlways, RequestKind::Permission { always: Some(tool), .. }) => {
                decision.effects.push(Effect::Remember { thread: thread.id, tool: tool.clone() });
                Answer::Allow
            }
            (answer, _) => answer,
        };
        decision.effects.push(Effect::Answer { thread: thread.id, native: request.native.clone(), answer });
        Ok(decision)
    }

    /// A waiting turn runs again once its last request is closed.
    fn resume_if_answered(&self, decision: &mut Decision, closed: &Request) {
        let others = self.requests_of(closed.thread).any(|it| it.id != closed.id);
        if let Some(turn) = self.active_turn(closed.thread)
            && turn.state == TurnState::Waiting
            && !others
        {
            decision.events.push(Event::Turn(Turn { state: TurnState::Running, ..turn.clone() }));
        }
    }

    fn close_requests(&self, decision: &mut Decision, thread: ThreadId) {
        let closed =
            self.requests_of(thread).map(|request| Event::RequestClosed { thread, request: request.id });
        decision.events.extend(closed);
    }

    /// What the thread's session asks for that still runs.
    fn background_asks(&self, thread: &Thread) -> impl Iterator<Item = &Request> {
        let generation = thread.generation;
        self.requests_of(thread.id).filter(move |it| it.generation == generation)
    }

    /// The session of an idle thread is gone. Nobody can answer it any more, but the next one can be told the answers.
    fn lose_background(&self, decision: &mut Decision, thread: &Thread) {
        let told = |it: &&Request| thread.side.is_none() && matches!(it.kind, RequestKind::Question { .. });
        let closed = self.background_asks(thread).filter(|it| !told(it));
        let closed = closed.map(|it| Event::RequestClosed { thread: thread.id, request: it.id });
        decision.events.extend(closed);
    }

    /// Events of an ended session or turn arrive late and change nothing.
    fn provider(&self, context: Context, id: ThreadId, generation: u64, event: ProviderEvent) -> Decision {
        let mut decision = Decision::default();
        let Some(thread) = self.threads.get(&id).filter(|it| it.generation == generation) else {
            return decision;
        };
        let turn = self.active_turn(id);
        // What goes on in the background stays in the turn in which it began.
        let place = match &event {
            ProviderEvent::Item { id: item, kind } => {
                let known = self.open_items.get(item).filter(|it| it.thread == id).map(|it| it.turn);
                known.or_else(|| self.turn_of_helper(thread, kind)).or(turn.map(|it| it.id))
            }
            _ => None,
        };
        // It works, so it has read the message that told it.
        let works = match &event {
            ProviderEvent::Item { .. } => turn.is_some_and(|it| Some(it.id) == place),
            ProviderEvent::Working | ProviderEvent::TurnEnded { how: Ended::Finished, .. } => true,
            _ => false,
        };
        // Nothing but the request to sum up is in that message.
        let knows = works && turn.is_some_and(|it| !it.compacts);
        let told = Thread {
            restored: thread.restored && !knows,
            moved: thread.moved && !knows,
            ahead: thread.ahead && !knows,
            merged: if knows { Vec::new() } else { thread.merged.clone() },
            came: thread.came.clone().map(|it| Came { story: it.story.filter(|_| !knows), ..it }),
            lost: thread.lost && !knows,
            dropped: if knows { Vec::new() } else { thread.dropped.clone() },
            ..thread.clone()
        };
        if told != *thread {
            decision.events.push(Event::Thread(told.clone()));
        }
        let thread = &told;
        match event {
            ProviderEvent::Session { native } => {
                if thread.native.as_ref() != Some(&native) {
                    let thread = Thread { native: Some(native), from: None, ..thread.clone() };
                    decision.events.push(Event::Thread(thread));
                }
            }
            ProviderEvent::Working => running(&mut decision, turn),
            ProviderEvent::Item { id: item, kind } => {
                let before = self.open_items.get(&item);
                let Some(of) = place else { return decision };
                running(&mut decision, turn.filter(|_| works));
                let open = is_open(&kind);
                decision.events.push(Event::Item(Item {
                    id: item,
                    thread: id,
                    turn: of,
                    started: before.map_or(open.then_some(context.now), |it| it.started),
                    ended: before.filter(|_| !open).map(|_| context.now),
                    kind,
                }));
            }
            ProviderEvent::Read => {
                // Their ids count up with the time.
                let mut waiting = self.open_items.values().filter(|it| it.thread == id);
                let first = waiting.find(|it| matches!(it.kind, ItemKind::User { .. }));
                let read = first.map(|it| Item { ended: Some(context.now), ..it.clone() });
                decision.events.extend(read.map(Event::Item));
            }
            ProviderEvent::Append { id: item, text } => {
                if (turn.is_some() || self.open_items.contains_key(&item)) && !text.is_empty() {
                    decision.events.push(Event::Append { thread: id, item, text });
                }
            }
            // One without a turn is of what still works in the background, and belongs to the last one.
            ProviderEvent::RequestOpened { id: request, native, kind } => match self.turns.get(&id) {
                Some(turn) if !matches!(turn.state, TurnState::Stopping | TurnState::Stopped) => {
                    let request =
                        Request { id: request, thread: id, turn: turn.id, generation, native, kind };
                    decision.events.push(Event::RequestOpened(request));
                    if turn.state.is_active() && turn.state != TurnState::Waiting {
                        decision.events.push(Event::Turn(Turn { state: TurnState::Waiting, ..turn.clone() }));
                    }
                }
                known => {
                    let stopped = known.is_some();
                    let why = if stopped { "The user stopped this turn." } else { "Nobody could be asked." };
                    let answer = Answer::Deny { reason: why.into() };
                    decision.effects.push(Effect::Answer { thread: id, native, answer });
                }
            },
            ProviderEvent::RequestClosed { id: request } => {
                if let Some(request) = self.requests.get(&request).filter(|it| it.thread == id) {
                    decision.events.push(Event::RequestClosed { thread: id, request: request.id });
                    self.resume_if_answered(&mut decision, request);
                }
            }
            ProviderEvent::Context(full) => {
                let Some(turn) = turn else { return decision };
                let usage = turn.usage.clone().unwrap_or_default();
                if usage.context != Some(full) {
                    let usage = Some(Usage { context: Some(full), ..usage });
                    decision.events.push(Event::Turn(Turn { usage, ..turn.clone() }));
                }
            }
            ProviderEvent::Reached { at } => {
                let Some((turn, native)) = turn.zip(thread.native.clone()) else { return decision };
                let at = Some(Point { native, at });
                if turn.at != at {
                    decision.events.push(Event::Turn(Turn { at, ..turn.clone() }));
                }
            }
            // It may come a little after the turn it was asked in.
            ProviderEvent::Setup(setup) => {
                let Some(turn) = turn.or_else(|| self.turns.get(&id)) else { return decision };
                let usage = turn.usage.clone().unwrap_or_default();
                if usage.setup != setup {
                    let usage = Some(Usage { setup, ..usage });
                    decision.events.push(Event::Turn(Turn { usage, ..turn.clone() }));
                }
            }
            ProviderEvent::TurnEnded { how, usage } => {
                let Some(turn) = turn else { return decision };
                let (state, error) = outcome(turn, how);
                self.end_turn(&mut decision, context, thread.clone(), state, error, usage);
            }
            ProviderEvent::OwnTurn { turn: own } => {
                // The user was faster. What the agent does now is shown as a part of their turn.
                if turn.is_some() {
                    return decision;
                }
                decision.events.push(Event::Thread(Thread {
                    state: ThreadState::Active,
                    snoozed_until: None,
                    resumes: None,
                    updated: context.now,
                    // It goes on from where it is, not from where the user went back to.
                    rewound: None,
                    ..thread.clone()
                }));
                let turn = Turn { on_its_own: true, ..new_turn(thread, own, context.now) };
                decision.events.push(Event::Turn(Turn { state: TurnState::Running, ..turn }));
            }
            ProviderEvent::OwnTurnEnded { turn: own, how, usage } => {
                let Some(turn) = turn.filter(|it| it.id == own) else { return decision };
                let (state, error) = outcome(turn, how);
                self.end_turn(&mut decision, context, thread.clone(), state, error, usage);
            }
            ProviderEvent::Pictures { .. }
            | ProviderEvent::Skills(_)
            | ProviderEvent::Servers(_)
            | ProviderEvent::Plugins(_) => {}
            ProviderEvent::Background(mut background) => {
                if background.is_empty() && turn.is_none() {
                    let over = self.background_asks(thread);
                    let over = over.map(|it| Event::RequestClosed { thread: id, request: it.id });
                    decision.events.extend(over);
                }
                for task in &mut background {
                    let before = thread.background.iter().find(|it| it.id == task.id);
                    task.since = before.map_or(context.now, |it| it.since);
                }
                if thread.background != background {
                    // Nobody tells any more how that ends what a subagent left behind.
                    let left = self.open_items.values().filter(|it| {
                        it.thread == id
                            && turn.is_none_or(|turn| turn.id != it.turn)
                            && parent(&it.kind).is_some_and(|it| !self.goes_on(id, &background, it))
                    });
                    let left = left.map(|it| closed(it.clone(), TurnState::Interrupted, context.now));
                    decision.events.extend(left.map(Event::Item));
                    decision.events.push(Event::Thread(Thread { background, ..thread.clone() }));
                }
            }
            ProviderEvent::Goal(goal) => {
                if thread.goal != goal {
                    decision.events.push(Event::Thread(Thread { goal, ..thread.clone() }));
                }
            }
            ProviderEvent::Lost { .. }
                if !thread.lost && turn.is_some_and(|it| it.state == TurnState::Starting && !it.compacts) =>
            {
                let Some(turn) = turn.map(|it| it.id) else { return decision };
                decision.events.push(Event::Thread(Thread { lost: true, ..cut_off(thread) }));
                let kind = ItemKind::Notice { text: LOST.into() };
                let notice = Item { id: ItemId::new(), thread: id, turn, started: None, ended: None, kind };
                decision.events.push(Event::Item(notice));
                decision.effects.push(Effect::Again { thread: id, turn });
            }
            ProviderEvent::Lost { error } | ProviderEvent::Exited { error } => {
                let next = cut_off(thread);
                match turn.map(|turn| turn.state) {
                    Some(TurnState::Stopping) => {
                        self.end_turn(&mut decision, context, next, TurnState::Stopped, None, None);
                    }
                    Some(_) => {
                        self.end_turn(&mut decision, context, next, TurnState::Interrupted, error, None)
                    }
                    None => {
                        self.lose_background(&mut decision, thread);
                        decision.events.push(Event::Thread(next));
                    }
                }
            }
        }
        decision
    }

    /// Closes what the turn left open, unless it goes on in the background. Only a finished turn lets the next queued message start.
    fn end_turn(
        &self,
        decision: &mut Decision,
        context: Context,
        mut thread: Thread,
        state: TurnState,
        error: Option<String>,
        usage: Option<Usage>,
    ) {
        let Some(turn) = self.active_turn(thread.id) else { return };
        let now = context.now;
        // One that ended well waits for no answer: what is still asked is of what goes on in the background.
        if state != TurnState::Finished || thread.background.is_empty() {
            self.close_requests(decision, thread.id);
        }
        let open = self.open_items.values().filter(|item| item.thread == thread.id);
        // So do workflows, and what subagents do that go on in the background.
        let stays = |it: &Item| {
            let helps = |it: &str| self.goes_on(thread.id, &thread.background, it);
            matches!(it.kind, ItemKind::Flow(_)) || parent(&it.kind).is_some_and(helps)
        };
        let open = open.filter(|it| !stays(it));
        let (unread, open): (Vec<_>, Vec<_>) = open.partition(|it| it.unread());
        decision.events.extend(open.into_iter().map(|item| Event::Item(closed(item.clone(), state, now))));
        // One about the goal is what the turn was stopped for, so it comes before anything else.
        let asks = state == TurnState::Stopped
            && context.goals == Goals::Resting
            && thread.queue.first().is_some_and(|it| GoalWish::read(&it.text).is_some());
        // What the agent never read is still to be said.
        for item in unread.into_iter().rev() {
            let ItemKind::User { text, attachments } = item.kind.clone() else { continue };
            decision.events.push(Event::Unsaid { thread: thread.id, item: item.id });
            let queued = Queued { turn: TurnId::new(), text, attachments, fresh: false };
            thread.queue.insert(usize::from(asks), queued);
        }
        let usage = match (usage, turn.usage.clone()) {
            (Some(usage), Some(old)) if usage.setup.is_empty() => Some(Usage { setup: old.setup, ..usage }),
            (usage, old) => usage.or(old),
        };
        decision.events.push(Event::Turn(Turn { state, ended: Some(now), error, usage, ..turn.clone() }));
        thread.unread = true;
        thread.updated = now;
        if (state == TurnState::Finished || asks) && !thread.queue.is_empty() {
            let next = thread.queue.remove(0);
            start_turn(decision, now, thread, next.turn, (next.text, next.attachments), next.fresh);
        } else {
            decision.events.push(Event::Thread(thread));
        }
    }
}

/// Nothing new happens in a thread while it is somewhere else or on its way.
fn free(thread: &Thread) -> Result<(), Failure> {
    if thread.gone.is_some() {
        return Err(Failure::from(Reason::HandedOver));
    }
    if thread.came.as_ref().is_some_and(|it| !it.open) {
        return Err(Failure::from(Reason::OtherHandover));
    }
    Ok(())
}

/// A thread whose session is gone, with all it had started.
fn without_session(thread: &Thread) -> Thread {
    Thread { generation: thread.generation + 1, background: Vec::new(), ..thread.clone() }
}

/// The same where the session ended by itself. The next one hears of what ended with it.
fn cut_off(thread: &Thread) -> Thread {
    let dropped = thread.dropped.iter().chain(&thread.background).cloned().collect();
    Thread { dropped, ..without_session(thread) }
}

/// The answers to questions of a session that is gone, as a message for the next one.
fn answered(request: &Request, choices: &[Vec<String>]) -> Result<String, Failure> {
    let RequestKind::Question { questions } = &request.kind else {
        return Err(Failure::from(Reason::SessionEnded));
    };
    if questions.len() != choices.len() {
        return Err(invalid("this answer does not fit the request"));
    }
    let lines = questions.iter().zip(choices);
    let lines = lines.map(|(asked, said)| format!("**{}**\n{}", asked.text.trim(), said.join(", ")));
    Ok(lines.collect::<Vec<_>>().join("\n\n"))
}

/// Leaves what the user went back from. The session that knew it ends, and the next one branches off before it.
fn cut(decision: &mut Decision, thread: Thread) -> Thread {
    let Some(Rewound { turn, to }) = thread.rewound.clone() else { return thread };
    decision.events.push(Event::Cut { thread: thread.id, turn });
    decision.effects.push(Effect::Close { thread: thread.id });
    // Files that went back meanwhile are told of already.
    let ahead = !thread.restored;
    Thread { native: None, from: to, rewound: None, ahead, goal: None, ..without_session(&thread) }
}

/// Where the conversation stood before a turn, or at its end. `None` if there was nothing yet.
fn point_before(turns: &[Turn], before: Option<TurnId>) -> Result<Option<Point>, Failure> {
    let end = match before {
        Some(before) => turns.iter().position(|it| it.id == before),
        None => Some(turns.len()),
    };
    let no_way = || Failure::from(Reason::NoWayBack);
    for turn in turns[..end.ok_or_else(no_way)?].iter().rev() {
        if turn.at.is_some() {
            return Ok(turn.at.clone());
        }
        // One that failed before the agent said anything left nothing to go on from.
        if turn.state == TurnState::Finished {
            return Err(no_way());
        }
        // What was said before it is not in this conversation any more.
        if turn.fresh {
            return Ok(None);
        }
    }
    Ok(None)
}

/// Whether the conversation can go on from before this turn.
pub fn can_go_on(turns: &[Turn], before: TurnId) -> bool {
    point_before(turns, Some(before)).is_ok()
}

/// The title of another thread that says the same: "Title", "Title (2)", "Title (3)".
fn numbered(title: &str) -> String {
    let known = title.strip_suffix(')').and_then(|it| it.rsplit_once(" ("));
    let known = known.and_then(|(title, number)| Some((title, number.parse::<u32>().ok()?)));
    let (title, number) = known.unwrap_or((title, 1));
    format!("{title} ({})", number.saturating_add(1))
}

fn running(decision: &mut Decision, turn: Option<&Turn>) {
    if let Some(turn) = turn.filter(|turn| turn.state == TurnState::Starting) {
        decision.events.push(Event::Turn(Turn { state: TurnState::Running, ..turn.clone() }));
    }
}

/// With `fresh` in a session that knows nothing of what was said before.
fn start_turn(
    decision: &mut Decision,
    now: Time,
    mut thread: Thread,
    turn: TurnId,
    message: Message,
    fresh: bool,
) {
    let id = thread.id;
    if fresh {
        decision.effects.push(Effect::Close { thread: id });
        // It finds the files as they are, so there is nothing to tell about them.
        let known = Thread {
            ahead: false,
            restored: false,
            moved: false,
            lost: false,
            dropped: Vec::new(),
            ..without_session(&thread)
        };
        thread = Thread { native: None, from: None, goal: None, ..known };
    }
    if thread.title.is_empty() {
        // An image alone has only its name.
        let first = message.1.first().map_or("", |it| &it.name);
        let said = without_quotes(&message.0);
        thread.title = title(if said.trim().is_empty() { first } else { &said });
    }
    thread.state = ThreadState::Active;
    thread.snoozed_until = None;
    thread.updated = now;
    decision.events.push(Event::Thread(thread.clone()));
    let compacts = message.0.trim() == COMPACT && message.1.is_empty();
    decision.events.push(Event::Turn(Turn { compacts, fresh, ..new_turn(&thread, turn, now) }));
    if fresh {
        let kind = ItemKind::Notice { text: FRESH.into() };
        let notice = Item { id: ItemId::new(), thread: id, turn, started: None, ended: None, kind };
        decision.events.push(Event::Item(notice));
    }
    decision.events.push(Event::Item(said(id, turn, message.clone())));
    let (text, attachments) = message;
    decision.effects.push(Effect::Deliver { thread: id, turn, text, attachments });
}

fn new_turn(thread: &Thread, id: TurnId, now: Time) -> Turn {
    Turn {
        id,
        thread: thread.id,
        using: Some(Using {
            model: thread.model.clone(),
            effort: thread.effort.clone(),
            speed: thread.extras.get(&Extra::Speed).cloned(),
        }),
        state: TurnState::Starting,
        started: now,
        ended: None,
        usage: None,
        error: None,
        on_its_own: false,
        shared: false,
        compacts: false,
        fresh: false,
        at: None,
    }
}

/// How a turn ended. After a stop, nothing else counts.
fn outcome(turn: &Turn, how: Ended) -> (TurnState, Option<String>) {
    match how {
        _ if turn.state == TurnState::Stopping => (TurnState::Stopped, None),
        Ended::Finished => (TurnState::Finished, None),
        Ended::Stopped => (TurnState::Stopped, None),
        Ended::Failed(error) => (TurnState::Failed, Some(error)),
    }
}

fn said(thread: ThreadId, turn: TurnId, (text, attachments): Message) -> Item {
    let kind = ItemKind::User { text, attachments };
    Item { id: ItemId::new(), thread, turn, started: None, ended: None, kind }
}

/// The first line of a message, cut at a word.
fn title(text: &str) -> String {
    let text = with_key_names(text);
    let line = text.trim().lines().next().unwrap_or_default().trim();
    if line.chars().count() <= TITLE_LENGTH {
        return line.into();
    }
    let cut: String = line.chars().take(TITLE_LENGTH).collect();
    let cut = cut.rsplit_once(' ').map_or(cut.as_str(), |(words, _)| words);
    format!("{cut}…")
}
