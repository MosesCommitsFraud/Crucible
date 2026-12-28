//! One client. Reading and writing take turns, so a slow reader never keeps its own commands waiting.

use std::collections::BTreeMap;
use std::pin::Pin;
use std::sync::Arc;

use crucible_client::Profile;
use crucible_client::connection::{ConnectionError, Reader, Writer, greet};
use crucible_client::transport::Server;
use crucible_proto::hello::{ACCOUNTS, TERMINALS};
use crucible_proto::message::{Outcome, Status};
use crucible_proto::{
    Call, Channel, ClientMessage, Failure, FailureKind, Frame, IssueQuery, IssueTemplate, Reason, Reply,
    ServerMessage, Terminal, TerminalData, TerminalPlace,
};
use tokio::sync::broadcast::error::RecvError;
use tokio::sync::{mpsc, watch};
use tokio::task::{AbortHandle, JoinSet};

use crate::attachments::Attachments;
use crate::clones::Clones;
use crate::engine::{self, Engine, Part, Subscription};
use crate::folders;
use crate::installs::Installs;
use crate::logins::New;
use crate::terminals::{Starts, Terminals, View};
use crate::{clones, files, logfile, programs, said};

/// Messages waiting for a slow client before its requests have to wait too.
const OUTGOING: usize = 256;

/// Something to send, in the order it was queued.
pub(crate) enum Out {
    Message(ServerMessage),
    Frame(Frame),
}

/// Why a client stopped asking.
enum End {
    Left,
    /// It wants the daemon to stop, and has been told that it will.
    ShutDown,
}

/// What all connections have in common.
#[derive(Clone)]
pub struct Common {
    pub engine: Engine,
    pub terminals: Terminals,
    pub attachments: Attachments,
    pub clones: Clones,
    pub installs: Installs,
    pub browsers: crate::browser::Browsers,
    pub machines: crate::machines::Machines,
    pub profile: Profile,
}

/// Everything about the connection happens in this one future: once it is gone, so is the connection.
pub async fn serve(stream: Server, common: Common) -> Result<(), ConnectionError> {
    let hello = crate::hello();
    let (reader, writer, client, agreed) = greet(stream, &hello, false).await?;
    log::info!("{} {} connected", client.program, client.version);
    let (outgoing, queue) = mpsc::channel(OUTGOING);
    let lists = agreed.capabilities.contains(TERMINALS);
    let notes = agreed.capabilities.contains(ACCOUNTS);
    let reading = read(reader, &common, (lists, notes), outgoing);
    let writing = write(writer, queue);
    tokio::pin!(writing);
    let end = tokio::select! {
        end = reading => end?,
        written = &mut writing => return written,
    };
    if let End::ShutDown = end {
        // Ends once everything is sent, because `read` has let go of the queue.
        let _ = writing.await;
        common.engine.shut_down().await;
    }
    Ok(())
}

async fn write(mut writer: Writer<Server>, mut queue: mpsc::Receiver<Out>) -> Result<(), ConnectionError> {
    while let Some(message) = queue.recv().await {
        let frame = match message {
            Out::Message(message) => Frame::control(&message)?,
            Out::Frame(frame) => frame,
        };
        writer.send(&frame).await?;
    }
    Ok(())
}

async fn read(
    mut reader: Reader<Server>,
    common: &Common,
    (wants_terminals, wants_accounts): (bool, bool),
    outgoing: mpsc::Sender<Out>,
) -> Result<End, ConnectionError> {
    let Common { engine, terminals, attachments, clones, installs, browsers, machines, profile } = common;
    let mut forwarding: Option<Pin<Box<dyn Future<Output = ()> + Send>>> = None;
    let mut views: BTreeMap<u32, (Arc<View>, AbortHandle)> = BTreeMap::new();
    // What the client sends to the screens it watches. Dropping one ends its relay.
    let mut screens: BTreeMap<u32, mpsc::UnboundedSender<Vec<u8>>> = BTreeMap::new();
    // Which of them are screens of machines, and those the user has the mouse and keyboard of.
    // And whether the window draws a desktop itself there, over RDP.
    let mut spots: BTreeMap<u32, (crate::machines::Spot, bool)> = BTreeMap::new();
    let mut holds: BTreeMap<u32, crate::machines::Held> = BTreeMap::new();
    // Ends with this function, and all of them with it.
    let mut showing = JoinSet::new();
    // What only looks at a folder and is still at it, and what changes one.
    let mut looking = JoinSet::new();
    // What waits for somebody else: a forge, a model, a machine or the user.
    let mut asking = JoinSet::new();
    let stirs = Arc::new(crate::stirs::Stirs::default());
    loop {
        let forwarded = async {
            match &mut forwarding {
                Some(forwarding) => forwarding.await,
                None => std::future::pending().await,
            }
        };
        let frame = tokio::select! {
            frame = reader.next() => match frame? {
                Some(frame) => frame,
                None => return Ok(End::Left),
            },
            () = forwarded => {
                forwarding = None;
                continue;
            }
        };
        while showing.try_join_next().is_some() {}
        while looking.try_join_next().is_some() {}
        while asking.try_join_next().is_some() {}
        if let Some(screen) = screens.get(&frame.channel.0) {
            let _ = screen.send(frame.payload);
            continue;
        }
        if frame.channel != Channel::CONTROL {
            // It may have been closed just now.
            if let Some((view, _)) = views.get(&frame.channel.0)
                && let Some(data) = TerminalData::decode(&frame.payload)
            {
                view.take(data);
            }
            continue;
        }
        let message: ClientMessage = match frame.parse() {
            Ok(message) => message,
            Err(error) => {
                // A newer client may ask for something this version does not know. Tell it, if it can be
                // told which request failed.
                let Some(id) = request_id(&frame) else { return Err(error.into()) };
                let failure = Failure::new(FailureKind::Invalid, error.to_string());
                let _ = outgoing
                    .send(Out::Message(ServerMessage::Response { id, result: Outcome::Err(failure) }))
                    .await;
                continue;
            }
        };
        let mut subscription = None;
        let mut shown = None;
        let mut end = None;
        if changes_a_folder(&message.call) {
            // As when they were answered in turn: nothing looks at a folder while it is put back or removed.
            while looking.join_next().await.is_some() {}
        }
        let (engine, call) = match message.call {
            Call::Within { repository, ask } if is_within(&ask) => (engine.within(repository), *ask),
            call => (engine.clone(), call),
        };
        let result = match call {
            Call::Within { .. } => Err(Reason::NotOffered.into()),
            Call::ProjectFolders { project, addresses } => {
                let look = async move { engine.project_folders(project, addresses).await };
                looking.spawn(answer(message.id, &outgoing, look));
                continue;
            }
            Call::Commit { thread, message: text, write } => {
                let engine = engine.clone();
                let part = Part { message: text, write, paths: None, apart: false };
                later(message.id, &outgoing, async move { engine.commit(thread, part).await });
                continue;
            }
            Call::CommitPart { thread, message: text, write, paths, apart } => {
                let engine = engine.clone();
                let part = Part { message: text, write, paths, apart };
                later(message.id, &outgoing, async move { engine.commit(thread, part).await });
                continue;
            }
            Call::Uncommitted { thread } => {
                let engine = engine.clone();
                looking.spawn(answer(message.id, &outgoing, async move { engine.uncommitted(thread).await }));
                continue;
            }
            Call::DrawPage { path, width, file: true, .. } => {
                let engine = engine.clone();
                later(message.id, &outgoing, async move { engine.draw_file(&path, width).await });
                continue;
            }
            Call::DrawPage { path, width, colors, dark, file: false } => {
                let engine = engine.clone();
                later(
                    message.id,
                    &outgoing,
                    async move { engine.draw_page((&path, width), &colors, dark).await },
                );
                continue;
            }
            Call::Attach { name, data, whole, file } => {
                let attachments = attachments.clone();
                later(
                    message.id,
                    &outgoing,
                    async move { attachments.keep(name, data.0, whole, file).await },
                );
                continue;
            }
            Call::Files { thread } => {
                let engine = engine.clone();
                later(
                    message.id,
                    &outgoing,
                    async move { files::list(engine.folder_of(thread).await?).await },
                );
                continue;
            }
            Call::ProjectFiles { project } => {
                let engine = engine.clone();
                later(message.id, &outgoing, async move {
                    files::list(engine.folder(TerminalPlace::Project { project }).await?).await
                });
                continue;
            }
            Call::IgnoredFiles { project, words } => {
                let engine = engine.clone();
                later(message.id, &outgoing, async move {
                    files::ignored(engine.folder(TerminalPlace::Project { project }).await?, &words).await
                });
                continue;
            }
            Call::TakeFile { project, path } => {
                let engine = engine.clone();
                later(message.id, &outgoing, async move {
                    files::take(engine.folder(TerminalPlace::Project { project }).await?, path).await
                });
                continue;
            }
            Call::PlaceFile { project, path, data } => {
                let engine = engine.clone();
                later(message.id, &outgoing, async move {
                    files::put(engine.folder(TerminalPlace::Project { project }).await?, path, data.0).await
                });
                continue;
            }
            Call::Search { thread, words, how } => {
                let engine = engine.clone();
                later(message.id, &outgoing, async move {
                    files::search(engine.folder_of(thread).await?, &words, how).await
                });
                continue;
            }
            Call::SearchThreads { words, among } => {
                let database = profile.database();
                later(message.id, &outgoing, async move { said::search(database, &words, among).await });
                continue;
            }
            Call::Hosts => {
                let engine = engine.clone();
                later(message.id, &outgoing, async move { engine.hosts().await });
                continue;
            }
            Call::Spent { since } => {
                let engine = engine.clone();
                later(message.id, &outgoing, async move { engine.spent(since).await });
                continue;
            }
            Call::SpentElsewhere { since } => {
                let engine = engine.clone();
                // The first time this reads a lot.
                later(message.id, &outgoing, async move { engine.spent_elsewhere(since, None).await });
                continue;
            }
            Call::CountElsewhere { account, allowed, since } => {
                let engine = engine.clone();
                later(message.id, &outgoing, async move {
                    engine.spent_elsewhere(since, Some((account, allowed))).await
                });
                continue;
            }
            Call::File { thread, path } => {
                let engine = engine.clone();
                later(message.id, &outgoing, async move {
                    files::read(engine.folder_of(thread).await?, path).await
                });
                continue;
            }
            Call::FilePart { thread, path, from } => {
                let engine = engine.clone();
                later(message.id, &outgoing, async move {
                    files::part(engine.folder_of(thread).await?, path, from).await
                });
                continue;
            }
            Call::CreateFile { thread, path } => {
                let engine = engine.clone();
                later(message.id, &outgoing, async move {
                    files::create(engine.folder_of(thread).await?, path).await
                });
                continue;
            }
            Call::MoveFile { thread, from, to } => {
                let engine = engine.clone();
                later(message.id, &outgoing, async move {
                    files::rename(engine.folder_of(thread).await?, from, to).await
                });
                continue;
            }
            Call::SaveFile { thread, path, text, version } => {
                let engine = engine.clone();
                later(message.id, &outgoing, async move {
                    files::save(engine.folder_of(thread).await?, path, text, version).await
                });
                continue;
            }
            Call::Storage => {
                let engine = engine.clone();
                later(message.id, &outgoing, async move { engine.storage().await });
                continue;
            }
            Call::Clear => {
                let engine = engine.clone();
                later(message.id, &outgoing, async move { engine.clear().await });
                continue;
            }
            Call::CleanStorage { path } => {
                let engine = engine.clone();
                later(message.id, &outgoing, async move { engine.clean_storage(path.into()).await });
                continue;
            }
            Call::Push { thread } => {
                let engine = engine.clone();
                later(message.id, &outgoing, async move { engine.push(thread).await });
                continue;
            }
            Call::OpenPull { thread, title, body, draft, write } => {
                let engine = engine.clone();
                later(message.id, &outgoing, async move {
                    engine.open_pull(thread, &title, &body, draft, write).await
                });
                continue;
            }
            Call::ReadyPull { thread, number } => {
                let engine = engine.clone();
                later(message.id, &outgoing, async move { engine.ready_pull(thread, number).await });
                continue;
            }
            Call::MergePull { thread, number, head, how } => {
                let engine = engine.clone();
                later(
                    message.id,
                    &outgoing,
                    async move { engine.merge_pull(thread, number, &head, how).await },
                );
                continue;
            }
            Call::Subscribe { after } => engine.subscribe(after).await.map(|(reply, stream)| {
                subscription = Some(stream);
                reply
            }),
            Call::Run { command, body } => engine.run(command, body).await,
            Call::Conversation { thread, short, parts: true, before } => {
                engine.part(thread, before, short).await
            }
            Call::Conversation { thread, short: true, .. } => engine.short_conversation(thread).await,
            Call::Conversation { thread, short: false, .. } => engine.conversation(thread).await,
            Call::Output { thread, item } => engine.output(thread, item).await,
            Call::Accounts => engine.accounts().await,
            Call::AddAccount { provider, name, account, setup, acp } => {
                let engine = engine.clone();
                later(message.id, &outgoing, async move {
                    let new = New { provider, name, id: account, acp: None };
                    engine.add_account(new, setup, acp).await
                });
                continue;
            }
            Call::AcpAgents { query } => {
                let engine = engine.clone();
                later(message.id, &outgoing, async move { engine.acp_agents(&query).await });
                continue;
            }
            Call::FetchAcp { agent } => {
                let engine = engine.clone();
                later(message.id, &outgoing, async move { engine.fetch_acp(&agent).await });
                continue;
            }
            Call::RenameAccount { account, name } => {
                let engine = engine.clone();
                later(message.id, &outgoing, async move {
                    engine.rename_account(account, name).await?;
                    engine.check_accounts().await
                });
                continue;
            }
            Call::SetUpAccount { account, setup } => {
                let engine = engine.clone();
                later(message.id, &outgoing, async move { engine.set_up_account(account, setup).await });
                continue;
            }
            Call::Upkeep => engine.upkeep(None).await,
            Call::SetUpkeep { upkeep } => engine.upkeep(Some(upkeep)).await,
            Call::Prices => engine.prices(None).await,
            Call::SetPrices { prices } => engine.prices(Some(prices)).await,
            Call::Quotas { read } => {
                let engine = engine.clone();
                later(message.id, &outgoing, async move { engine.quotas(read).await });
                continue;
            }
            Call::AddQuota { label, url, token, token_from } => {
                let engine = engine.clone();
                let add = async move { engine.add_quota(&label, &url, &token, token_from).await };
                later(message.id, &outgoing, add);
                continue;
            }
            Call::RemoveQuota { source } => engine.remove_quota(&source).await,
            Call::SignOutAccount { account } => {
                let engine = engine.clone();
                later(message.id, &outgoing, async move { engine.sign_out_account(account).await });
                continue;
            }
            Call::RemoveAccount { account } => engine.remove_account(account).await,
            Call::CheckAccounts => {
                let engine = engine.clone();
                later(message.id, &outgoing, async move { engine.check_accounts().await });
                continue;
            }
            Call::CheckLimits => {
                let engine = engine.clone();
                later(message.id, &outgoing, async move { engine.check_limits().await });
                continue;
            }
            Call::ResetLimits { account } => {
                let engine = engine.clone();
                later(message.id, &outgoing, async move { engine.reset_limits(&account).await });
                continue;
            }
            // These only look, and Git or the system may take its time for it. A window asks all of them when
            // it opens a thread, and the conversation must not wait for them.
            Call::Repository { project } => {
                let engine = engine.clone();
                looking.spawn(answer(message.id, &outgoing, async move { engine.repository(project).await }));
                continue;
            }
            Call::InitRepository { project } => {
                let engine = engine.clone();
                looking.spawn(whole(answer(message.id, &outgoing, async move {
                    engine.init_repository(project).await
                })));
                continue;
            }
            Call::Switch { project, branch, create } => {
                let engine = engine.clone();
                let switch = async move { engine.switch(project, &branch, create).await };
                looking.spawn(whole(answer(message.id, &outgoing, switch)));
                continue;
            }
            Call::Changes { thread, span, ignore_space, against } => {
                let engine = engine.clone();
                let look =
                    async move { engine.changes(thread, span, ignore_space, against.as_deref()).await };
                looking.spawn(answer(message.id, &outgoing, look));
                continue;
            }
            Call::Compared { thread, against } => {
                let engine = engine.clone();
                let look = async move { engine.compared(thread, against.as_deref()).await };
                looking.spawn(answer(message.id, &outgoing, look));
                continue;
            }
            Call::ChangesSince { thread, since } => {
                let engine = engine.clone();
                let look = async move { engine.changes_since(thread, since).await };
                looking.spawn(answer(message.id, &outgoing, look));
                continue;
            }
            Call::Restore { thread, to } => engine.restore(thread, to).await,
            Call::Discard { thread, since, paths, section, against } => {
                engine.discard(thread, since, &paths, section, against.as_deref()).await
            }
            Call::Outgoing { thread, fetch } => {
                let engine = engine.clone();
                let look = async move { engine.outgoing(thread, fetch).await };
                let set = if fetch { &mut asking } else { &mut looking };
                set.spawn(answer(message.id, &outgoing, look));
                continue;
            }
            Call::ForgeHosts => {
                let engine = engine.clone();
                asking.spawn(answer(message.id, &outgoing, async move { engine.forge_hosts().await }));
                continue;
            }
            Call::GithubYear => {
                let engine = engine.clone();
                asking.spawn(answer(message.id, &outgoing, async move { engine.github_year().await }));
                continue;
            }
            Call::Publish { thread, publish } => {
                let engine = engine.clone();
                later(message.id, &outgoing, async move { engine.publish(thread, publish).await });
                continue;
            }
            Call::PublishProject { project, publish } => {
                let engine = engine.clone();
                later(message.id, &outgoing, async move { engine.publish_project(project, publish).await });
                continue;
            }
            Call::CatchUp { thread } => {
                let engine = engine.clone();
                later(message.id, &outgoing, async move { engine.catch_up(thread).await });
                continue;
            }
            Call::Pull { thread } => {
                let engine = engine.clone();
                asking.spawn(answer(message.id, &outgoing, async move { engine.pull(thread).await }));
                continue;
            }
            Call::Pulls { project, ended, search, most } => {
                let engine = engine.clone();
                let look = async move { engine.pulls(project, ended, search, most).await };
                asking.spawn(answer(message.id, &outgoing, look));
                continue;
            }
            Call::Tracking { project, fetch } => {
                let engine = engine.clone();
                let set = if fetch { &mut asking } else { &mut looking };
                set.spawn(answer(
                    message.id,
                    &outgoing,
                    async move { engine.tracking(project, fetch).await },
                ));
                continue;
            }
            Call::Sync { project } => {
                let engine = engine.clone();
                looking.spawn(whole(answer(
                    message.id,
                    &outgoing,
                    async move { engine.sync(project).await },
                )));
                continue;
            }
            Call::Inbox { all, participating } => {
                let engine = engine.clone();
                let look = async move { engine.inbox(all, participating).await };
                asking.spawn(answer(message.id, &outgoing, look));
                continue;
            }
            Call::ActOnNotice { notice, act } => {
                let engine = engine.clone();
                let look = async move { engine.act_on_notice(notice, act).await };
                asking.spawn(answer(message.id, &outgoing, look));
                continue;
            }
            Call::Issues { project, closed, search, query, most } => {
                let engine = engine.clone();
                let query = query.map_or_else(|| IssueQuery::plain(closed, &search), |it| *it);
                let look = async move { engine.issues(project, query, most).await };
                asking.spawn(answer(message.id, &outgoing, look));
                continue;
            }
            Call::IssueDetail { project, number } => {
                let engine = engine.clone();
                let look = async move { engine.issue_detail(project, number).await };
                asking.spawn(answer(message.id, &outgoing, look));
                continue;
            }
            Call::IssueTemplates { project } => {
                let engine = engine.clone();
                let look = async move { engine.issue_templates(project).await };
                asking.spawn(answer(message.id, &outgoing, look));
                continue;
            }
            Call::CreateIssue { project, title, body, labels, assignees } => {
                let engine = engine.clone();
                let made = IssueTemplate { title, body, labels, assignees, ..IssueTemplate::default() };
                let look = async move { engine.create_issue(project, made).await };
                asking.spawn(answer(message.id, &outgoing, look));
                continue;
            }
            Call::ActOnIssue { project, number, act } => {
                let engine = engine.clone();
                let look = async move { engine.act_on_issue(project, number, act).await };
                asking.spawn(answer(message.id, &outgoing, look));
                continue;
            }
            Call::Runs { project } => {
                let engine = engine.clone();
                asking.spawn(answer(message.id, &outgoing, async move { engine.runs(project).await }));
                continue;
            }
            Call::RunDetail { project, run } => {
                let engine = engine.clone();
                let look = async move { engine.run_detail(project, run).await };
                asking.spawn(answer(message.id, &outgoing, look));
                continue;
            }
            Call::ActOnRun { project, run, act } => {
                let engine = engine.clone();
                let send = async move { engine.act_on_run(project, run, act).await };
                asking.spawn(answer(message.id, &outgoing, send));
                continue;
            }
            Call::Releases { project } => {
                let engine = engine.clone();
                asking.spawn(answer(message.id, &outgoing, async move { engine.releases(project).await }));
                continue;
            }
            Call::ReleaseDetail { project, tag } => {
                let engine = engine.clone();
                let look = async move { engine.release_detail(project, tag).await };
                asking.spawn(answer(message.id, &outgoing, look));
                continue;
            }
            Call::SaveRelease { project, was, release } => {
                let engine = engine.clone();
                let look = async move { engine.save_release(project, was, release).await };
                asking.spawn(answer(message.id, &outgoing, look));
                continue;
            }
            Call::DeleteRelease { project, tag } => {
                let engine = engine.clone();
                let look = async move { engine.delete_release(project, tag).await };
                asking.spawn(answer(message.id, &outgoing, look));
                continue;
            }
            Call::ReleaseNotes { project, tag, target } => {
                let engine = engine.clone();
                let look = async move { engine.release_notes(project, tag, target).await };
                asking.spawn(answer(message.id, &outgoing, look));
                continue;
            }
            Call::Names { project } => {
                let engine = engine.clone();
                looking.spawn(answer(message.id, &outgoing, async move { engine.names(project).await }));
                continue;
            }
            Call::FilesAt { project, at } => {
                let engine = engine.clone();
                looking.spawn(answer(
                    message.id,
                    &outgoing,
                    async move { engine.files_at(project, at).await },
                ));
                continue;
            }
            Call::FileAt { project, commit, path, pull } => {
                let engine = engine.clone();
                let look = async move { engine.file_at(project, commit, path, pull).await };
                asking.spawn(answer(message.id, &outgoing, look));
                continue;
            }
            Call::PullDetail { project, number } => {
                let engine = engine.clone();
                let look = async move { engine.pull_detail(project, number).await };
                asking.spawn(answer(message.id, &outgoing, look));
                continue;
            }
            Call::PullDiff { project, number, commit } => {
                let engine = engine.clone();
                let look = async move { engine.pull_diff(project, number, commit).await };
                asking.spawn(answer(message.id, &outgoing, look));
                continue;
            }
            Call::WriteGuide { project, number } => {
                let engine = engine.clone();
                let begin = async move { engine.write_guide(project, number).await };
                asking.spawn(answer(message.id, &outgoing, begin));
                continue;
            }
            Call::ActOnPull { project, number, act } => {
                let engine = engine.clone();
                let send = async move { engine.act_on_pull(project, number, act).await };
                asking.spawn(answer(message.id, &outgoing, send));
                continue;
            }
            Call::TakePull { project, number, switch } => {
                let engine = engine.clone();
                let take = async move { engine.take_pull(project, number, switch).await };
                looking.spawn(whole(answer(message.id, &outgoing, take)));
                continue;
            }
            Call::Blame { project, file } => {
                let engine = engine.clone();
                let look = async move { engine.blame(project, &file).await };
                looking.spawn(answer(message.id, &outgoing, look));
                continue;
            }
            Call::Steps { project } => {
                let engine = engine.clone();
                let look = async move { engine.steps(project).await };
                looking.spawn(answer(message.id, &outgoing, look));
                continue;
            }
            Call::GoBack { project, to } => {
                let engine = engine.clone();
                later(message.id, &outgoing, async move { engine.go_back(project, &to).await });
                continue;
            }
            Call::History { project, file } => {
                let engine = engine.clone();
                let look = async move { engine.history(project, file.as_deref()).await };
                looking.spawn(answer(message.id, &outgoing, look));
                continue;
            }
            Call::Graph { project, most, lines } => {
                let engine = engine.clone();
                let look = async move { engine.graph(project, most, lines).await };
                looking.spawn(answer(message.id, &outgoing, look));
                continue;
            }
            Call::CommitDiff { project, commit, since } => {
                let engine = engine.clone();
                let look = async move { engine.commit_diff(project, &commit, since.as_deref()).await };
                looking.spawn(answer(message.id, &outgoing, look));
                continue;
            }
            Call::ReviewPull { project, number, head, verdict, body, remarks } => {
                let engine = engine.clone();
                let send =
                    async move { engine.review_pull(project, number, head, verdict, body, remarks).await };
                asking.spawn(answer(message.id, &outgoing, send));
                continue;
            }
            Call::Suggest { project, what, words } => {
                let engine = engine.clone();
                let send = async move { engine.suggest(project, what, words).await };
                asking.spawn(answer(message.id, &outgoing, send));
                continue;
            }
            Call::PullOptions { project } => {
                let engine = engine.clone();
                asking.spawn(answer(
                    message.id,
                    &outgoing,
                    async move { engine.pull_options(project).await },
                ));
                continue;
            }
            Call::EditPull { project, number, edit } => {
                let engine = engine.clone();
                let send = async move { engine.edit_pull(project, number, edit).await };
                asking.spawn(answer(message.id, &outgoing, send));
                continue;
            }
            Call::MergeOnPage { project, number, head, act } => {
                let engine = engine.clone();
                let send = async move { engine.merge_on_page(project, number, head, act).await };
                asking.spawn(answer(message.id, &outgoing, send));
                continue;
            }
            Call::MergeQueue { project } => {
                let engine = engine.clone();
                asking.spawn(answer(message.id, &outgoing, async move { engine.merge_queue(project).await }));
                continue;
            }
            Call::ActOnQueue { project, act } => {
                let engine = engine.clone();
                let change = async move { engine.act_on_queue(project, act).await };
                asking.spawn(answer(message.id, &outgoing, change));
                continue;
            }
            Call::Discuss { project, discussion, act } => {
                let engine = engine.clone();
                let send = async move { engine.discuss(project, discussion, act).await };
                asking.spawn(answer(message.id, &outgoing, send));
                continue;
            }
            Call::CheckLog { project, url } => {
                let engine = engine.clone();
                let look = async move { engine.check_log(project, url).await };
                asking.spawn(answer(message.id, &outgoing, look));
                continue;
            }
            Call::PullArtifacts { project, number, head, page } => {
                let engine = engine.clone();
                let look = async move { engine.pull_artifacts(project, number, &head, page).await };
                asking.spawn(answer(message.id, &outgoing, look));
                continue;
            }
            Call::RemoveWorktree { thread, discard } => {
                let removed = engine.remove_worktree(thread, discard).await;
                if matches!(&removed, Ok(Reply::RemovedWorktree { unsaved }) if unsaved.is_empty()) {
                    // Their folder is gone.
                    terminals.close_in(TerminalPlace::Thread { thread });
                }
                removed
            }
            Call::MoveThread { thread, branch, carry } => engine.move_thread(thread, branch, carry).await,
            Call::MoveThreadTo { thread, project } => engine.move_thread_to(thread, project).await,
            Call::MoveProject { project, root } => engine.move_project(project, root.into()).await,
            Call::SwitchThread { thread, branch, create } => {
                engine.switch_thread(thread, branch, create).await
            }
            Call::WorktreeSetup { project } => engine.worktree_setup(project).await,
            Call::DeclaredActions { project } => engine.declared_actions(project).await,
            Call::SaveWorktreeSetup { project, setup } => engine.save_worktree_setup(project, setup).await,
            Call::Listening { thread } => {
                later(message.id, &outgoing, engine::listening(thread));
                continue;
            }
            Call::Written { thread, task } => {
                let engine = engine.clone();
                later(message.id, &outgoing, async move { engine.written(thread, task).await });
                continue;
            }
            Call::EndProgram { thread, pid, since } => engine::end_program(thread, pid, since).await,
            Call::ReachRepository { address } => {
                later(message.id, &outgoing, async move {
                    let reached = crucible_git::reach(&address).await;
                    reached.map(|()| Reply::Done).map_err(crate::storage::refused)
                });
                continue;
            }
            Call::Folder { path } => {
                later(message.id, &outgoing, async move {
                    let home = std::env::home_dir();
                    let work = tokio::task::spawn_blocking(move || folders::look(&path, home.as_deref()));
                    work.await
                        .map_err(|it| Failure::new(FailureKind::Internal, it.to_string()))?
                        .map(Reply::Folder)
                });
                continue;
            }
            Call::KnownProjects => engine.known_projects().await,
            Call::BringThreads { project } => {
                let engine = engine.clone();
                later(message.id, &outgoing, async move { engine.bring_threads(project).await });
                continue;
            }
            Call::AgentSessions { account, project, after } => {
                let engine = engine.clone();
                let list = async move { engine.agent_sessions(&account, project, after).await };
                later(message.id, &outgoing, list);
                continue;
            }
            Call::BringSession { account, project, session } => {
                let engine = engine.clone();
                let bring = async move { engine.bring_session(&account, project, session).await };
                later(message.id, &outgoing, bring);
                continue;
            }
            Call::ForgetSession { account, project, session } => {
                let engine = engine.clone();
                let forget = async move { engine.forget_session(&account, project, session).await };
                later(message.id, &outgoing, forget);
                continue;
            }
            Call::Skills { account, project } => engine.skills(account, project).await,
            Call::McpTroubles => engine.mcp_troubles(None).await,
            Call::BarServer { name, barred } => engine.mcp_troubles(Some((name, barred))).await,
            Call::SwitchServer { account, name, on } => engine.switch_server(account, name, on).await,
            Call::PauseAgents { paused } => engine.pause_agents(paused).await,
            Call::Tasks => engine.task_links().await,
            // Git takes a while to pack and unpack. Meanwhile the connection goes on.
            Call::HandOut { thread, handover: id } => {
                let engine = engine.clone();
                looking.spawn(answer(
                    message.id,
                    &outgoing,
                    async move { engine.hand_out(thread, id).await },
                ));
                continue;
            }
            Call::HandBack { thread, handover: id } => engine.hand_back(thread, id).await,
            Call::HandedOver { thread, handover: id, to } => engine.handed_over(thread, id, to).await,
            Call::Arrived { thread, handover: id } => engine.arrived(thread, id).await,
            Call::TakeOver { parcel, project, account, from, story } => {
                let engine = engine.clone();
                let work = async move { engine.take_over(*parcel, project, account, from, story).await };
                asking.spawn(answer(message.id, &outgoing, work));
                continue;
            }
            Call::TasksAtOnce { most } => engine.tasks_at_once(most).await,
            Call::AccountTasks => engine.account_tasks(None).await,
            Call::ModelClasses => engine.model_classes(None).await,
            Call::Writing => engine.writing(None).await,
            Call::Guide { url } => Ok(engine.guide(&url)),
            Call::SetWriting { writing } => engine.writing(Some(writing)).await,
            // These ask the service first.
            Call::KeepGenerator { generator } => {
                let engine = engine.clone();
                let look = async move { engine.keep_generator(generator).await };
                asking.spawn(answer(message.id, &outgoing, look));
                continue;
            }
            Call::LookAtGenerator { generator: id } => {
                let engine = engine.clone();
                asking.spawn(answer(
                    message.id,
                    &outgoing,
                    async move { engine.look_at_generator(&id).await },
                ));
                continue;
            }
            Call::TryGenerator { generator: id, model } => {
                let engine = engine.clone();
                let look = async move { engine.try_generator(&id, &model).await };
                asking.spawn(answer(message.id, &outgoing, look));
                continue;
            }
            Call::SwitchGenerator { generator: id, on } => {
                engine.change_generators(crate::generators::Change::Switch(id, on)).await
            }
            Call::RemoveGenerator { generator: id } => {
                engine.change_generators(crate::generators::Change::Forget(id)).await
            }
            Call::WriteTitle { thread } => {
                let engine = engine.clone();
                asking.spawn(answer(message.id, &outgoing, async move { engine.write_title(thread).await }));
                continue;
            }
            Call::SecretStores { change } => engine.secret_stores(change).await,
            Call::CheckSecret { secret } => {
                let engine = engine.clone();
                // Somebody may have to unlock it first.
                asking.spawn(answer(message.id, &outgoing, async move { engine.check_secret(secret).await }));
                continue;
            }
            Call::KeepKey { key, from } => {
                let engine = engine.clone();
                asking.spawn(answer(message.id, &outgoing, async move { engine.keep_key(key, from).await }));
                continue;
            }
            Call::AnswerSecret { thread, request, values, from } => {
                let engine = engine.clone();
                asking.spawn(answer(message.id, &outgoing, async move {
                    engine.answer_secret(thread, request, values, from).await
                }));
                continue;
            }
            Call::Services => engine.services(None).await,
            Call::SignInTo { key } => {
                let engine = engine.clone();
                // It asks the server first.
                let look = async move { engine.sign_in_to(key).await };
                asking.spawn(answer(message.id, &outgoing, look));
                continue;
            }
            Call::SignOutOf { host } => engine.services(Some(crate::services::Change::Forget(host))).await,
            Call::McpSetups => engine.mcp_setups(None).await,
            Call::McpStates { fresh } => {
                let engine = engine.clone();
                asking.spawn(answer(message.id, &outgoing, async move { engine.mcp_states(fresh).await }));
                continue;
            }
            Call::McpSignIn { name, project } => {
                let engine = engine.clone();
                let page = async move { engine.mcp_sign_in(&name, project).await };
                asking.spawn(answer(message.id, &outgoing, page));
                continue;
            }
            Call::McpSignedIn { name, project, address } => {
                let engine = engine.clone();
                let done = async move { engine.mcp_signed_in(&name, project, &address).await };
                asking.spawn(answer(message.id, &outgoing, done));
                continue;
            }
            Call::McpSignOut { name, project } => {
                let engine = engine.clone();
                let done = async move { engine.mcp_sign_out(&name, project).await };
                asking.spawn(answer(message.id, &outgoing, done));
                continue;
            }
            Call::McpFound => {
                let engine = engine.clone();
                asking.spawn(answer(message.id, &outgoing, async move { engine.mcp_found().await }));
                continue;
            }
            Call::SetUpMcp { server } => {
                engine.mcp_setups(Some(crate::engine::McpChange::Set(Box::new(server)))).await
            }
            Call::RemoveMcp { name, project } => {
                engine.mcp_setups(Some(crate::engine::McpChange::Remove(name, project))).await
            }
            Call::ModelClass { account, model, class } => {
                engine.model_classes(Some((account, model, class))).await
            }
            Call::Advised { thread, on } => engine.advised(thread, on).await,
            Call::Team { thread, team, template } => engine.set_team(thread, team, template).await,
            Call::TeamTemplates => engine.team_templates(None).await,
            Call::SaveTeamTemplate { template } => {
                engine.team_templates(Some(crate::engine::TemplateChange::Set(Box::new(template)))).await
            }
            Call::RemoveTeamTemplate { name, project } => {
                engine.team_templates(Some(crate::engine::TemplateChange::Remove(name, project))).await
            }
            Call::AccountTasksAtOnce { account, most } => engine.account_tasks(Some((account, most))).await,
            Call::Power { restart } => {
                asking.spawn(answer(message.id, &outgoing, async move {
                    match crate::power::now(restart).await {
                        Ok(()) => Ok(Reply::Done),
                        Err(said) => Err(Failure::new(FailureKind::NotAllowed, said)),
                    }
                }));
                continue;
            }
            Call::Stirred { thread } => {
                asking.spawn(answer(message.id, &outgoing, stirs.next(engine.clone(), thread)));
                continue;
            }
            Call::Load => {
                let data = profile.data().to_owned();
                asking.spawn(answer(message.id, &outgoing, async move {
                    Ok(Reply::Load(crate::load::now(&data).await))
                }));
                continue;
            }
            Call::Vms => {
                asking.spawn(answer(message.id, &outgoing, async { Ok(Reply::Vms(crate::vm::all().await)) }));
                continue;
            }
            Call::VmAct { vm, act } => {
                asking.spawn(answer(message.id, &outgoing, async move {
                    crate::vm::act(&vm, &act).await.map_err(|it| Failure::new(FailureKind::Conflict, it))?;
                    Ok(Reply::Vms(crate::vm::all().await))
                }));
                continue;
            }
            Call::ToolGroups => engine.tool_groups(None).await,
            Call::RevokeTools { leaves } => engine.revoke_tools(leaves).await,
            Call::SwitchToolGroup { group, on } => engine.tool_groups(Some((group, on))).await,
            Call::LocalModel { model, act } => {
                later(message.id, &outgoing, async move {
                    crate::local::act(&model, act)
                        .await
                        .map_err(|it| Failure::new(FailureKind::Conflict, it))?;
                    Ok(Reply::Local(crate::local::all().await))
                });
                continue;
            }
            Call::Llama { start } => {
                asking.spawn(answer(message.id, &outgoing, async move {
                    let done = match start {
                        Some(start) if start.free_gpu && start.gpu_layers > 0 => {
                            match crate::local::unload_all().await {
                                Ok(()) => crate::llama::start(start),
                                Err(said) => Err(format!("Ollama did not free the graphics card: {said}")),
                            }
                        }
                        Some(start) => crate::llama::start(start),
                        None => crate::llama::stop().await,
                    };
                    done.map_err(|it| Failure::new(FailureKind::Conflict, it))?;
                    // What it writes first comes right away.
                    tokio::time::sleep(std::time::Duration::from_millis(300)).await;
                    Ok(Reply::Local(crate::local::all().await))
                }));
                continue;
            }
            Call::Local => {
                asking.spawn(answer(message.id, &outgoing, async {
                    Ok(Reply::Local(crate::local::all().await))
                }));
                continue;
            }
            Call::SwitchPlugin { account, plugin, on } => {
                engine.switch_server(account, format!("{}{plugin}", crucible_agent::PLUGIN), on).await
            }
            Call::SwitchSkill { account, name, on } => {
                engine.switch_server(account, format!("{}{name}", crucible_agent::SKILL), on).await
            }
            Call::OwnTools { token } => engine.own_tools(token).await,
            // These take minutes, or wait for the user, and stop with the agent that asked.
            Call::UseTool { token, name, arguments }
                if crate::machines::agents::ALL.contains(&name.as_str())
                    || name == crate::machines::agents::BACK
                    || crate::html::TOOLS.contains(&name.as_str())
                    || crate::own::waits(&name) =>
            {
                let engine = engine.clone();
                asking.spawn(answer(message.id, &outgoing, async move {
                    engine.use_tool(token, name, arguments).await
                }));
                continue;
            }
            Call::UseTool { token, name, arguments } => engine.use_tool(token, name, arguments).await,
            Call::SkipSetup { thread } => engine.skip_setup(thread).await,
            Call::RemoveLeftover { path, discard } => engine.remove_leftover(path.as_ref(), discard).await,
            Call::OpenTerminal {
                terminal,
                place,
                columns,
                rows,
                colors,
                program,
                action,
                login,
                server,
                afar,
            } => match engine.around(place).await {
                Ok(around) => {
                    let starts = match (action, program) {
                        _ if login.is_some() && server.is_some() => {
                            let server = server.unwrap_or_default();
                            engine.server_sign_in(login.unwrap_or_default(), &server).await
                        }
                        _ if login.is_some() => engine.sign_in(login.unwrap_or_default(), afar).await,
                        (Some(name), _) => engine.action(place, name).await.map(Starts::Action),
                        (None, Some(program)) => programs::named(&program).map(Starts::Program),
                        (None, None) => Ok(Starts::Shell),
                    };
                    starts
                        .and_then(|it| terminals.open(terminal, place, around, (columns, rows), colors, it))
                        .map(|()| Reply::Done)
                }
                Err(failure) => Err(failure),
            },
            Call::CloneProject { project, address, folder, within } => {
                let (engine, begun) = (engine.clone(), clones.begin(project, folder, &within));
                later(message.id, &outgoing, async move { begun?.run(engine, &address).await });
                continue;
            }
            Call::CloneBeside { project, clone, address, folder } => {
                let (engine, begun) = (engine.clone(), clones.begin(clone, folder, ""));
                later(message.id, &outgoing, async move { begun?.beside(engine, project, &address).await });
                continue;
            }
            Call::CreateProject { project, folder } => {
                let engine = engine.clone();
                later(message.id, &outgoing, clones::create(engine, project, folder.into()));
                continue;
            }
            Call::StopClone { project } => clones.stop(project),
            Call::Clones => Ok(clones.list()),
            Call::Underway { thread } => Ok(engine.underway(thread)),
            Call::Installs { fresh } => {
                let (engine, installs) = (engine.clone(), installs.clone());
                asking.spawn(answer(
                    message.id,
                    &outgoing,
                    async move { installs.list(&engine, fresh).await },
                ));
                continue;
            }
            Call::Install { provider } => {
                let (engine, begun) = (engine.clone(), installs.begin(&provider));
                later(message.id, &outgoing, async move { begun?.run(engine).await });
                continue;
            }
            Call::Programs => {
                Ok(Reply::Programs { programs: programs::all().into_iter().map(|it| it.program).collect() })
            }
            Call::CloseTerminal { terminal } => {
                terminals.close(terminal);
                Ok(Reply::Done)
            }
            Call::WatchTerminal { channel, .. } if channel == Channel::CONTROL.0 => {
                Err(Failure::new(FailureKind::Invalid, "this channel is taken"))
            }
            Call::WatchTerminal { terminal, channel } => terminals.view(terminal).map(|view| {
                shown = Some((channel, Arc::new(view)));
                Reply::Done
            }),
            Call::WatchScreen { channel, .. }
                if channel == Channel::CONTROL.0
                    || views.contains_key(&channel)
                    || screens.contains_key(&channel) =>
            {
                Err(Failure::new(FailureKind::Invalid, "this channel is taken"))
            }
            Call::WatchScreen { vm, channel } => {
                let (input, taken) = mpsc::unbounded_channel();
                screens.insert(channel, input);
                let outgoing_ = outgoing.downgrade();
                asking.spawn(answer(message.id, &outgoing, async move {
                    let address =
                        crate::vm::screen(&vm).await.map_err(|it| Failure::new(FailureKind::NotFound, it))?;
                    let stream = tokio::net::TcpStream::connect(address).await.map_err(|it| {
                        Failure::new(FailureKind::NotFound, format!("the screen of {vm}: {it}"))
                    })?;
                    let (from, to) = stream.into_split();
                    tokio::spawn(relay(from, to, Start::default(), Channel(channel), taken, outgoing_));
                    Ok(Reply::Done)
                }));
                continue;
            }
            Call::WatchMachineScreen { channel, .. } | Call::WatchDesktop { channel, .. }
                if channel == Channel::CONTROL.0
                    || views.contains_key(&channel)
                    || screens.contains_key(&channel) =>
            {
                Err(Failure::new(FailureKind::Invalid, "this channel is taken"))
            }
            Call::WatchMachineScreen { machine, vm, channel } => {
                let (input, taken) = mpsc::unbounded_channel();
                screens.insert(channel, input);
                spots.insert(channel, ((machine.clone(), vm.clone()), false));
                let (machines, outgoing_) = (machines.clone(), outgoing.downgrade());
                asking.spawn(answer(message.id, &outgoing, async move {
                    let screen = machines.screen(&machine, vm.as_deref()).await?;
                    pass(screen, Start::SIGNED_IN, Channel(channel), taken, outgoing_)
                }));
                continue;
            }
            Call::OpenDesktop { machine, vm } => {
                let machines = machines.clone();
                // It goes on without the window, or a copy would be left half set up.
                later(message.id, &outgoing, async move {
                    machines.open_desktop(&machine, vm.as_deref()).await.map(Reply::Desktop)
                });
                continue;
            }
            Call::WayIn { machine, vm } => {
                let machines = machines.clone();
                asking.spawn(answer(message.id, &outgoing, async move {
                    machines.way_in(&machine, vm.as_deref()).await.map(Reply::WayIn)
                }));
                continue;
            }
            Call::WatchDesktop { machine, vm, port, channel } => {
                let (input, taken) = mpsc::unbounded_channel();
                let desktop = machines.desktop(&machine, vm.as_deref(), port);
                desktop.and_then(|it| {
                    pass(it, Start::default(), Channel(channel), taken, outgoing.downgrade())?;
                    screens.insert(channel, input);
                    spots.insert(channel, ((machine, vm), true));
                    Ok(Reply::Done)
                })
            }
            Call::Machines { watched } => Ok(Reply::Machines { machines: machines.all(watched) }),
            Call::SaveMachine { machine } => {
                machines.save(*machine).map(|()| Reply::Machines { machines: machines.all(true) })
            }
            Call::RemoveMachine { machine: id } => {
                machines.remove(&id).map(|()| Reply::Machines { machines: machines.all(true) })
            }
            Call::TryMachine { machine } => {
                let machines = machines.clone();
                asking.spawn(answer(message.id, &outgoing, async move {
                    Ok(Reply::MachineSeen(Box::new(machines.try_out(*machine).await?)))
                }));
                continue;
            }
            Call::MachineAct { machine: id, act } => {
                let machines = machines.clone();
                later(message.id, &outgoing, async move {
                    machines.act(&id, act).await?;
                    Ok(Reply::Machines { machines: machines.all(true) })
                });
                continue;
            }
            Call::ClearProfile { profile } => {
                let browsers = browsers.clone();
                asking.spawn(answer(message.id, &outgoing, async move {
                    browsers.clear(profile).await.map(|()| Reply::Done)
                }));
                continue;
            }
            Call::Browse { project, thread, profile, act } => {
                let (browsers, engine) = (browsers.clone(), engine.clone());
                asking.spawn(answer(message.id, &outgoing, async move {
                    browsers.act(engine.browser_place(project, thread, profile).await, act).await
                }));
                continue;
            }
            Call::WatchBrowser { channel, .. }
                if channel == Channel::CONTROL.0
                    || views.contains_key(&channel)
                    || screens.contains_key(&channel) =>
            {
                Err(Failure::new(FailureKind::Invalid, "this channel is taken"))
            }
            Call::WatchBrowser { project, thread, profile, tab, channel, width, height, scale, answers } => {
                let (input, taken) = mpsc::unbounded_channel();
                screens.insert(channel, input);
                let (browsers, engine, outgoing_) = (browsers.clone(), engine.clone(), outgoing.downgrade());
                let watched = crate::browser::Watched { tab, channel, width, height, scale, answers };
                asking.spawn(answer(message.id, &outgoing, async move {
                    let place = engine.browser_place(project, thread, profile).await;
                    browsers.watch(place, watched, taken, outgoing_).await.map(|()| Reply::Done)
                }));
                continue;
            }
            Call::UnwatchScreen { channel } => {
                screens.remove(&channel);
                spots.remove(&channel);
                holds.remove(&channel);
                Ok(Reply::Done)
            }
            Call::HoldScreen { channel, held } => {
                match spots.get(&channel).filter(|_| held) {
                    Some((spot, desktop)) if !holds.contains_key(&channel) => {
                        holds.insert(channel, machines.hold(spot.clone(), *desktop));
                    }
                    Some(_) => {}
                    None => drop(holds.remove(&channel)),
                }
                Ok(Reply::Done)
            }
            Call::UnwatchTerminal { channel } => {
                if let Some((_, forwarding)) = views.remove(&channel) {
                    forwarding.abort();
                }
                Ok(Reply::Done)
            }
            Call::LastStorage => engine.last_storage().await,
            Call::Status => engine.status().await.map(|reply| match reply {
                Reply::Status(status) => {
                    Reply::Status(Status { terminals: terminals.count() as u32, ..status })
                }
                other => other,
            }),
            Call::RestoreDatabase { .. } => Err(Failure::from(Reason::NotBroken)),
            Call::Logs { lines } => match logfile::tail(&profile.log(), lines as usize) {
                Ok(lines) => Ok(Reply::Logs { lines }),
                Err(error) => Err(Failure::new(FailureKind::Internal, error.to_string())),
            },
            Call::Shutdown => {
                end = Some(End::ShutDown);
                Ok(Reply::ShuttingDown)
            }
        };
        if result.is_err() && engine.has_stopped() {
            // Not an answer: the client repeats its command to the next daemon.
            return Ok(End::Left);
        }
        let result = match result {
            Ok(reply) => Outcome::Ok(reply),
            Err(failure) => Outcome::Err(failure),
        };
        if outgoing.send(Out::Message(ServerMessage::Response { id: message.id, result })).await.is_err() {
            return Ok(End::Left);
        }
        if let Some(end) = end {
            return Ok(end);
        }
        // Only now, so that events follow the answer they belong to.
        if let Some(stream) = subscription {
            let list = wants_terminals.then(|| terminals.list());
            let accounts = wants_accounts.then(crucible_agent::process::changes);
            forwarding = Some(Box::pin(forward(stream, list, accounts, outgoing.clone())));
        }
        if let Some((channel, view)) = shown {
            let showing = showing.spawn(show(view.clone(), Channel(channel), outgoing.clone()));
            if let Some((_, before)) = views.insert(channel, (view, showing)) {
                before.abort();
            }
        }
    }
}

/// Answers once it is done, while other requests go on. It is also finished if the client leaves, and does not
/// keep the connection open.
fn later(
    id: u64,
    outgoing: &mpsc::Sender<Out>,
    work: impl Future<Output = Result<Reply, Failure>> + Send + 'static,
) {
    tokio::spawn(answer(id, outgoing, work));
}

/// Finishes the work also if nobody waits for it any more. Git leaves a folder half changed if it is ended.
async fn whole(work: impl Future<Output = ()> + Send + 'static) {
    let _ = tokio::spawn(work).await;
}

/// Does the work and sends what came of it, if the client is still there.
fn answer(
    id: u64,
    outgoing: &mpsc::Sender<Out>,
    work: impl Future<Output = Result<Reply, Failure>> + Send + 'static,
) -> impl Future<Output = ()> + Send + 'static {
    let outgoing = outgoing.downgrade();
    async move {
        let result = match work.await {
            Ok(reply) => Outcome::Ok(reply),
            Err(failure) => Outcome::Err(failure),
        };
        if let Some(outgoing) = outgoing.upgrade() {
            let _ = outgoing.send(Out::Message(ServerMessage::Response { id, result })).await;
        }
    }
}

/// Whether a call puts a folder back to an earlier state, moves it or takes it away.
/// What can be asked about any repository of a project. The rest is about a thread's own folder.
fn is_within(call: &Call) -> bool {
    matches!(
        call,
        Call::Changes { .. }
            | Call::Compared { .. }
            | Call::Outgoing { .. }
            | Call::Uncommitted { .. }
            | Call::Commit { .. }
            | Call::CommitPart { .. }
            | Call::Push { .. }
            | Call::Publish { .. }
            | Call::CatchUp { .. }
            | Call::Pull { .. }
            | Call::OpenPull { .. }
            | Call::ReadyPull { .. }
            | Call::MergePull { .. }
    )
}

fn changes_a_folder(call: &Call) -> bool {
    use Call::{Discard, MoveThread, RemoveLeftover, RemoveWorktree, Restore};
    matches!(
        call,
        Discard { .. } | MoveThread { .. } | RemoveLeftover { .. } | RemoveWorktree { .. } | Restore { .. }
    )
}

fn request_id(frame: &Frame) -> Option<u64> {
    #[derive(serde::Deserialize)]
    struct Id {
        id: u64,
    }
    frame.parse::<Id>().ok().map(|it| it.id)
}

/// What the client is told and may answer before the server of a screen hears anything.
#[derive(Clone, Copy, Default)]
struct Start {
    says: &'static [u8],
    hears: usize,
}

impl Start {
    /// The daemon signed in already.
    const SIGNED_IN: Self = Self { says: crate::machines::WELCOME, hears: crate::machines::ANSWERED };
}

/// The same for a program that is connected to the screen, which ends with it.
fn pass(
    mut screen: tokio::process::Child,
    start: Start,
    channel: Channel,
    taken: mpsc::UnboundedReceiver<Vec<u8>>,
    outgoing: mpsc::WeakSender<Out>,
) -> Result<Reply, Failure> {
    let (from, to) = screen.stdout.take().zip(screen.stdin.take()).ok_or(Reason::NoMachineScreen)?;
    tokio::spawn(async move {
        relay(from, to, start, channel, taken, outgoing).await;
        let _ = screen.kill().await;
    });
    Ok(Reply::Done)
}

/// Passes the bytes of a screen both ways until either side ends. Then an empty frame tells the client.
/// Holds on to the connection only weakly, so that it does not keep it open.
async fn relay(
    mut from: impl tokio::io::AsyncRead + Unpin,
    mut to: impl tokio::io::AsyncWrite + Unpin,
    Start { says, mut hears }: Start,
    channel: Channel,
    mut taken: mpsc::UnboundedReceiver<Vec<u8>>,
    outgoing: mpsc::WeakSender<Out>,
) {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    if !says.is_empty() {
        let Some(outgoing) = outgoing.upgrade() else { return };
        if outgoing.send(Out::Frame(Frame { channel, payload: says.to_vec() })).await.is_err() {
            return;
        }
    }
    let mut buffer = vec![0; 64 * 1024];
    loop {
        tokio::select! {
            read = from.read(&mut buffer) => {
                let payload = match read {
                    Ok(0) | Err(_) => Vec::new(),
                    Ok(count) => buffer[..count].to_vec(),
                };
                let ended = payload.is_empty();
                let Some(outgoing) = outgoing.upgrade() else { return };
                if outgoing.send(Out::Frame(Frame { channel, payload })).await.is_err() || ended {
                    return;
                }
            }
            sent = taken.recv() => match sent {
                Some(bytes) if !bytes.is_empty() => {
                    let answers = hears.min(bytes.len());
                    hears -= answers;
                    if to.write_all(&bytes[answers..]).await.is_err() || to.flush().await.is_err() {
                        return;
                    }
                }
                _ => return,
            },
        }
    }
}

/// The terminal's screen and then its output. Starts again from the screen whenever the client is too slow.
async fn show(view: Arc<View>, channel: Channel, outgoing: mpsc::Sender<Out>) {
    while let Some((start, mut live)) = view.start() {
        if outgoing.send(Out::Frame(Frame { channel, payload: start })).await.is_err() {
            return;
        }
        loop {
            let payload = match live.recv().await {
                Ok(data) => data.to_vec(),
                Err(RecvError::Lagged(_)) => break,
                Err(RecvError::Closed) => return,
            };
            if outgoing.send(Out::Frame(Frame { channel, payload })).await.is_err() {
                return;
            }
        }
    }
}

async fn forward(
    mut stream: Subscription,
    mut terminals: Option<watch::Receiver<Vec<Terminal>>>,
    mut accounts: Option<watch::Receiver<u64>>,
    outgoing: mpsc::Sender<Out>,
) {
    for (seq, event) in stream.backlog {
        if outgoing.send(Out::Message(ServerMessage::Event { seq, event: Box::new(event) })).await.is_err() {
            return;
        }
    }
    if let Some(terminals) = &mut terminals {
        terminals.mark_changed();
    }
    loop {
        let news = async {
            if let Some(terminals) = &mut terminals
                && terminals.changed().await.is_ok()
            {
                return terminals.borrow_and_update().clone();
            }
            std::future::pending().await
        };
        let known = async {
            if let Some(accounts) = &mut accounts
                && accounts.changed().await.is_ok()
            {
                return;
            }
            std::future::pending().await
        };
        let message = tokio::select! {
            event = stream.live.recv() => match event {
                Ok((seq, event)) => ServerMessage::Event { seq, event: Box::new(event) },
                // The client subscribes again and catches up from the store.
                Err(RecvError::Lagged(_)) => {
                    let _ = outgoing.send(Out::Message(ServerMessage::Lagged)).await;
                    return;
                }
                Err(RecvError::Closed) => return,
            },
            terminals = news => ServerMessage::Terminals { terminals },
            () = known => ServerMessage::AccountsChanged,
        };
        if outgoing.send(Out::Message(message)).await.is_err() {
            return;
        }
    }
}

#[cfg(test)]
mod tests {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    use super::*;

    #[tokio::test]
    async fn a_screen_is_passed_through_both_ways_until_it_ends() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let stream = tokio::net::TcpStream::connect(listener.local_addr().unwrap()).await.unwrap();
        let (mut screen, _) = listener.accept().await.unwrap();
        let (outgoing, mut sent) = mpsc::channel(8);
        let (input, taken) = mpsc::unbounded_channel();
        let (from, to) = stream.into_split();
        let start = Start::default();
        let relaying = tokio::spawn(relay(from, to, start, Channel(7), taken, outgoing.downgrade()));
        screen.write_all(b"RFB 003.008\n").await.unwrap();
        let Some(Out::Frame(frame)) = sent.recv().await else { panic!("no frame") };
        assert_eq!((frame.channel, frame.payload.as_slice()), (Channel(7), &b"RFB 003.008\n"[..]));
        input.send(b"RFB 003.008\n".to_vec()).unwrap();
        let mut back = [0; 12];
        screen.read_exact(&mut back).await.unwrap();
        assert_eq!(&back, b"RFB 003.008\n");
        drop(screen);
        let Some(Out::Frame(frame)) = sent.recv().await else { panic!("no end") };
        assert!(frame.payload.is_empty());
        relaying.await.unwrap();
    }

    #[tokio::test]
    async fn a_screen_the_daemon_signed_in_to_looks_like_one_without_a_password() {
        let (near, mut screen) = tokio::io::duplex(1024);
        let (from, to) = tokio::io::split(near);
        let (outgoing, mut sent) = mpsc::channel(8);
        let (input, taken) = mpsc::unbounded_channel();
        tokio::spawn(relay(from, to, Start::SIGNED_IN, Channel(7), taken, outgoing.downgrade()));
        let Some(Out::Frame(frame)) = sent.recv().await else { panic!("no frame") };
        assert_eq!(frame.payload, crate::machines::WELCOME);
        // Its version, its choice and that it shares the screen, however they are cut.
        input.send(b"RFB 003.0".to_vec()).unwrap();
        input.send(b"08\n\x01\x01rest".to_vec()).unwrap();
        let mut heard = [0; 5];
        screen.read_exact(&mut heard).await.unwrap();
        assert_eq!(&heard, b"\x01rest");
    }

    #[tokio::test]
    async fn a_screen_nobody_watches_any_more_lets_go() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let stream = tokio::net::TcpStream::connect(listener.local_addr().unwrap()).await.unwrap();
        let (_screen, _) = listener.accept().await.unwrap();
        let (outgoing, _sent) = mpsc::channel(8);
        let (input, taken) = mpsc::unbounded_channel::<Vec<u8>>();
        let (from, to) = stream.into_split();
        let start = Start::default();
        let relaying = tokio::spawn(relay(from, to, start, Channel(7), taken, outgoing.downgrade()));
        drop(input);
        tokio::time::timeout(std::time::Duration::from_secs(5), relaying).await.unwrap().unwrap();
    }
}
