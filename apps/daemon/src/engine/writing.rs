//! Which threads get texts that a model wrote, and what becomes of them.

use crucible_agent::scripted;
use crucible_proto::{
    Account, Attachment, COMPACT, Command, CommandId, Failure, FailureKind, ModelClass, Reason, Reply,
    ThreadId, Writer, Writing, WritingNow,
};

use super::{Answered, Engine, Message, Worker, internal};
use crate::writing::{self, Desk, prompts};

/// A title that is to be written anew.
pub struct Retitling {
    desk: Desk,
    about: prompts::Title,
    before: String,
}

impl Engine {
    /// How short texts are written, after changing it if there is something to change.
    pub async fn writing(&self, set: Option<Writing>) -> Answered {
        self.ask(|reply| Message::Writing { set, reply }).await
    }

    /// Writes the title of a thread anew, from all that was said in it.
    pub async fn write_title(&self, thread: ThreadId) -> Answered {
        let Retitling { desk, about, before } =
            self.ask(|reply| Message::Retitling { thread, reply }).await?;
        let written = desk.title(&about, &[]).await;
        let written = written.map_err(|error| Failure::new(FailureKind::Internal, format!("{error:#}")))?;
        if let Some(title) = written.filter(|it| *it != before) {
            let _ = self.inbox.send(Message::Titled { thread, before, title }).await;
        }
        Ok(Reply::Done)
    }
}

impl Worker {
    pub(super) fn writing(&mut self, set: Option<Writing>) -> Answered {
        if let Some(writing) = set {
            self.choices.set(writing)?;
        }
        let writing = self.choices.now().clone();
        let accounts = self.writers();
        let pick = |chosen: Option<&Writer>| writing::pick(&accounts, &self.classes.of(&accounts), chosen);
        let writer = pick(writing.writer.as_ref());
        let forge_writer = pick(writing.forge_writer.as_ref().or(writing.writer.as_ref()));
        Ok(Reply::Writing(Box::new(WritingNow { writing, writer, forge_writer })))
    }

    /// The accounts, without those whose program is being replaced.
    fn writers(&self) -> Vec<Account> {
        let Reply::Accounts { mut accounts } = self.accounts() else { return Vec::new() };
        accounts.retain(|it| !self.held.contains(&it.provider));
        accounts
    }

    /// The model that writes for this thread, for the forge or for its title.
    pub(super) fn desk(&self, thread: ThreadId, forge: bool) -> Option<Desk> {
        let of = self.state.threads.get(&thread)?;
        let mut accounts = self.writers();
        // What a test or a trial says costs nothing, and nothing written about it may.
        if accounts.iter().any(|it| it.id == of.account && it.provider == scripted::NAME) {
            accounts.retain(|it| it.provider == scripted::NAME);
        }
        let (classes, writing) = (self.classes.of(&accounts), self.choices.now());
        let chosen = writing.forge_writer.as_ref().filter(|_| forge).or(writing.writer.as_ref());
        // Whoever works with a model on their own computer does not expect their words to leave it.
        let local = |it: &crucible_proto::ClassModel| {
            it.class == ModelClass::Local && it.account == of.account && Some(&it.model) == of.model.as_ref()
        };
        if chosen.is_none() && classes.iter().any(local) {
            return None;
        }
        let writer = writing::pick(&accounts, &classes, chosen)?;
        let provider = self.providers.get(&writer.account)?.clone();
        Some(Desk { provider, writer, folder: writing::folder(&self.profile) })
    }

    fn about(&self, thread: ThreadId) -> prompts::Title {
        let project = self.state.threads.get(&thread).and_then(|it| self.state.projects.get(&it.project?));
        prompts::Title {
            project: project.map(|it| it.name.clone()),
            wishes: self.choices.now().titles.clone(),
            ..prompts::Title::default()
        }
    }

    /// Has a better title written than the first line of the message, in the background.
    pub(super) fn begin_title(&self, thread: ThreadId, text: &str, attachments: Vec<Attachment>) {
        let Some(before) = self.state.threads.get(&thread).map(|it| it.title.clone()) else { return };
        if text.trim() == COMPACT {
            return;
        }
        let Some(desk) = self.desk(thread, false) else { return };
        let about = prompts::Title {
            said: text.to_owned(),
            attached: attachments.iter().map(|it| it.name.clone()).collect(),
            ..self.about(thread)
        };
        let inbox = self.inbox.clone();
        tokio::spawn(async move {
            match desk.first_title(&about, &attachments).await {
                Ok(Some(title)) => {
                    let _ = inbox.send(Message::Titled { thread, before, title }).await;
                }
                Ok(None) => {}
                Err(error) => log::info!("thread {thread} keeps its first title: {error:#}"),
            }
        });
    }

    pub(super) fn retitling(&self, thread: ThreadId) -> Result<Retitling, Failure> {
        let before = self.state.threads.get(&thread).ok_or(Reason::NoThread)?.title.clone();
        let conversation = self.store.conversation(thread).map_err(|error| internal(&error))?;
        let said = writing::said(&conversation);
        if said.is_empty() {
            return Err(Failure::new(FailureKind::Conflict, "nothing was said in this thread yet"));
        }
        let desk = self.desk(thread, false).ok_or(Reason::NoWriter)?;
        let about = prompts::Title { said, before: Some(before.clone()), ..self.about(thread) };
        Ok(Retitling { desk, about, before })
    }

    /// Whoever renamed the thread meanwhile knows better.
    pub(super) fn titled(&mut self, thread: ThreadId, before: &str, title: String) {
        if self.state.threads.get(&thread).is_some_and(|it| it.title == before)
            && let Err(failure) = self.run(CommandId::new(), Command::Rename { thread, title })
        {
            log::warn!("thread {thread} keeps its title: {failure}");
        }
    }
}
