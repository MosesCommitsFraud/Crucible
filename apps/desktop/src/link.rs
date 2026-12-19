//! The connection to the daemon, on a thread of its own so that the window never waits for it.

use std::sync::Arc;

use anyhow::Result;
use crucible_client::{Client, Profile, Sink, Update, Watching};
use crucible_proto::{
    Account, Call, Changes, Command, Conversation, Failure, Kept, Measured, Outgoing, ProjectId, Reply,
    Repository, Section, Span, TerminalData, TerminalId, TerminalPlace, ThreadId,
};
use tokio::sync::mpsc;

use crate::reason::own;

/// What the window hears from the daemon.
pub enum News {
    Update(Box<Update>),
    Conversation(ThreadId, Conversation),
    Accounts(Vec<Account>),
    Repository(ProjectId, Option<Repository>),
    /// What a thread changed, or why that is not known.
    Changes(ThreadId, Result<Option<Changes>, Failure>),
    /// What differs now from a state that was kept, or nothing if it was not.
    ChangesSince(ThreadId, Kept, Option<Changes>),
    /// What of a thread's work has not left its folder yet.
    Outgoing(ThreadId, Option<Outgoing>),
    /// A commit or a push ended, and what is left after it.
    Left(ThreadId, Result<Option<Outgoing>, Failure>),
    Storage(Result<Measured, Failure>),
    /// What was measured last, without asking for it now.
    LastStorage(Measured),
    /// A build folder is gone, or why it is not.
    Cleaned(String, Result<(), Failure>),
    /// The files of a thread went back, and how they were before that.
    Restored(ThreadId, Kept),
    /// Only these files went back, or with a state that was kept for that, came back again.
    Discarded {
        thread: ThreadId,
        paths: Vec<String>,
        since: Option<Kept>,
        before: Kept,
    },
    /// What is not saved in a thread's worktree, so it is still there. Empty if it is gone.
    RemovedWorktree(ThreadId, Vec<String>),
    /// A terminal is followed until this is dropped.
    Watching(TerminalId, Watching),
    /// There is no such terminal, and why.
    NotOpened(TerminalId, Failure),
    /// The terminal that is shown has something new.
    Drawn,
    /// Something the user asked for did not work.
    Problem(Failure),
}

impl From<Update> for News {
    fn from(update: Update) -> Self {
        Self::Update(Box::new(update))
    }
}

enum Wish {
    Run(Command),
    Open(ThreadId),
    Accounts,
    Repository(ProjectId),
    Changes(ThreadId, Span, bool),
    RemoveWorktree(ThreadId, bool),
    ChangesSince(ThreadId, Kept),
    Discard(ThreadId, Option<Kept>, Vec<String>, Option<Section>),
    Restore(ThreadId, Kept),
    Outgoing(ThreadId),
    /// Whether it is also pushed.
    Commit(ThreadId, String, bool),
    Push(ThreadId),
    Storage,
    LastStorage,
    CleanStorage(String),
    OpenTerminal(TerminalId, TerminalPlace, (u16, u16)),
    CloseTerminal(TerminalId),
    Watch(TerminalId, Sink),
}

pub type Report = Arc<dyn Fn(News) + Send + Sync>;

/// Starts a daemon, which ends by itself if one already runs.
pub type Launch = fn(&Profile) -> Result<()>;

pub struct Link {
    wishes: mpsc::UnboundedSender<Wish>,
    report: Report,
}

impl Link {
    /// Starts the daemon if none runs, and stays connected to it.
    pub fn start(
        profile: Profile,
        launch: Launch,
        report: impl Fn(News) + Send + Sync + 'static,
    ) -> Result<Self> {
        let (wishes, inbox) = mpsc::unbounded_channel();
        let report: Report = Arc::new(report);
        let reports = report.clone();
        let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build()?;
        std::thread::Builder::new()
            .name("daemon link".into())
            .spawn(move || runtime.block_on(serve(profile, launch, inbox, reports)))?;
        Ok(Self { wishes, report })
    }

    pub fn run(&self, command: Command) {
        self.wish(Wish::Run(command));
    }

    pub fn open(&self, thread: ThreadId) {
        self.wish(Wish::Open(thread));
    }

    pub fn accounts(&self) {
        self.wish(Wish::Accounts);
    }

    pub fn repository(&self, project: ProjectId) {
        self.wish(Wish::Repository(project));
    }

    pub fn changes(&self, thread: ThreadId, span: Span, ignore_space: bool) {
        self.wish(Wish::Changes(thread, span, ignore_space));
    }

    pub fn changes_since(&self, thread: ThreadId, since: Kept) {
        self.wish(Wish::ChangesSince(thread, since));
    }

    pub fn restore(&self, thread: ThreadId, to: Kept) {
        self.wish(Wish::Restore(thread, to));
    }

    pub fn discard(
        &self,
        thread: ThreadId,
        since: Option<Kept>,
        paths: Vec<String>,
        section: Option<Section>,
    ) {
        self.wish(Wish::Discard(thread, since, paths, section));
    }

    pub fn outgoing(&self, thread: ThreadId) {
        self.wish(Wish::Outgoing(thread));
    }

    pub fn commit(&self, thread: ThreadId, message: String, push: bool) {
        self.wish(Wish::Commit(thread, message, push));
    }

    pub fn storage(&self) {
        self.wish(Wish::Storage);
    }

    pub fn last_storage(&self) {
        self.wish(Wish::LastStorage);
    }

    pub fn clean_storage(&self, path: String) {
        self.wish(Wish::CleanStorage(path));
    }

    pub fn push(&self, thread: ThreadId) {
        self.wish(Wish::Push(thread));
    }

    /// `discard` also removes what is not saved.
    pub fn remove_worktree(&self, thread: ThreadId, discard: bool) {
        self.wish(Wish::RemoveWorktree(thread, discard));
    }

    pub fn open_terminal(&self, id: TerminalId, place: TerminalPlace, room: (u16, u16)) {
        self.wish(Wish::OpenTerminal(id, place, room));
    }

    pub fn close_terminal(&self, id: TerminalId) {
        self.wish(Wish::CloseTerminal(id));
    }

    /// Answered with [`News::Watching`].
    pub fn watch(&self, id: TerminalId, sink: impl FnMut(TerminalData) + Send + 'static) {
        self.wish(Wish::Watch(id, Box::new(sink)));
    }

    /// For news that do not come from the daemon's answers.
    pub fn report(&self) -> Report {
        self.report.clone()
    }

    fn wish(&self, wish: Wish) {
        // The thread only ends together with the window.
        let _ = self.wishes.send(wish);
    }
}

async fn serve(profile: Profile, launch: Launch, mut wishes: mpsc::UnboundedReceiver<Wish>, report: Report) {
    start_daemon(&profile, launch, &report);
    let (client, mut updates) = Client::start(&profile, "crucible-desktop");
    let (commands, queue) = mpsc::unbounded_channel();
    tokio::spawn(run_in_order(client.clone(), queue, report.clone()));
    let mut connected = false;
    loop {
        tokio::select! {
            update = updates.recv() => {
                let Some(update) = update else { return };
                let lost = matches!(update, Update::Disconnected { .. });
                report(update.into());
                if lost && connected {
                    start_daemon(&profile, launch, &report);
                }
                connected = !lost;
            }
            wish = wishes.recv() => match wish {
                None => return,
                Some(Wish::Run(command)) => {
                    let _ = commands.send(command);
                }
                Some(Wish::Open(thread)) => ask(&client, Call::Conversation { thread }, &report, move |reply| match reply {
                    Reply::Conversation(conversation) => Some(News::Conversation(thread, conversation)),
                    _ => None,
                }),
                Some(Wish::Accounts) => ask(&client, Call::Accounts, &report, |reply| match reply {
                    Reply::Accounts { accounts } => Some(News::Accounts(accounts)),
                    _ => None,
                }),
                Some(Wish::ChangesSince(thread, since)) => {
                    ask(&client, Call::ChangesSince { thread, since }, &report, move |reply| match reply {
                        Reply::Changes { changes } => Some(News::ChangesSince(thread, since, changes)),
                        _ => None,
                    });
                }
                Some(Wish::Restore(thread, to)) => {
                    ask(&client, Call::Restore { thread, to }, &report, move |reply| match reply {
                        Reply::Restored { before } => Some(News::Restored(thread, before)),
                        _ => None,
                    });
                }
                Some(Wish::Discard(thread, since, paths, section)) => {
                    let call = Call::Discard { thread, since, paths: paths.clone(), section };
                    ask(&client, call, &report, move |reply| match reply {
                        Reply::Restored { before } => Some(News::Discarded { thread, paths, since, before }),
                        _ => None,
                    });
                }
                Some(Wish::Outgoing(thread)) => {
                    let (client, report) = (client.clone(), report.clone());
                    tokio::spawn(async move {
                        // The changes already say if Git does not answer.
                        if let Ok(found) = leave(&client, Call::Outgoing { thread }).await {
                            report(News::Outgoing(thread, found));
                        }
                    });
                }
                Some(Wish::Commit(thread, message, push)) => {
                    let (client, report) = (client.clone(), report.clone());
                    tokio::spawn(async move {
                        let mut result = leave(&client, Call::Commit { thread, message }).await;
                        if push && let Ok(found) = &result {
                            // It stays committed, also if the server refuses it.
                            report(News::Outgoing(thread, found.clone()));
                            result = leave(&client, Call::Push { thread }).await;
                        }
                        report(News::Left(thread, result));
                    });
                }
                Some(Wish::Storage) => {
                    let (client, report) = (client.clone(), report.clone());
                    tokio::spawn(async move {
                        report(News::Storage(match client.call(Call::Storage).await {
                            Ok(Reply::Storage(found)) => Ok(found),
                            Ok(_) => Ok(Measured::default()),
                            Err(error) => Err(error.into()),
                        }));
                    });
                }
                Some(Wish::LastStorage) => ask(&client, Call::LastStorage, &report, |reply| match reply {
                    Reply::Storage(found) => Some(News::LastStorage(found)),
                    _ => None,
                }),
                Some(Wish::OpenTerminal(terminal, place, (columns, rows))) => {
                    let call = Call::OpenTerminal { terminal, place, columns, rows, colors: None };
                    let (client, report) = (client.clone(), report.clone());
                    tokio::spawn(async move {
                        if let Err(error) = client.call(call).await {
                            report(News::NotOpened(terminal, error.into()));
                        }
                    });
                }
                Some(Wish::CloseTerminal(terminal)) => {
                    ask(&client, Call::CloseTerminal { terminal }, &report, |_| None);
                }
                Some(Wish::Watch(id, sink)) => report(News::Watching(id, client.watch(id, sink))),
                Some(Wish::CleanStorage(path)) => {
                    let (client, report) = (client.clone(), report.clone());
                    tokio::spawn(async move {
                        let cleaned = client.call(Call::CleanStorage { path: path.clone() }).await;
                        report(News::Cleaned(path, cleaned.map(drop).map_err(Failure::from)));
                    });
                }
                Some(Wish::Push(thread)) => {
                    let (client, report) = (client.clone(), report.clone());
                    tokio::spawn(async move {
                        report(News::Left(thread, leave(&client, Call::Push { thread }).await));
                    });
                }
                Some(Wish::RemoveWorktree(thread, discard)) => {
                    ask(&client, Call::RemoveWorktree { thread, discard }, &report, move |reply| match reply {
                        Reply::RemovedWorktree { unsaved } => Some(News::RemovedWorktree(thread, unsaved)),
                        _ => None,
                    });
                }
                Some(Wish::Repository(project)) => {
                    let (client, report) = (client.clone(), report.clone());
                    tokio::spawn(async move {
                        // Without an answer, for example because Git is missing, the project is only a folder.
                        if let Ok(Reply::Repository { repository }) = client.call(Call::Repository { project }).await {
                            report(News::Repository(project, repository));
                        }
                    });
                }
                Some(Wish::Changes(thread, span, ignore_space)) => {
                    let (client, report) = (client.clone(), report.clone());
                    tokio::spawn(async move {
                        // Always answered, because the window asks again only after an answer.
                        report(News::Changes(thread, match client.call(Call::Changes { thread, span, ignore_space }).await {
                            Ok(Reply::Changes { changes }) => Ok(changes),
                            Ok(_) => Ok(None),
                            Err(error) => Err(error.into()),
                        }));
                    });
                }
            },
        }
    }
}

fn start_daemon(profile: &Profile, launch: Launch, report: &Report) {
    if let Err(error) = launch(profile) {
        report(News::Problem(own(&error)));
    }
}

/// A message may follow right after the thread it belongs to was created.
async fn run_in_order(client: Client, mut commands: mpsc::UnboundedReceiver<Command>, report: Report) {
    while let Some(command) = commands.recv().await {
        if let Err(error) = client.run(command).await {
            report(News::Problem(error.into()));
        }
    }
}

async fn leave(client: &Client, call: Call) -> Result<Option<Outgoing>, Failure> {
    match client.call(call).await {
        Ok(Reply::Outgoing { outgoing }) => Ok(outgoing),
        Ok(_) => Ok(None),
        Err(error) => Err(error.into()),
    }
}

fn ask(
    client: &Client,
    call: Call,
    report: &Report,
    news: impl FnOnce(Reply) -> Option<News> + Send + 'static,
) {
    let (client, report) = (client.clone(), report.clone());
    tokio::spawn(async move {
        match client.call(call).await {
            Ok(reply) => {
                if let Some(news) = news(reply) {
                    report(news);
                }
            }
            Err(error) => report(News::Problem(error.into())),
        }
    });
}
