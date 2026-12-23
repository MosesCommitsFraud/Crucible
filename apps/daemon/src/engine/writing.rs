//! Which threads get texts that a model wrote, and what becomes of them.

use std::path::{Path, PathBuf};
use std::pin::pin;
use std::time::Duration;

use anyhow::{Context, Result};
use crucible_agent::scripted;
use crucible_proto::{
    Account, Attachment, COMPACT, Chosen, Command, CommandId, Failure, FailureKind, Generator, ModelClass,
    Outgoing, ProjectId, Reason, Reply, ThreadId, Writers, Writing, WritingNow,
};
use tokio::sync::{Mutex, Notify};

use super::{Answered, Engine, Message, Report, Worker, Worktree, internal};
use crate::generators;
use crate::writing::forge::{self, Manner};
use crate::writing::{self, Desk, prompts, subjects};

/// The agent waits for the name of its branch, so it may not take long.
const NAMING: Duration = Duration::from_secs(20);

/// A title that is to be written anew.
pub struct Retitling {
    desk: Desk,
    about: prompts::Title,
    issues: Option<crate::issues::Place>,
    before: String,
}

/// What it takes to write about the work of a thread.
pub struct Describing {
    desk: Option<Desk>,
    writing: Writing,
    /// What the thread is called.
    title: String,
    said: String,
}

impl Describing {
    async fn manner(&self, folder: &Path) -> Manner {
        let claude = self.desk.as_ref().is_some_and(|it| it.provider.account().provider == "claude");
        Manner::of(&self.writing, folder, claude).await
    }

    async fn commit(&self, folder: &Path, paths: Option<&[String]>) -> Result<String> {
        let desk = self.desk.as_ref().context("no model can write")?;
        let changes = crucible_git::uncommitted_summary(folder, paths).await?;
        anyhow::ensure!(!changes.files.is_empty(), "nothing has changed");
        let (branch, manner) = (crucible_git::branch(folder).await?, self.manner(folder).await);
        let prompt = forge::commit_prompt(branch.as_deref(), &manner, &changes);
        desk.commit(prompt, manner.conventional).await?.context("the model has no message for it")
    }

    async fn pull(&self, folder: &Path, remote: &str, branch: &str, onto: &str) -> Result<(String, String)> {
        let desk = self.desk.as_ref().context("no model can write")?;
        let changes = crucible_git::branch_summary(folder, remote, onto).await?;
        let base = format!("refs/remotes/{remote}/{onto}");
        let template = if self.writing.templates {
            crucible_git::pull_template(folder, &base).await.unwrap_or_default()
        } else {
            None
        };
        let (branch, onto, said) = (branch.to_owned(), onto.to_owned(), self.said.clone());
        let pull = forge::Pull { branch, onto, changes, template, said };
        let (title, body) = desk.pull(forge::pull_prompt(&pull, &self.manner(folder).await)).await?;
        Ok((title.context("the model has no title for it")?, body))
    }
}

/// How the branch of a new worktree is named after the first message.
pub(super) struct Naming {
    thread: ThreadId,
    said: String,
    attachments: Vec<Attachment>,
    writing: Writing,
    desk: Option<Desk>,
}

impl Naming {
    /// Makes the worktree ready like [`Worktree::prepare`]. Meanwhile a model finds a name for the branch, which it
    /// gets before the agent begins.
    pub(super) async fn prepare(
        self,
        mut worktree: Worktree,
        placing: &Mutex<()>,
        report: &Report,
        stop: &Notify,
    ) -> Result<()> {
        // One that is there already was worked on under its name.
        if crucible_git::has_branch(&worktree.repository, &worktree.branch).await.unwrap_or(true) {
            return worktree.prepare(placing, report, stop).await;
        }
        let Self { thread, said, attachments, writing, desk } = self;
        let renamed = async |was: &str, branch: &str| {
            let (was, branch) = (was.to_owned(), branch.to_owned());
            let _ = report.inbox.send(Message::Branched { thread, was, branch }).await;
        };
        let plain = writing::branch::plain(&worktree.branch, &writing);
        if plain != worktree.branch
            && let Ok(plain) = crucible_git::free_name(&worktree.repository, &plain).await
        {
            renamed(&worktree.branch, &plain).await;
            worktree.branch = plain;
        }
        let exact = writing.naming == crucible_proto::Naming::Own;
        let name = async move {
            let desk = desk.context("no model can write")?;
            let written = tokio::time::timeout(NAMING, desk.branch(&writing, &said, &attachments)).await;
            written.context("the model takes too long")??.context("the model has no name for it")
        };
        let (mut name, mut found) = (pin!(name), None);
        {
            let mut prepared = pin!(worktree.prepare(placing, report, stop));
            loop {
                tokio::select! {
                    done = &mut prepared => break done?,
                    name = &mut name, if found.is_none() => found = Some(name),
                }
            }
        }
        let name = match found {
            Some(name) => name,
            None => tokio::select! {
                name = &mut name => name,
                () = stop.notified() => return Ok(()),
            },
        };
        // Another thread may be about to take the same name.
        let _held = placing.lock().await;
        let given = async {
            let name = name?;
            let name = if exact { name } else { crucible_git::free_name(&worktree.folder, &name).await? };
            crucible_git::rename(&worktree.folder, &worktree.branch, &name).await?;
            anyhow::Ok(name)
        };
        match given.await {
            Ok(name) => renamed(&worktree.branch, &name).await,
            Err(error) => log::info!("the branch {} keeps its name: {error:#}", worktree.branch),
        }
        Ok(())
    }
}

/// A service that does not do what it is asked for says why.
fn unwilling(error: anyhow::Error) -> Failure {
    Failure::new(FailureKind::Conflict, format!("{error:#}"))
}

impl Engine {
    /// How short texts are written, after changing it if there is something to change.
    pub async fn writing(&self, set: Option<Writing>) -> Answered {
        self.ask(|reply| Message::Writing { set, reply }).await
    }

    pub async fn change_generators(&self, change: generators::Change) -> Answered {
        self.ask(|reply| Message::ChangeGenerators { change, reply }).await
    }

    /// Keeps the service unless it does not say its models.
    pub async fn keep_generator(&self, wanted: Generator) -> Answered {
        let wanted = Ok(Box::new(wanted));
        let mut new = self.ask(|reply| Message::Generator { wanted, reply }).await?;
        let opened = generators::opened(&new, &self.secrets).await?;
        new.models = generators::models(&opened).await.map_err(unwilling)?;
        self.change_generators(generators::Change::Keep(new)).await
    }

    pub async fn look_at_generator(&self, id: &str) -> Answered {
        let known = self.ask(|reply| Message::Generator { wanted: Err(id.into()), reply }).await?;
        self.keep_generator(known).await
    }

    pub async fn try_generator(&self, id: &str, model: &str) -> Answered {
        let known = self.ask(|reply| Message::Generator { wanted: Err(id.into()), reply }).await?;
        let known = generators::opened(&known, &self.secrets).await?;
        generators::write(&known, model, "Reply with OK.").await.map_err(unwilling)?;
        Ok(Reply::Done)
    }

    /// Writes the title of a thread anew, from all that was said in it.
    pub async fn write_title(&self, thread: ThreadId) -> Answered {
        let Retitling { desk, mut about, issues, before } =
            self.ask(|reply| Message::Retitling { thread, reply }).await?;
        if let Some(place) = issues {
            about.linked = subjects::look_up(&about.said, &place).await;
        }
        let written = desk.title(&about, &[]).await;
        let written = written.map_err(|error| Failure::new(FailureKind::Internal, format!("{error:#}")))?;
        if let Some(title) = written.filter(|it| *it != before) {
            let _ = self.inbox.send(Message::Titled { thread, before, title }).await;
        }
        Ok(Reply::Done)
    }
}

impl Engine {
    async fn describing(&self, thread: ThreadId) -> Result<Describing, Failure> {
        self.ask(|reply| Message::Describing { thread, reply }).await
    }

    /// The message for what is not committed in the thread's folder. The title of the thread, if no model finds one.
    pub(super) async fn commit_message(
        &self,
        thread: ThreadId,
        folder: &Path,
        paths: Option<&[String]>,
    ) -> Result<String, Failure> {
        let describing = self.describing(thread).await?;
        Ok(describing.commit(folder, paths).await.unwrap_or_else(|error| {
            log::info!("a commit is called like its thread: {error:#}");
            Some(describing.title)
                .filter(|it| !it.is_empty())
                .unwrap_or_else(|| "Update project files".into())
        }))
    }

    /// The title and the description for what is on the thread's branch. Without a model, what the commits say.
    pub(super) async fn pull_words(
        &self,
        thread: ThreadId,
        folder: &Path,
        found: &Outgoing,
    ) -> Result<(String, String), Failure> {
        let describing = self.describing(thread).await?;
        let known = |it: &Option<String>| it.clone().unwrap_or_default();
        let (remote, branch, onto) = (known(&found.remote), known(&found.branch), known(&found.onto));
        let written = describing.pull(folder, &remote, &branch, &onto).await;
        let (title, body) = written.unwrap_or_else(|error| {
            log::info!("a pull request is called like its thread: {error:#}");
            match found.beyond.as_slice() {
                [only] => (only.title.clone(), String::new()),
                all => {
                    let lines: Vec<_> = all.iter().rev().map(|it| format!("- {}", it.title)).collect();
                    (describing.title, lines.join("\n"))
                }
            }
        });
        Ok((title, forge::closing(body, writing::branch::issue(&branch))))
    }
}

impl Worker {
    pub(super) fn describing(&self, thread: ThreadId) -> Result<Describing, Failure> {
        let of = self.state.threads.get(&thread).ok_or(Reason::NoThread)?;
        let (title, writing) = (of.title.clone(), self.choices.now().of(of.project));
        let conversation = self.store.conversation(thread).map_err(|error| internal(&error))?;
        let said = writing::said(&conversation, writing::FOR_PULL);
        Ok(Describing { desk: self.desk(thread, true), writing, title, said })
    }

    pub(super) fn writing(&mut self, set: Option<Writing>) -> Answered {
        if let Some(writing) = set {
            self.choices.set(writing)?;
        }
        let writing = self.choices.now().clone();
        let Writers { writer, forge_writer, guide_writer } = self.writers_now(&writing, None);
        let projects = writing.projects.keys();
        let projects =
            projects.map(|it| (*it, self.writers_now(&writing.of(Some(*it)), Some(*it)))).collect();
        let generators = self.generators.shown();
        let now = WritingNow { writing, writer, forge_writer, guide_writer, generators, projects };
        Ok(Reply::Writing(Box::new(now)))
    }

    /// `writing` is how it is for the project.
    fn writers_now(&self, writing: &Writing, project: Option<ProjectId>) -> Writers {
        let accounts = self.writers(project);
        let pick = |chosen: Option<&Chosen>| writing::pick(&accounts, &self.classes.of(&accounts), chosen);
        Writers {
            writer: pick(writing.writer.as_ref()),
            forge_writer: pick(writing.forge_writer.as_ref().or(writing.writer.as_ref())),
            guide_writer: self.guide_writer(project),
        }
    }

    /// The accounts, without those whose program is being replaced, and the services that only write.
    pub(super) fn writers(&self, project: Option<ProjectId>) -> Vec<Account> {
        let mut accounts = self.accounts_in(project);
        accounts.retain(|it| !self.held.contains(&it.provider));
        accounts.extend(self.generators.accounts());
        accounts
    }

    /// The model that writes for this thread, for the forge or for its title.
    pub(super) fn desk(&self, thread: ThreadId, forge: bool) -> Option<Desk> {
        let of = self.state.threads.get(&thread)?;
        let mut accounts = self.writers(of.project);
        // What a test or a trial says costs nothing, and nothing written about it may.
        if accounts.iter().any(|it| it.id == of.account && it.provider == scripted::NAME) {
            accounts.retain(|it| it.provider == scripted::NAME);
        }
        let (classes, writing) = (self.classes.of(&accounts), self.choices.now().of(of.project));
        let chosen = writing.forge_writer.as_ref().filter(|_| forge).or(writing.writer.as_ref());
        // Whoever works with a model on their own computer does not expect their words to leave it.
        let local = |it: &crucible_proto::ClassModel| {
            it.class == ModelClass::Local && it.account == of.account && Some(&it.model) == of.model.as_ref()
        };
        if chosen.is_none() && classes.iter().any(local) {
            return None;
        }
        let writer = writing::pick(&accounts, &classes, chosen)?;
        let provider = self.providers.get(&writer.account).cloned();
        let provider = provider.or_else(|| self.generators.provider(&writer.account))?;
        Some(Desk { provider, writer, folder: writing::folder(&self.profile) })
    }

    /// How the branch is named that this first message makes, or `None` if it has its name for a reason.
    pub(super) fn naming(&self, thread: ThreadId, text: &str, attachments: &[Attachment]) -> Option<Naming> {
        let of = self.state.threads.get(&thread)?;
        let first = of.native.is_none() && of.origin.is_none() && text.trim() != COMPACT;
        if !first || !writing::branch::made_up(of.branch.as_ref()?, thread) {
            return None;
        }
        Some(Naming {
            thread,
            said: text.to_owned(),
            attachments: attachments.to_vec(),
            writing: self.choices.now().of(of.project),
            desk: self.desk(thread, true),
        })
    }

    fn about(&self, thread: ThreadId) -> prompts::Title {
        let id = self.state.threads.get(&thread).and_then(|it| it.project);
        let project = id.and_then(|it| self.state.projects.get(&it));
        prompts::Title {
            project: project.map(|it| it.name.clone()),
            wishes: self.choices.now().of(id).titles,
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
        let issues = self.issues_of(thread);
        let mut about = prompts::Title {
            said: text.to_owned(),
            attached: writing::names(&attachments),
            ..self.about(thread)
        };
        let inbox = self.inbox.clone();
        tokio::spawn(async move {
            if let Some(place) = issues {
                about.linked = subjects::look_up(&about.said, &place).await;
            }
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
        let said = writing::said(&conversation, writing::FOR_TITLE);
        if said.is_empty() {
            return Err(Failure::new(FailureKind::Conflict, "nothing was said in this thread yet"));
        }
        let desk = self.desk(thread, false).ok_or(Reason::NoWriter)?;
        let about = prompts::Title { said, before: Some(before.clone()), ..self.about(thread) };
        Ok(Retitling { desk, about, issues: self.issues_of(thread), before })
    }

    /// Nothing is asked in the name of a project that is not trusted.
    fn issues_of(&self, thread: ThreadId) -> Option<crate::issues::Place> {
        let project = self.state.projects.get(&self.state.threads.get(&thread)?.project?)?;
        let place = || crate::issues::Place { root: PathBuf::from(&project.root), source: None };
        project.trusted.then(place)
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
