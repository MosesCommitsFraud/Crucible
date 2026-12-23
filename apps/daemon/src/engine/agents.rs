//! What agents do with other threads by Crucible's own tools, and the question to the user before that.

use std::time::Duration;

use crucible_proto::{Answer, Failure, FailureKind, Reason, RequestKind, SaidLine, ThreadId, ToolClass};
use serde_json::{Value, json};
use tokio::sync::oneshot;

use super::{CONFIRMING, Engine, Message, Worker, internal};
use crate::own::reading::{self, View};
use crate::own::{self, SEND};
use crate::said;

/// How often one looks whether the threads one waits for are done.
const LOOKS: Duration = Duration::from_millis(500);

/// What a tool wants to know of the state.
pub(super) enum Act {
    Read {
        to: ThreadId,
        view: View,
    },
    /// The other threads of the project, with those where the words were said.
    Siblings {
        arguments: Value,
        found: Vec<ThreadId>,
    },
}

/// A message from one agent to another.
pub(super) struct Letter {
    pub to: ThreadId,
    pub text: String,
    pub urgent: bool,
    pub files: Vec<String>,
}

impl Engine {
    /// Asks the user in the thread whether the tool may do that. Only a clear yes counts.
    pub(super) async fn confirmed(
        &self,
        thread: ThreadId,
        tool: &str,
        title: String,
        input: Value,
    ) -> Result<(), Failure> {
        let (answer, answered) = oneshot::channel();
        let kind = RequestKind::Permission {
            tool: tool.to_owned(),
            class: ToolClass::Other,
            title,
            input,
            lasting: false,
            always: None,
        };
        let id = self.ask(|reply| Message::Confirm { thread, kind, answer, reply }).await?;
        match tokio::time::timeout(CONFIRMING, answered).await {
            Ok(Ok(Answer::Allow | Answer::AllowSession)) => Ok(()),
            Ok(Ok(Answer::Deny { reason })) if !reason.trim().is_empty() => {
                let said = format!("The user declined: {}", reason.trim());
                Err(Failure::new(FailureKind::NotAllowed, said))
            }
            Ok(_) => Err(Failure::new(FailureKind::NotAllowed, "The user declined.")),
            Err(_) => {
                let _ = self.inbox.send(Message::Unconfirmed { thread, id }).await;
                Err(Failure::new(FailureKind::Conflict, "The user did not answer in 10 minutes."))
            }
        }
    }

    pub(super) async fn act(&self, thread: ThreadId, act: Act) -> Result<String, Failure> {
        self.ask(|reply| Message::Act { thread, act, reply }).await
    }

    /// `list_threads`: also those where somebody said what is searched for.
    pub(super) async fn siblings(&self, thread: ThreadId, arguments: &Value) -> Result<String, Failure> {
        let words = reading::words(arguments).join(" ");
        let found = if words.is_empty() {
            Vec::new()
        } else {
            let among = self.ask(|reply| Message::Peers { thread, reply }).await?;
            match said::search(self.profile.database(), &words, Some(among)).await? {
                crucible_proto::Reply::Said(said) => {
                    said.lines.into_iter().map(|SaidLine { thread, .. }| thread).collect()
                }
                _ => Vec::new(),
            }
        };
        self.act(thread, Act::Siblings { arguments: arguments.clone(), found }).await
    }

    /// `agent_wait`: until none of them works, or one needs the user, or the time is over.
    pub(super) async fn wait_for(
        &self,
        thread: ThreadId,
        threads: Vec<ThreadId>,
        minutes: u64,
    ) -> Result<String, Failure> {
        let until = tokio::time::Instant::now() + Duration::from_secs(60 * minutes);
        loop {
            let (named, late) = (threads.clone(), tokio::time::Instant::now() >= until);
            let said = self.ask(|reply| Message::Standing { thread, threads: named, late, reply }).await?;
            if let Some(said) = said {
                return Ok(said);
            }
            tokio::time::sleep(LOOKS).await;
        }
    }

    /// `agent_send`. What may do more than the sender only hears from it if the user agrees.
    pub(super) async fn send_letter(&self, from: ThreadId, letter: Letter) -> Result<String, Failure> {
        let Letter { to, text, urgent, files } = letter;
        if let Some(title) = self.ask(|reply| Message::Wider { from, to, reply }).await? {
            let asked = format!("Send a message to the thread \"{title}\", which may do more without asking");
            self.confirmed(
                from,
                SEND,
                asked,
                json!({ "thread": to.to_string(), "text": text, "files": files }),
            )
            .await?;
        }
        let files = self.enclosed(from, &files).await?;
        self.ask(|reply| Message::Relay { from, to, text, urgent, files, reply }).await
    }
}

impl Worker {
    pub(super) fn acted(&mut self, thread: ThreadId, act: Act) -> Result<String, Failure> {
        match act {
            Act::Read { to, view } => {
                self.near(thread, to)?;
                let conversation = self.store.conversation(to).map_err(|error| internal(&error))?;
                reading::page(&conversation, &view)
            }
            Act::Siblings { arguments, found } => {
                Ok(reading::siblings(&self.state, thread, &arguments, &found))
            }
        }
    }

    /// Whether the agent of `from` may read `to`: another thread of the same project.
    fn near(&self, from: ThreadId, to: ThreadId) -> Result<(), Failure> {
        let project = |it: ThreadId| {
            let found = self.state.threads.get(&it).ok_or(Failure::from(Reason::NoThread));
            found.map(|it| it.project)
        };
        if from == to {
            return Err(Failure::new(FailureKind::Invalid, "this is the thread itself"));
        }
        if project(from)? != project(to)? {
            return Err(Failure::new(FailureKind::NotAllowed, "only threads of the same project"));
        }
        Ok(())
    }

    /// The other threads of the project.
    pub(super) fn peers(&self, thread: ThreadId) -> Vec<ThreadId> {
        self.state.threads.keys().copied().filter(|it| self.near(thread, *it).is_ok()).collect()
    }

    /// Nothing as long as there is something to wait for, unless it is `late`.
    pub(super) fn standing(
        &self,
        thread: ThreadId,
        threads: &[ThreadId],
        late: bool,
    ) -> Result<Option<String>, Failure> {
        threads.iter().try_for_each(|it| self.near(thread, *it))?;
        if !late && !reading::over(&self.state, threads) {
            return Ok(None);
        }
        let last = |it| self.store.conversation(it).ok().and_then(|it| reading::answer(&it));
        Ok(Some(reading::standing(&self.state, threads, last)))
    }

    /// The title of `to` if it may do more without asking than `from`. The one that gave `from` its task expects to
    /// hear from it.
    pub(super) fn wider(&self, from: ThreadId, to: ThreadId) -> Result<Option<String>, Failure> {
        self.only_reads(from)?;
        own::peer(&self.state, from, to)?;
        let (Some(sender), Some(other)) = (self.state.threads.get(&from), self.state.threads.get(&to)) else {
            return Err(Reason::NoThread.into());
        };
        let wider = reading::wider(other.mode, sender.mode) && self.tasks.parent_of(from) != Some(to);
        Ok(wider.then(|| if other.title.is_empty() { "(no title)".into() } else { other.title.clone() }))
    }
}
