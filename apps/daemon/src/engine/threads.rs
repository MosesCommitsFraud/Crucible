//! What agents change about threads by Crucible's own tools, and what waits for the end of their turn.

use crucible_proto::{Command, CommandId, Delivery, Failure, FailureKind, Reason, ThreadId, ThreadState};
use serde_json::Value;

use super::{Engine, Message, Worker, now};
use crate::own::threads::{self, Change, Waiting};
use crate::own::{self, TaskWish};

/// What a thread at the end of its turn is to do, because it is not possible before.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Afterwards {
    State(ThreadState),
    /// Tells the thread that this fork came from.
    MergeBack(ThreadId),
    /// Into a worktree of its own on this branch or out of it, and what it is sent there.
    Move {
        branch: Option<String>,
        carry: bool,
        then: Option<String>,
    },
}

/// A thread a tool is about, for the question to the user.
pub(super) struct Aim {
    pub title: String,
    /// It is the agent's own one or a task it gave, so nobody has to be asked.
    pub own: bool,
}

/// The thread a tool names, or else the agent's own one.
fn aimed(thread: ThreadId, arguments: &Value) -> Result<ThreadId, Failure> {
    match arguments["thread"].as_str().map(str::trim).filter(|it| !it.is_empty()) {
        Some(_) => own::named(arguments),
        None => Ok(thread),
    }
}

impl Engine {
    pub(super) async fn thread_tool(
        &self,
        thread: ThreadId,
        tool: &str,
        arguments: &Value,
    ) -> Result<String, Failure> {
        match tool {
            threads::START => self.start_apart(thread, arguments).await,
            threads::QUEUE => self.change_queue(thread, arguments).await,
            _ => self.change_thread(thread, arguments).await,
        }
    }

    async fn start_apart(&self, thread: ThreadId, arguments: &Value) -> Result<String, Failure> {
        let wish = TaskWish { apart: true, ..own::wish(arguments)? };
        // Before the question, so that nobody agrees to what cannot be.
        self.ask(|reply| Message::MayStart { from: thread, wish: wish.clone(), reply }).await?;
        self.confirmed(
            thread,
            threads::START,
            format!("Start the thread \"{}\"", wish.title),
            arguments.clone(),
        )
        .await?;
        Ok(self.ask(|reply| Message::StartTask { from: thread, wish, reply }).await?.1)
    }

    async fn change_thread(&self, thread: ThreadId, arguments: &Value) -> Result<String, Failure> {
        let (change, to) = (Change::of(arguments)?, aimed(thread, arguments)?);
        let aim = self.ask(|reply| Message::Aim { from: thread, to, reply }).await?;
        if !aim.own || change.always_asks() {
            self.confirmed(thread, threads::CHANGE, change.question(&aim.title), arguments.clone()).await?;
        }
        // What it came from may be this thread, which works.
        if change == Change::MergeBack || (change.needs_rest() && to == thread) {
            let what = match change {
                Change::MergeBack => Afterwards::MergeBack(to),
                Change::Archive => Afterwards::State(ThreadState::Archived),
                _ => Afterwards::State(ThreadState::Settled),
            };
            self.ask(|reply| Message::Afterwards { thread, what, reply }).await?;
            return Ok("This happens as soon as your turn has ended, unless a message waits here.".into());
        }
        let change = (change, arguments.clone());
        self.ask(|reply| Message::ChangeThread { thread: to, change, reply }).await
    }

    async fn change_queue(&self, thread: ThreadId, arguments: &Value) -> Result<String, Failure> {
        let (what, to) = (Waiting::of(arguments)?, aimed(thread, arguments)?);
        let aim = self.ask(|reply| Message::Aim { from: thread, to, reply }).await?;
        if what != Waiting::List {
            // Even in its own thread: what waits there is mostly from the user.
            self.confirmed(thread, threads::QUEUE, what.question(&aim.title), arguments.clone()).await?;
        }
        self.ask(|reply| Message::ChangeQueue { thread: to, what, reply }).await
    }
}

impl Worker {
    pub(super) fn aim(&self, from: ThreadId, to: ThreadId) -> Result<Aim, Failure> {
        self.only_reads(from)?;
        let project = |it: ThreadId| {
            let found = self.state.threads.get(&it).ok_or(Failure::from(Reason::NoThread));
            found.map(|it| it.project)
        };
        if from != to && project(from)? != project(to)? {
            return Err(Failure::new(FailureKind::NotAllowed, "only threads of the same project"));
        }
        let title = self.state.threads.get(&to).map(|it| it.title.clone()).filter(|it| !it.is_empty());
        Ok(Aim {
            title: title.unwrap_or_else(|| "(no title)".into()),
            own: from == to || self.tasks.descendants(from).contains(&to),
        })
    }

    pub(super) fn change_thread(
        &mut self,
        thread: ThreadId,
        change: Change,
        arguments: &Value,
    ) -> Result<String, Failure> {
        let words = |key: &str| {
            let said = arguments[key].as_str().map(str::trim).filter(|it| !it.is_empty());
            said.map(str::to_owned)
        };
        let mut done = "Done.".to_owned();
        let command = match change {
            Change::Rename => {
                let title = words("title");
                let title = title.ok_or_else(|| Failure::new(FailureKind::Invalid, "give a title"))?;
                Command::Rename { thread, title }
            }
            Change::Pin(pinned) => Command::Pin { thread, pinned },
            Change::Snooze => {
                Command::Snooze { thread, until: Some(now().saturating_add(threads::pause(arguments)?)) }
            }
            Change::Wake => Command::Snooze { thread, until: None },
            Change::Settle => Command::SetState { thread, state: ThreadState::Settled },
            Change::Reopen => Command::SetState { thread, state: ThreadState::Active },
            Change::Archive => Command::SetState { thread, state: ThreadState::Archived },
            Change::Unread => Command::MarkUnread { thread },
            Change::Stop => Command::Stop { thread },
            Change::Configure => self.configured(thread, words("model"), words("effort"))?,
            Change::Fork => {
                let id = ThreadId::new();
                done = format!(
                    "The fork is the thread {id}. It knows what was said here before the present turn."
                );
                // One that works is taken as it was before that.
                let before = self.state.active_turn(thread).map(|it| it.id);
                Command::Fork { id, thread, before, branch: None, side: false }
            }
            Change::MergeBack => Command::MergeBack { thread },
        };
        self.run(CommandId::new(), command)?;
        Ok(done)
    }

    /// Another model or effort for the thread. Its mode stays as the user chose it.
    fn configured(
        &self,
        id: ThreadId,
        model: Option<String>,
        effort: Option<String>,
    ) -> Result<Command, Failure> {
        let thread = self.state.threads.get(&id).ok_or(Failure::from(Reason::NoThread))?;
        if model.is_none() && effort.is_none() {
            return Err(Failure::new(FailureKind::Invalid, "name a model or an effort"));
        }
        let account = self.providers.get(&thread.account).map(|it| self.tuning.dress(it.account()));
        let account = account.ok_or(Failure::from(Reason::NoAccount))?;
        if let Some(model) = &model
            && !account.models.iter().any(|it| it.id == *model)
        {
            let said = format!("the account {} has no model {model}", thread.account);
            return Err(Failure::new(FailureKind::Invalid, said));
        }
        let other = model.is_some() && model != thread.model;
        let model = model.or_else(|| thread.model.clone());
        if let Some(effort) = &effort {
            own::effort_fits(&account, model.as_deref(), effort)?;
        }
        // The effort of another model may mean nothing to this one.
        let effort = effort.or_else(|| thread.effort.clone().filter(|_| !other));
        Ok(Command::Configure { thread: id, model, effort, mode: thread.mode })
    }

    pub(super) fn change_queue(&mut self, thread: ThreadId, what: Waiting) -> Result<String, Failure> {
        let found = self.state.threads.get(&thread).ok_or(Failure::from(Reason::NoThread))?;
        let waits = |turn| {
            let found = found.queue.iter().find(|it| it.turn == turn).cloned();
            found.ok_or_else(|| Failure::new(FailureKind::Conflict, "this message does not wait any more"))
        };
        let command = match what {
            Waiting::List => return threads::waiting(&self.state, thread),
            Waiting::Change { message: turn, text } => {
                Command::ChangeQueued { thread, turn, text, attachments: waits(turn)?.attachments }
            }
            Waiting::Remove { message: turn } => Command::Unqueue { thread, turn: waits(turn)?.turn },
            Waiting::Move { message: turn, before } => {
                Command::MoveQueued { thread, turn: waits(turn)?.turn, before }
            }
            Waiting::SendNow { message: turn } => {
                let waiting = waits(turn)?;
                self.run(CommandId::new(), Command::Unqueue { thread, turn })?;
                Command::Send {
                    thread,
                    text: waiting.text,
                    attachments: waiting.attachments,
                    delivery: Delivery::Steer,
                }
            }
        };
        self.run(CommandId::new(), command)?;
        Ok("Done.".into())
    }

    /// Notes what is to happen once the turn that runs in the thread has ended.
    pub(super) fn note_afterwards(&mut self, thread: ThreadId, what: Afterwards) -> Result<(), Failure> {
        self.only_reads(thread)?;
        if self.state.active_turn(thread).is_none() {
            return Err(Failure::new(FailureKind::Conflict, "this belongs to a running turn"));
        }
        self.afterwards.insert(thread, what);
        Ok(())
    }

    pub(super) fn after_turn(&mut self, thread: ThreadId, what: Afterwards) {
        let command = match what {
            Afterwards::State(state) => Command::SetState { thread, state },
            Afterwards::MergeBack(fork) => Command::MergeBack { thread: fork },
            Afterwards::Move { branch, carry, then } => {
                tokio::spawn(self.engine().move_after(thread, branch, carry, then));
                return;
            }
        };
        if let Err(failure) = self.run(CommandId::new(), command) {
            log::warn!("thread {thread}: what waited for the end of its turn did not happen: {failure}");
        }
    }
}
