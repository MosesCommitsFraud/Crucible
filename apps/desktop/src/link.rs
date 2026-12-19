//! The connection to the daemon, on a thread of its own so that the window never waits for it.

use std::sync::Arc;

use anyhow::Result;
use crucible_client::{Client, Profile, Update};
use crucible_proto::{
    Account, Call, Changes, Command, Conversation, Kept, ProjectId, Reply, Repository, ThreadId, TurnId,
};
use tokio::sync::mpsc;

/// What the window hears from the daemon.
pub enum News {
    Update(Box<Update>),
    Conversation(ThreadId, Conversation),
    Accounts(Vec<Account>),
    Repository(ProjectId, Option<Repository>),
    /// What a thread changed, or why that is not known.
    Changes(ThreadId, Result<Option<Changes>, String>),
    /// What differs now from a state that was kept, or nothing if it was not.
    ChangesSince(ThreadId, Kept, Option<Changes>),
    /// The files of a thread went back, and how they were before that.
    Restored(ThreadId, Kept),
    /// What is not saved in a thread's worktree, so it is still there. Empty if it is gone.
    RemovedWorktree(ThreadId, Vec<String>),
    /// Something the user asked for did not work.
    Problem(String),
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
    Changes(ThreadId, Option<TurnId>),
    RemoveWorktree(ThreadId, bool),
    ChangesSince(ThreadId, Kept),
    Restore(ThreadId, Kept),
}

type Report = Arc<dyn Fn(News) + Send + Sync>;

/// Starts a daemon, which ends by itself if one already runs.
pub type Launch = fn(&Profile) -> Result<()>;

pub struct Link(mpsc::UnboundedSender<Wish>);

impl Link {
    /// Starts the daemon if none runs, and stays connected to it.
    pub fn start(
        profile: Profile,
        launch: Launch,
        report: impl Fn(News) + Send + Sync + 'static,
    ) -> Result<Self> {
        let (wishes, inbox) = mpsc::unbounded_channel();
        let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build()?;
        std::thread::Builder::new()
            .name("daemon link".into())
            .spawn(move || runtime.block_on(serve(profile, launch, inbox, Arc::new(report))))?;
        Ok(Self(wishes))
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

    /// With a turn, only what happened during it.
    pub fn changes(&self, thread: ThreadId, turn: Option<TurnId>) {
        self.wish(Wish::Changes(thread, turn));
    }

    pub fn changes_since(&self, thread: ThreadId, since: Kept) {
        self.wish(Wish::ChangesSince(thread, since));
    }

    pub fn restore(&self, thread: ThreadId, to: Kept) {
        self.wish(Wish::Restore(thread, to));
    }

    /// `discard` also removes what is not saved.
    pub fn remove_worktree(&self, thread: ThreadId, discard: bool) {
        self.wish(Wish::RemoveWorktree(thread, discard));
    }

    fn wish(&self, wish: Wish) {
        // The thread only ends together with the window.
        let _ = self.0.send(wish);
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
                Some(Wish::Changes(thread, turn)) => {
                    let (client, report) = (client.clone(), report.clone());
                    tokio::spawn(async move {
                        // Always answered, because the window asks again only after an answer.
                        report(News::Changes(thread, match client.call(Call::Changes { thread, turn }).await {
                            Ok(Reply::Changes { changes }) => Ok(changes),
                            Ok(_) => Ok(None),
                            Err(error) => Err(error.to_string()),
                        }));
                    });
                }
            },
        }
    }
}

fn start_daemon(profile: &Profile, launch: Launch, report: &Report) {
    if let Err(error) = launch(profile) {
        report(News::Problem(format!("{error:#}")));
    }
}

/// A message may follow right after the thread it belongs to was created.
async fn run_in_order(client: Client, mut commands: mpsc::UnboundedReceiver<Command>, report: Report) {
    while let Some(command) = commands.recv().await {
        if let Err(error) = client.run(command).await {
            report(News::Problem(error.to_string()));
        }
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
            Err(error) => report(News::Problem(error.to_string())),
        }
    });
}
