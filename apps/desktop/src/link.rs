//! The connection to the daemon, on a thread of its own so that the window never waits for it.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use anyhow::Result;
use crucible_client::forward::{Forward, Refusal};
use crucible_client::ssh::{Found as Brought, Host, Keys, Trouble, program_for};
use crucible_client::{Client, ClientError, Profile, Route, Sink, Update, Watching};
use crucible_diff::{Kinds, by_kind};
use crucible_files::{Change, Save};
use crucible_proto::message::Status;
use crucible_proto::{
    Account, AcpListed, AgentSessions, Attachment, Blob, Call, Changes, Cloning, Command, Compared, Content,
    Conversation, Cookies, Discussing, Elsewhere, Failure, FailureKind, Files, Folder, ForgeHost, Found,
    GithubYear, GuideNow, Issue, IssueAct, IssueDetail, IssueQuery, IssueTemplate, Kept, KnownProject,
    LineRemark, Listening, Logged, Measured, MergeAct, MergeQueue, Merging, Named, Notice, NoticeAct,
    Outgoing, Program, ProjectAction, ProjectFolder, ProjectId, Publish, Published, Pull, PullAct,
    PullArtifacts, PullDetail, PullEdit, PullOptions, PullQuery, PullWhich, QueueAct, Reason, Release,
    ReleaseDetail, ReleaseDraft, Reply, Repository, RequestId, Run, RunAct, RunDetail, Said, SecretReference,
    SecretStore, SecretStoreChange, Section, Server, Skill, Span, Spent, Strictly, Suggest, Suggested,
    TerminalData, TerminalId, TerminalPlace, ThreadId, Time, ToolLeave, Touched, TurnId, Underway, Verdict,
    WorktreeSetup, Writing, WritingNow,
};
use crucible_proto::{ItemId, Prices};
use tokio::sync::{mpsc, oneshot};

pub use self::repository::Spot;
use self::repository::{Ask, Asker};
use crate::attach::plain;
use crate::commit::Part;
use crate::enlarged::Layer;
use crate::hosts::Asked;
use crate::others::{Homes, Thing};
use crate::preparing::Known;
use crate::reason::own;
use crate::reviews::Weight;
use crate::said::Seeker;
use crate::screen::{Heard, Shown};
use crate::tracked::Listed;
use crate::worktree::Tree;

pub mod copy;
pub mod fetch;
pub mod repository;

/// Which pull requests of a project are wanted, and how many at most.
#[derive(Clone, Debug, PartialEq)]
pub struct PullsAsked {
    pub query: PullQuery,
    pub most: u16,
}

#[derive(Clone, Debug, Default)]
pub struct PullsFound {
    pub pulls: Vec<Pull>,
    /// There are more than were asked for.
    pub more: bool,
}

/// Which issues were asked for, and how many at most.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct IssuesAsked {
    pub query: IssueQuery,
    pub most: u16,
}

#[derive(Clone, Debug, Default)]
pub struct IssuesFound {
    pub issues: Vec<Issue>,
    /// There are more than were asked for.
    pub more: bool,
}

/// What the window hears from the daemon.
pub enum News {
    Update(Box<Update>),
    /// The system gave no window to show a screen in.
    NoWindow,
    /// A screen on that computer has nothing to show over RDP.
    NoDesktop(crate::vms::Home, Shown),
    Conversation(ThreadId, Conversation),
    Accounts(Vec<Account>),
    /// From the daemon of another computer, by its address.
    Other(Arc<str>, Box<Update>),
    OtherAccounts(Arc<str>, Vec<Account>),
    OtherLoad(Arc<str>, Result<crucible_proto::Load, Failure>),
    Looked(Host, Result<Brought, Trouble>),
    Keys(Host, Result<Keys, Trouble>),
    /// The new daemon is on that computer, or not. An inner `None` says that this program brings none for it.
    Renewed(Arc<str>, Result<(), Option<Trouble>>),
    /// The port of that computer is reached from here, as long as what came with it is kept.
    Forwarded(Arc<str>, u16, Result<Forward, Refusal>),
    /// For the path that was asked for.
    Folder(Option<Arc<str>>, String, Result<Folder, Failure>),
    /// Whether the repository at this address could be cloned.
    Reached(String, Result<(), Failure>),
    /// The last is whether there is one without a commit yet.
    Repository(ProjectId, Option<Repository>, bool),
    ProjectFolders(ProjectId, Listed),
    /// Its other repositories, with what they can be cloned from.
    Clonable(ProjectId, Vec<ProjectFolder>),
    Initialized(ProjectId, Result<(Option<Repository>, bool), Failure>),
    /// What the commit or push of a thread is at.
    Underway(ThreadId, Underway),
    /// The same about another repository of the thread's project.
    Within(String, Box<News>),
    /// It works somewhere else now, or why not.
    MovedThread(ThreadId, Result<(), Failure>),
    /// It is on another branch now.
    Switched(ThreadId, Result<(), Failure>),
    Relocated(ThreadId, Result<(), Failure>),
    /// A project goes on in another folder, or not.
    Rehomed(Result<(), Failure>),
    /// What is in the folder of a thread, if it is there.
    Stands(ThreadId, String, Result<Folder, Failure>),
    /// The conversation of a thread that is to be copied.
    ToCopy(ThreadId, Conversation),
    /// All of a conversation that was shown before, in parts, the end first.
    Reloaded(ThreadId, Vec<Conversation>),
    /// What was before a place in a conversation, or why it is not there.
    Earlier(ThreadId, u64, Result<Conversation, Failure>),
    /// All that a tool gave back, or why it is not there.
    Output(ThreadId, ItemId, Result<String, Failure>),
    /// How the project wants new worktrees made ready.
    Setup(ProjectId, Known),
    /// What the project's file offers. `None` if it cannot be used.
    Declared(ProjectId, Option<Vec<ProjectAction>>),
    /// A page of a conversation as pictures, and how high it is.
    PageDrawn(crate::html::Asked, Result<(Vec<Blob>, u32), Failure>),
    Skills((String, Option<ProjectId>), Vec<Skill>, Vec<Server>, Vec<crucible_proto::Plugin>),
    Local(Result<crucible_proto::Local, Failure>),
    /// A model could not be loaded, unloaded or deleted. What was known stays.
    LocalFailed(Failure),
    /// A new title is there, or why not.
    Retitled(ThreadId, Option<Failure>),
    Load(Result<crucible_proto::Load, Failure>),
    /// What a daemon answered to a step of a handover.
    Hand(Result<Reply, Failure>),
    /// The virtual machines of a computer, `None` for this one, and whether it answers an order.
    Vms(Option<Arc<str>>, Result<crucible_proto::Vms, Failure>, bool),
    /// What a computer said of the machines it looks after, `None` for this one, and what it was asked for.
    Hosts(Option<Arc<str>>, Asked, Result<Reply, Failure>),
    /// Tasks, the threads with an advisor, those that lead a team, and those with a template of the user's own.
    /// And the computer that they are on, `None` for this one.
    Tasks(
        Option<Arc<str>>,
        Vec<crucible_proto::TaskLink>,
        Vec<ThreadId>,
        Vec<(ThreadId, crucible_proto::Team)>,
        Vec<(ThreadId, String)>,
    ),
    /// The user's own team templates, or why a change of them failed.
    Templates(Result<Vec<crucible_proto::TeamTemplate>, Failure>),
    ToolGroups(Vec<String>, Vec<ToolLeave>),
    /// How short texts are written, and by which model.
    Writing(Box<WritingNow>),
    /// What there is for the pull request at this address.
    Guide(String, Box<GuideNow>),
    /// Whether writing one began.
    GuideBegun(ProjectId, u64, Result<Box<GuideNow>, Failure>),
    AccountTasks(std::collections::BTreeMap<String, u32>),
    ModelClasses(Vec<crucible_proto::ClassModel>),
    Installs(Vec<crucible_proto::Install>),
    OtherInstalls(Arc<str>, Vec<crucible_proto::Install>),
    /// What updates the program of this provider on that computer ended, or did not start because of the failure.
    ProgramInstalled(Option<Arc<str>>, String, Option<Failure>),
    Upkeep(crucible_proto::Upkeep, Option<Time>),
    /// The MCP servers set up in Crucible, or why a change of them failed.
    Mcp(Result<Vec<crucible_proto::McpSetup>, Failure>),
    McpFound(Result<Vec<crucible_proto::McpFound>, Failure>),
    /// The names of those that no agent gets, and those that do not work.
    McpTroubles(Result<(Vec<String>, Vec<crucible_proto::McpTrouble>), Failure>),
    /// The answer to the call of this number.
    McpSign(u64, Result<Reply, Failure>),
    /// The accounts of a password manager to read from, or why a change of them failed.
    SecretStores(Result<Vec<SecretStore>, Failure>),
    /// Whether a secret could be read.
    SecretChecked(SecretReference, Result<(), Failure>),
    /// The file of a key for a message, by its number there.
    KeyKept(Option<ThreadId>, u64, Result<String, Failure>),
    /// Whether the agent got what it asked for.
    SecretGiven(RequestId, Result<(), Failure>),
    /// The services there is a token for, or why a change of them failed.
    /// And whether something was to be changed.
    Services(bool, Result<Vec<crucible_proto::SignedIn>, Failure>),
    /// To what was asked with that number.
    Generators(u64, Result<Option<Box<WritingNow>>, Failure>),
    /// What the registry of agents has, or the one that was fetched.
    Registry(u64, Result<Vec<AcpListed>, Failure>),
    AccountAdded(Result<Vec<Account>, Failure>),
    /// What Git says about itself, and the servers.
    Forges(Result<(Option<String>, Vec<crucible_proto::HostSeen>), Failure>),
    Listening(ThreadId, Vec<Listening>),
    /// What a command in the background wrote last.
    Written(ThreadId, String, String),
    KnownProjects(Result<Vec<KnownProject>, Failure>),
    /// What an agent said about the sessions it keeps, with the list if that was asked for.
    AgentSessions(crate::settings::AskedSessions, Result<Option<AgentSessions>, Failure>),
    /// How many threads came from the conversations of a project, and how many of these could not be read.
    Brought(ProjectId, Result<(u32, u32), Failure>),
    /// What a thread changed, or why that is not known.
    Changes(ThreadId, Result<Option<Changes>, Failure>),
    /// What one turn changed, if that is known.
    Worth(ThreadId, TurnId, Option<Changes>),
    /// How much there is to review, or `None` if that could not be found out.
    Weighed(ThreadId, TurnId, Option<Weight>),
    /// Something changed in the folder of this thread. With `false` it is not watched.
    Stirred(ThreadId, bool),
    Compared(ThreadId, Result<Option<Compared>, Failure>),
    /// What differs now from a state that was kept, or nothing if it was not.
    ChangesSince(ThreadId, Kept, Option<Changes>),
    /// What of a thread's work has not left its folder yet, with the number of the question.
    Outgoing(ThreadId, u64, Option<Outgoing>),
    /// The same after a commit whose push is still under way.
    Committed(ThreadId, Option<Outgoing>),
    /// How many commits came, and how the branch stands now.
    CaughtUp(ThreadId, Result<(usize, Option<Outgoing>), Failure>),
    ForgeHosts(Result<Vec<ForgeHost>, Failure>),
    GithubYear(Result<GithubYear, Failure>),
    Published(ThreadId, Result<Published, Failure>),
    /// What came of putting a new project on this kind of server.
    Hosted(crucible_proto::HostKind, Result<Published, Failure>),
    /// The files that a commit in the folder of a thread would take.
    Uncommitted(ThreadId, Result<Vec<Touched>, Failure>),
    /// The pull request of a thread's branch, if there is one the forge knows.
    /// And whether the forge says that there is none.
    Pull(ThreadId, Option<Pull>, bool),
    /// What was asked for, and which there are.
    Pulls(ProjectId, PullsAsked, Result<PullsFound, Failure>),
    PullDetail(ProjectId, u64, Result<PullDetail, Failure>),
    /// Of the whole, or of one of its commits.
    PullDiff(ProjectId, u64, Option<String>, Result<Changes, Failure>),
    /// What the lines are for that it changes. `None` if they could not be read.
    PullKinds(ProjectId, u64, Option<Kinds>),
    /// What was done from the page of a pull request.
    PullActed(ProjectId, u64, PullAct, Result<(), Failure>),
    /// What its branch is called here.
    PullTaken(ProjectId, u64, Result<String, Failure>),
    History(ProjectId, Option<String>, Result<Vec<Logged>, Failure>),
    /// All branches of a project, with their lines or without.
    Graph(ProjectId, bool, Result<crate::graph::Found, Failure>),
    /// The queue after what was done with it, if anything was, and at which turn it was asked for.
    MergeQueue(ProjectId, u64, Option<QueueAct>, Result<MergeQueue, Failure>),
    Steps(ProjectId, Result<Vec<crucible_proto::Step>, Failure>),
    Blame(ProjectId, String, Result<(Vec<crucible_proto::Blamed>, bool), Failure>),
    WentBack(ProjectId, Result<(), Failure>),
    CommitDiff(ProjectId, String, Option<String>, Result<Changes, Failure>),
    Names(ProjectId, Result<Vec<Named>, Failure>),
    Releases(ProjectId, Result<Vec<Release>, Failure>),
    Runs(ProjectId, Result<Vec<Run>, Failure>),
    RunDetail(ProjectId, u64, Result<RunDetail, Failure>),
    ActedOnRun(ProjectId, u64, Result<(), Failure>),
    /// For whether all and only those taken part in were asked for.
    Inbox(bool, bool, Result<Vec<Notice>, Failure>),
    NoticesChanged(Vec<String>, Result<(), Failure>),
    /// For whether closed ones were asked for, and what was searched.
    Issues(ProjectId, IssuesAsked, Result<IssuesFound, Failure>),
    IssueDetail(ProjectId, u64, Result<IssueDetail, Failure>),
    /// Where the issues of the project could be, besides at the server of its repository.
    IssueCreated(ProjectId, Result<u64, Failure>),
    IssueTemplates(ProjectId, Vec<IssueTemplate>),
    IssueChanged(ProjectId, u64, IssueAct, Result<(), Failure>),
    /// With `true` after a sync that was asked for.
    Tracking(ProjectId, Result<Option<crucible_proto::Tracking>, Failure>, bool),
    ReleaseDetail(ProjectId, String, Result<ReleaseDetail, Failure>),
    /// A release was saved under this tag, or with `None` deleted.
    ReleaseChanged(ProjectId, Option<String>, Result<(), Failure>),
    /// A name and notes for a release, as the forge writes them.
    ReleaseNotes(ProjectId, Result<(String, String), Failure>),
    /// The files as what was asked for has them, and which commit that is.
    FilesAt(ProjectId, String, Result<(Option<String>, Files), Failure>),
    /// For the commit and the path.
    FileAt(ProjectId, String, String, Result<(Option<Content>, Option<Blob>), Failure>),
    /// The commit, the path in it and the text, `None` for a file that has none.
    PullFile(String, String, Result<Option<String>, Failure>),
    Reviewed(ProjectId, u64, Result<(), Failure>),
    /// The pull request and the discussion on it.
    Discussed(ProjectId, u64, String, Discussing, Result<(), Failure>),
    PullOptions(ProjectId, Result<PullOptions, Failure>),
    /// What was found for these words.
    Suggested(ProjectId, Suggest, String, Result<Suggested, Failure>),
    PullEdited(ProjectId, u64, Result<(), Failure>),
    /// The pull request and what was done about its merge.
    MergedOnPage(ProjectId, u64, MergeAct, Result<(), Failure>),
    /// For the address of the check.
    CheckLog(String, Result<String, Failure>),
    /// Of the pull request, by the commit and the page that were asked for.
    PullArtifacts(ProjectId, u64, (String, u32), Result<PullArtifacts, Failure>),
    /// A pull request was opened, merged or made ready, or that was refused.
    Pulled(ThreadId, Result<Option<Pull>, Failure>),
    /// A commit or a push ended, and what is left after it.
    Left(ThreadId, Result<Option<Outgoing>, Failure>),
    Storage(Result<Measured, Failure>),
    /// What the turns used.
    /// The servers of a computer that say what is left of quotas.
    Quotas(Option<Arc<str>>, Result<Vec<crucible_proto::QuotaSource>, Failure>),
    /// What came of using up a reset credit of that account.
    LimitsReset(Option<Arc<str>>, String, Result<crucible_proto::LimitReset, Failure>),
    /// What the user says models cost on a computer.
    Prices(Option<Arc<str>>, Result<Prices, Failure>),
    Spent(Option<Arc<str>>, Result<Spent, Failure>),
    /// The same for what ran without Crucible.
    Elsewhere(Option<Arc<str>>, Result<Elsewhere, Failure>),
    /// The daemon about itself, and the programs for source control.
    Machine(Result<Status, Failure>),
    /// What was measured last, without asking for it now.
    LastStorage(Measured),
    /// What came of tidying up right now.
    Cleared(Result<Measured, Failure>),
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
    /// With what is not saved, and then it is still there.
    RemovedWorktree(Tree, Result<Vec<String>, Failure>),
    /// A terminal is followed until this is dropped.
    Watching(TerminalId, Watching),
    /// The screen of a virtual machine was started.
    Screening(Shown, crucible_client::Screening),
    /// The tabs of a browser on a computer, `None` for this one.
    /// With the tab that was just opened.
    /// One computer deleted what the profile kept, or could not.
    ProfileCleared(Cookies, bool),
    Browsed(Option<Arc<str>>, Result<(Vec<crucible_proto::BrowserTab>, Option<String>), Failure>),
    /// A tab of a browser is shown until this is dropped.
    BrowserShown(String, crucible_client::Screening),
    /// An image for this draft was taken, or not.
    Attached(Option<ThreadId>, Result<Attachment, Failure>),
    /// In place of the image at this path.
    DrawnOver(Option<ThreadId>, String, Result<Attachment, Failure>),
    /// There is no such terminal, and why.
    NotOpened(TerminalId, Failure),
    /// It starts again with it, or could not put it there.
    RestoredDatabase(Result<(), Failure>),
    /// What can run in a terminal.
    Programs(Vec<Program>),
    /// Projects that are being cloned.
    /// Those of a computer, `None` for this one.
    Clones(Option<Arc<str>>, Vec<Cloning>),
    /// With these words in their path.
    Ignored(ProjectId, String, crate::placing::Listed),
    /// The project with this id is on the computer where it was wanted, without these files.
    Placed(ProjectId, Result<Vec<copy::Uncopied>, Failure>),
    /// Another repository belongs to a project on another computer, or why not. It was cloned under this id and has
    /// this name.
    Beside(ProjectId, String, Result<(), Failure>),
    /// A new project is there, or why not.
    Made(ProjectId, Result<(), Failure>),
    Files(ThreadId, Result<Files, Failure>),
    /// The files that a message about this place can name.
    Mentionable(TerminalPlace, Vec<String>),
    /// A file was made or moved, or could not be.
    FileChanged(ThreadId, Change, Result<(), Failure>),
    /// Where these words are.
    Found(ThreadId, String, Strictly, Result<Found, Failure>),
    /// Where these words were said.
    Said(String, Seeker, Result<Said, Failure>),
    /// What is in a file, or why that is not known, with the number of the question.
    File(ThreadId, String, u64, Result<Content, Failure>),
    /// The version of a file after it was written, or why it was not.
    SavedFile(ThreadId, String, Result<String, Failure>),
    WrittenFile(ThreadId, String, Result<(), Failure>),
    /// A file is on its way here, by its number.
    Fetching(u64),
    /// How large it is, or why it is not here.
    Fetched(u64, Result<u64, fetch::Unfetched>),
    /// The terminal that is shown has something new.
    Drawn,
    /// Somebody copied this on the screen of another computer.
    Copied(crucible_rdp::Copied),
    /// Something the user asked for did not work.
    Problem(Failure),
}

impl From<Update> for News {
    fn from(update: Update) -> Self {
        Self::Update(Box::new(update))
    }
}

/// Whose browser: a project's, and the thread that has one of its own. Without a profile, it is the one agents use.
pub type Whose = (Option<ProjectId>, Option<ThreadId>, Option<Cookies>);

enum Wish {
    /// Also connects to this computer, and does there what comes in.
    Join(Arc<str>, Route, mpsc::UnboundedReceiver<Wish>),
    /// For so long it may still be starting.
    Look(Host, Duration),
    /// Asks the daemon for the way to a machine that it looks after, which may be another one by now.
    Way(Host),
    Keys(Host),
    /// From now on its keys are these. Then looks at it.
    Trust(Host, Keys),
    /// Puts this program there. Then looks at it.
    Install(Host, PathBuf),
    Renew(Arc<str>, Host),
    Forward(Arc<str>, Host, u16),
    /// The folders at a path of a computer, `None` for this one.
    Folder(Option<Arc<str>>, String),
    Reach(String),
    RestoreDatabase(Option<Time>),
    Run(Command),
    Open(ThreadId),
    Reload(ThreadId),
    Earlier(ThreadId, u64),
    Accounts(Call),
    Repository(ProjectId),
    InitRepository(ProjectId),
    ProjectFolders(ProjectId),
    Clonable(ProjectId),
    Switch(ProjectId, String, bool),
    Setup(ProjectId),
    Declared(ProjectId),
    Skills(String, Option<ProjectId>),
    SwitchServer(String, String, bool),
    SwitchSkill(String, String, bool),
    SwitchPlugin(String, String, bool),
    PauseAgents(bool),
    TasksAtOnce(u32),
    Advised(ThreadId, bool),
    Team(ThreadId, Option<crucible_proto::Team>, Option<String>),
    Templates(Call),
    AccountTasks(Option<(String, Option<u32>)>),
    ModelClasses(Option<(String, String, Option<crucible_proto::ModelClass>)>),
    /// Whether their makers are asked again, and whether a problem with that is said.
    Installs(bool, bool),
    InstallProgram(String),
    Upkeep(Option<crucible_proto::Upkeep>),
    Mcp(Call),
    McpSign(u64, Call),
    Secrets(Option<SecretStoreChange>),
    CheckSecret(SecretReference),
    /// For the message to this thread, or for a new one at this place, by its number there.
    KeepKey(Option<ThreadId>, u64, Call, Option<Thing>),
    GiveSecret(ThreadId, RequestId, Call),
    Services(Call),
    Generators(u64, Call),
    Registry(u64, Call),
    AddAccount(Call),
    Forges,
    LocalModel(String, crucible_proto::ModelAct),
    Llama(Option<crucible_proto::LlamaStart>),
    Tasks,
    ToolGroups(Option<(String, bool)>),
    RevokeTools(Vec<ToolLeave>),
    Writing(Option<Writing>),
    Local,
    Load,
    Hand(Call),
    Vms(Option<(String, crucible_proto::VmAct)>),
    Hosts(Box<Call>, Asked),
    /// Calls the cards of a computer that sleeps, and tries to reach it again and again while it starts.
    Wake(Vec<String>),
    ReachAgain,
    Power(bool),
    Listening(ThreadId),
    Written(ThreadId, String),
    KnownProjects,
    AgentSessions(crate::settings::AskedSessions, Call),
    BringThreads(ProjectId, Option<Command>),
    EndProgram(ThreadId, u32, Time),
    SaveSetup(ProjectId, WorktreeSetup),
    MoveThread(ThreadId, Option<String>, bool),
    MoveThreadTo(ThreadId, Option<ProjectId>),
    MoveProject(ProjectId, String),
    Stands(ThreadId, String),
    SwitchThread(ThreadId, String, bool),
    LoadToCopy(ThreadId),
    Output(ThreadId, ItemId),
    DrawPage(ThreadId, crate::html::Asked),
    /// Makes the thread's worktree usable as it is, and then runs this.
    SkipSetup(ThreadId, Command),
    Worth(ThreadId, TurnId),
    Weigh(ThreadId, TurnId, Span),
    Stirred(ThreadId),
    RemoveWorktree(Tree, bool),
    ChangesSince(ThreadId, Kept),
    Discard(ThreadId, Option<Kept>, Vec<String>, Option<Section>, Option<String>),
    Restore(ThreadId, Kept),
    Pulls(ProjectId, PullsAsked),
    PullDetail(ProjectId, u64),
    Guide(ProjectId, String),
    WriteGuide(ProjectId, u64),
    CheckLog(ProjectId, String),
    PullArtifacts(ProjectId, u64, String, u32),
    PullDiff(ProjectId, u64, Option<String>),
    PullKinds(ProjectId, u64),
    PullAct(ProjectId, u64, PullAct),
    TakePull(ProjectId, u64, bool),
    History(ProjectId, Option<String>),
    Graph(ProjectId, bool),
    MergeQueue(ProjectId, u64, Option<QueueAct>),
    Steps(ProjectId),
    Blame(ProjectId, String),
    GoBack(ProjectId, String),
    CommitDiff(ProjectId, String, Option<String>),
    Names(ProjectId),
    Releases(ProjectId),
    Runs(ProjectId),
    RunDetail(ProjectId, u64),
    ActOnRun(ProjectId, u64, RunAct),
    Issues(ProjectId, IssuesAsked),
    Inbox(bool, bool),
    ActOnNotices(Vec<String>, NoticeAct),
    WriteTitle(ThreadId),
    IssueDetail(ProjectId, u64),
    CreateIssue(ProjectId, IssueTemplate),
    IssueTemplates(ProjectId),
    ActOnIssue(ProjectId, u64, IssueAct),
    Tracking(ProjectId, bool),
    Sync(ProjectId),
    ReleaseDetail(ProjectId, String),
    SaveRelease(ProjectId, Option<String>, ReleaseDraft),
    DeleteRelease(ProjectId, String),
    ReleaseNotes(ProjectId, String, String),
    FilesAt(ProjectId, String),
    FileAt(ProjectId, String, String),
    PullFile(ProjectId, u64, String, String),
    ReviewPull(ProjectId, u64, String, Verdict, String, Vec<LineRemark>),
    Discuss(ProjectId, u64, String, Discussing),
    PullOptions(ProjectId),
    Suggest(ProjectId, Suggest, String),
    EditPull(ProjectId, u64, PullEdit),
    /// The pull request, its last commit and what is done about its merge.
    MergeOnPage(ProjectId, u64, String, MergeAct),
    /// About one repository of a thread.
    About(Spot, Ask),
    /// On the computer of this thread, or on this one.
    ForgeHosts(Option<ThreadId>),
    GithubYear,
    PublishProject(ProjectId, Publish),
    Storage,
    /// Since then.
    Prices(Option<Prices>),
    Quotas(Call),
    ResetLimits(String),
    Spent(Time),
    Elsewhere(Time, Option<(String, bool)>),
    Machine,
    LastStorage,
    ClearStorage,
    CleanStorage(String),
    /// With a program, one of the project's actions or an account that signs in.
    OpenTerminal(TerminalId, TerminalPlace, (u16, u16), [Option<String>; 4]),
    Programs,
    Clones,
    StopClone(ProjectId),
    Ignored(ProjectId, String),
    Place(Box<copy::Place>, copy::Side, copy::Side),
    /// Whoever asks waits for the answer itself.
    Ask(Box<Call>, oneshot::Sender<Result<Reply, Failure>>),
    /// Ends the daemon. The one that came with this window takes over.
    Replace,
    /// With an address, as a copy of what is there.
    MakeProject(ProjectId, Option<String>, String),
    CloseTerminal(TerminalId),
    Watch(TerminalId, Sink),
    /// The last says that it is to be without RDP.
    Screen(Shown, bool, HeardSink),
    Browse(Whose, crucible_proto::BrowserAct),
    ClearProfile(Cookies),
    BrowserTab(Whose, String, (u32, u32, f32), crucible_client::ScreenSink),
    /// The last is where the new thread will be.
    /// The last is whether an image stays as large as it is.
    Attach(Option<ThreadId>, Given, Option<Thing>, bool),
    Files(ThreadId),
    Mentionable(TerminalPlace),
    Search(ThreadId, String, Strictly),
    /// In these threads, if it is limited.
    SearchThreads(String, Seeker, Option<Vec<ThreadId>>),
    ChangeFile(ThreadId, Change),
    File(ThreadId, String, u64),
    Fetch(ThreadId, fetch::Fetch),
    SaveFile(ThreadId, Save),
    /// A new file with this text.
    WriteFile(ThreadId, String, String),
}

/// An image that a message should have.
pub enum Given {
    File(PathBuf),
    Pasted(Vec<u8>),
    /// By a name, since it is no file yet.
    Text(String, String),
    /// An image with something drawn on it.
    Drawn {
        over: Attachment,
        layer: Layer,
    },
}
/// What the daemon takes with one message is 16 MiB, and a third of that is lost to the encoding.
const LARGEST: usize = 11 * 1024 * 1024;
/// How many notifications the forge is told of at the same time.
const NOTICES_AT_ONCE: usize = 5;
/// GitHub takes 180 such changes in a minute and refuses the rest. More than this are therefore told of slowly.
const NOTICES_IN_A_HURRY: usize = 150;
const NOTICES_PACE: std::time::Duration = std::time::Duration::from_millis(1800);

pub type Report = Arc<dyn Fn(News) + Send + Sync>;

/// Starts a daemon, which ends by itself if one already runs.
pub type Launch = fn(&Profile) -> Result<()>;

pub struct Link {
    wishes: mpsc::UnboundedSender<Wish>,
    /// Those of the other computers, by their address.
    others: Mutex<BTreeMap<Arc<str>, mpsc::UnboundedSender<Wish>>>,
    pub homes: Homes,
    known_hosts: PathBuf,
    report: Report,
}

impl Wish {
    /// What this is about, which says on which computer it has to be done.
    fn thing(&self) -> Option<Thing> {
        match self {
            Self::Run(command) | Self::SkipSetup(_, command) => about(command),
            Self::Open(it)
            | Self::Reload(it)
            | Self::Earlier(it, _)
            | Self::Listening(it)
            | Self::Advised(it, _)
            | Self::Team(it, ..)
            | Self::Written(it, _)
            | Self::EndProgram(it, ..)
            | Self::WriteTitle(it)
            | Self::MoveThread(it, ..)
            | Self::MoveThreadTo(it, _)
            | Self::Stands(it, _)
            | Self::SwitchThread(it, ..)
            | Self::LoadToCopy(it)
            | Self::Output(it, _)
            | Self::DrawPage(it, _)
            | Self::Worth(it, _)
            | Self::Weigh(it, ..)
            | Self::Stirred(it)
            | Self::RemoveWorktree(Tree::Of(it), _)
            | Self::ChangesSince(it, _)
            | Self::Discard(it, ..)
            | Self::Restore(it, _)
            | Self::ForgeHosts(Some(it))
            | Self::Files(it)
            | Self::Search(it, ..)
            | Self::ChangeFile(it, _)
            | Self::File(it, ..)
            | Self::Fetch(it, _)
            | Self::SaveFile(it, _)
            | Self::WriteFile(it, ..)
            | Self::GiveSecret(it, ..) => Some(Thing::Thread(*it)),
            Self::About(it, _) => Some(Thing::Thread(it.thread)),
            Self::Repository(it)
            | Self::StopClone(it)
            | Self::Ignored(it, _)
            | Self::PublishProject(it, _)
            | Self::MoveProject(it, _)
            | Self::Switch(it, ..)
            | Self::Setup(it)
            | Self::Declared(it)
            | Self::Skills(_, Some(it))
            | Self::SaveSetup(it, _)
            | Self::Pulls(it, _)
            | Self::PullDetail(it, _)
            | Self::WriteGuide(it, _)
            | Self::Guide(it, _)
            | Self::CheckLog(it, _)
            | Self::PullArtifacts(it, ..)
            | Self::PullDiff(it, ..)
            | Self::PullKinds(it, _)
            | Self::PullAct(it, ..)
            | Self::TakePull(it, ..)
            | Self::History(it, _)
            | Self::Graph(it, _)
            | Self::MergeQueue(it, ..)
            | Self::CommitDiff(it, _, _)
            | Self::Steps(it)
            | Self::Blame(it, _)
            | Self::GoBack(it, _)
            | Self::InitRepository(it)
            | Self::ProjectFolders(it)
            | Self::Clonable(it)
            | Self::Names(it)
            | Self::Releases(it)
            | Self::Runs(it)
            | Self::RunDetail(it, _)
            | Self::ActOnRun(it, ..)
            | Self::Tracking(it, _)
            | Self::Sync(it)
            | Self::ReleaseDetail(it, _)
            | Self::SaveRelease(it, ..)
            | Self::DeleteRelease(it, _)
            | Self::ReleaseNotes(it, ..)
            | Self::FilesAt(it, _)
            | Self::FileAt(it, ..)
            | Self::PullFile(it, ..)
            | Self::ReviewPull(it, ..)
            | Self::Discuss(it, ..)
            | Self::PullOptions(it)
            | Self::Suggest(it, ..)
            | Self::EditPull(it, ..)
            | Self::MergeOnPage(it, ..)
            | Self::Issues(it, ..)
            | Self::IssueDetail(it, _)
            | Self::CreateIssue(it, ..)
            | Self::IssueTemplates(it)
            | Self::ActOnIssue(it, ..) => Some(Thing::Project(*it)),
            // Where a thread is that nothing was sent in yet, only its project knows.
            Self::Attach(draft, _, place, _) | Self::KeepKey(draft, _, _, place) => {
                place.or(draft.map(Thing::Thread))
            }
            Self::OpenTerminal(_, place, ..) | Self::Mentionable(place) => Thing::at(*place),
            Self::CloseTerminal(it) | Self::Watch(it, _) => Some(Thing::Terminal(*it)),
            // Everything else is about this computer.
            _ => None,
        }
    }

    /// What there is after this that was not there before.
    fn makes(&self) -> Option<Thing> {
        match self {
            Self::Run(Command::CreateThread { id, .. } | Command::Fork { id, .. }) => {
                Some(Thing::Thread(*id))
            }
            Self::OpenTerminal(id, ..) => Some(Thing::Terminal(*id)),
            _ => None,
        }
    }
}

fn about(command: &Command) -> Option<Thing> {
    use Command as C;
    Some(match command {
        C::AddProject { id: project, .. }
        | C::TrustProject { project, .. }
        | C::RemoveProject { project }
        | C::RenameProject { project, .. }
        | C::SetIcon { project, .. }
        | C::PinProject { project, .. }
        | C::ArchiveProject { project, .. }
        | C::KeepBuilds { project, .. }
        | C::TrackFolders { project, .. }
        | C::SetActions { project, .. }
        | C::ShareActions { project }
        | C::AgreeToSetup { project, .. } => Thing::Project(*project),
        C::CreateThread { project, .. } => Thing::Project((*project)?),
        C::SetTerms { .. } | C::SetDefaults { .. } | C::SetTrees { .. } | C::SetRepos { .. } => return None,
        C::Send { thread, .. }
        | C::Compact { thread, .. }
        | C::GoBack { thread, .. }
        | C::Fork { thread, .. }
        | C::MergeBack { thread }
        | C::Unqueue { thread, .. }
        | C::ChangeQueued { thread, .. }
        | C::MoveQueued { thread, .. }
        | C::Answer { thread, .. }
        | C::Stop { thread }
        | C::Restart { thread }
        | C::StopBackground { thread, .. }
        | C::Rename { thread, .. }
        | C::Configure { thread, .. }
        | C::SetExtras { thread, .. }
        | C::WorkOn { thread, .. }
        | C::Onward { thread, .. }
        | C::Pin { thread, .. }
        | C::Watch { thread, .. }
        | C::Told { thread, .. }
        | C::KeepFiles { thread, .. }
        | C::Snooze { thread, .. }
        | C::Resume { thread, .. }
        | C::SetState { thread, .. }
        | C::MarkRead { thread }
        | C::MarkUnread { thread }
        | C::SettleAlone { thread, .. }
        | C::Link { thread, .. }
        | C::Unlink { thread, .. }
        | C::DeleteThread { thread } => Thing::Thread(*thread),
    })
}

/// What every daemon says about itself is told apart by its computer. Everything else names a thing that is only in
/// one place.
fn from_other(address: Arc<str>, report: Report) -> Report {
    Arc::new(move |news| {
        report(match news {
            News::Update(update) => News::Other(address.clone(), update),
            News::Accounts(accounts) => News::OtherAccounts(address.clone(), accounts),
            News::Installs(installs) => News::OtherInstalls(address.clone(), installs),
            News::ProgramInstalled(None, provider, refused) => {
                News::ProgramInstalled(Some(address.clone()), provider, refused)
            }
            News::Load(load) => News::OtherLoad(address.clone(), load),
            News::Clones(None, clones) => News::Clones(Some(address.clone()), clones),
            News::Vms(None, vms, acted) => News::Vms(Some(address.clone()), vms, acted),
            News::Hosts(None, asked, said) => News::Hosts(Some(address.clone()), asked, said),
            News::Quotas(None, quotas) => News::Quotas(Some(address.clone()), quotas),
            News::LimitsReset(None, account, outcome) => {
                News::LimitsReset(Some(address.clone()), account, outcome)
            }
            News::Prices(None, prices) => News::Prices(Some(address.clone()), prices),
            News::Spent(None, spent) => News::Spent(Some(address.clone()), spent),
            News::Tasks(None, tasks, advised, teams, templated) => {
                News::Tasks(Some(address.clone()), tasks, advised, teams, templated)
            }
            News::Elsewhere(None, spent) => News::Elsewhere(Some(address.clone()), spent),
            News::Browsed(None, tabs) => News::Browsed(Some(address.clone()), tabs),
            news => news,
        });
    })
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
        let (reports, known_hosts) = (report.clone(), profile.known_hosts());
        let (route, known) = (Route::from(&profile), known_hosts.clone());
        let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build()?;
        std::thread::Builder::new()
            .name("daemon link".into())
            .spawn(move || runtime.block_on(serve(route, Some((profile, launch)), known, inbox, reports)))?;
        let (others, homes) = (Mutex::default(), Homes::default());
        Ok(Self { wishes, others, homes, known_hosts, report })
    }

    /// Keys that the user confirmed here.
    pub fn known_hosts(&self) -> &Path {
        &self.known_hosts
    }

    /// Stays connected to another computer as well, until [`Link::leave`].
    pub fn join(&self, address: &Arc<str>, route: Route) {
        let (wishes, inbox) = mpsc::unbounded_channel();
        self.others().insert(address.clone(), wishes);
        let _ = self.wishes.send(Wish::Join(address.clone(), route, inbox));
    }

    pub fn leave(&self, address: &str) {
        self.others().remove(address);
    }

    fn others(&self) -> std::sync::MutexGuard<'_, BTreeMap<Arc<str>, mpsc::UnboundedSender<Wish>>> {
        self.others.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Whoever connects to that machine takes the new way with the next attempt.
    pub fn ask_way(&self, host: Host) {
        self.wish(Wish::Way(host));
    }

    /// Tried again until it lets somebody in, for as long as `patience`. Answered with [`News::Looked`].
    pub fn look(&self, host: Host, patience: Duration) {
        self.wish(Wish::Look(host, patience));
    }

    /// Answered with [`News::Keys`].
    pub fn keys(&self, host: Host) {
        self.wish(Wish::Keys(host));
    }

    pub fn trust(&self, host: Host, keys: Keys) {
        self.wish(Wish::Trust(host, keys));
    }

    pub fn install(&self, host: Host, program: PathBuf) {
        self.wish(Wish::Install(host, program));
    }

    /// Answered with [`News::Reached`].
    pub fn reach(&self, address: String) {
        self.wish(Wish::Reach(address));
    }

    /// Answered with [`News::Folder`].
    pub fn folder(&self, address: Option<&str>, path: String) {
        self.wish_at(address, Wish::Folder(address.map(Into::into), path));
    }

    /// The same on `home`, `None` for this computer.
    pub fn accounts_at(&self, home: Option<&str>, call: Call) {
        self.wish_at(home, Wish::Accounts(call));
    }

    pub fn accounts_of(&self, address: &str) {
        self.wish_of(address, Wish::Accounts(Call::Accounts));
    }

    /// The virtual machines of a computer, `None` for this one, after an order if there is one.
    /// Answered with [`News::Vms`].
    pub fn vms(&self, home: Option<&str>, order: Option<(String, crucible_proto::VmAct)>) {
        match home {
            Some(address) => self.wish_of(address, Wish::Vms(order)),
            None => self.wish(Wish::Vms(order)),
        }
    }

    /// Asks `home` something about the machines it looks after. Answered with [`News::Hosts`].
    pub fn hosts(&self, home: Option<&str>, call: Call, asked: Asked) {
        self.wish_at(home, Wish::Hosts(Box::new(call), asked));
    }

    /// Does something to the tabs of the browser of `project` on `home`, `None` for this computer. Answered with
    /// [`News::Browsed`].
    pub fn browse(&self, home: Option<&str>, whose: Whose, act: crucible_proto::BrowserAct) {
        let wish = Wish::Browse(whose, act);
        match home {
            Some(address) => self.wish_of(address, wish),
            None => self.wish(wish),
        }
    }

    /// Deletes what a profile of the browser kept on `home`, `None` for this computer. Answered with
    /// [`News::ProfileCleared`].
    pub fn clear_profile(&self, home: Option<&str>, profile: Cookies) {
        match home {
            Some(address) => self.wish_of(address, Wish::ClearProfile(profile)),
            None => self.wish(Wish::ClearProfile(profile)),
        }
    }

    /// Shows a tab of the browser of `project` on `home`. Answered with [`News::BrowserShown`].
    pub fn browser_tab(
        &self,
        home: Option<&str>,
        whose: Whose,
        tab: &str,
        size: (u32, u32, f32),
        sink: impl FnMut(crucible_client::ScreenBytes) + Send + 'static,
    ) {
        let wish = Wish::BrowserTab(whose, tab.to_owned(), size, Box::new(sink));
        match home {
            Some(address) => self.wish_of(address, wish),
            None => self.wish(wish),
        }
    }

    /// Answered with [`News::OtherLoad`].
    pub fn load_of(&self, address: &str) {
        self.wish_of(address, Wish::Load);
    }

    /// Shuts another computer down, or starts it again. Only a problem is answered.
    pub fn power(&self, address: &str, restart: bool) {
        self.wish_of(address, Wish::Power(restart));
    }

    /// Wakes another computer by the addresses of its network cards.
    pub fn wake(&self, address: &str, cards: Vec<String>) {
        self.wish_of(address, Wish::Wake(cards));
    }

    /// Tries to reach another computer at once.
    pub fn reach_again(&self, address: &str) {
        self.wish_of(address, Wish::ReachAgain);
    }

    fn wish_of(&self, address: &str, wish: Wish) {
        // It may have been removed since.
        if let Some(wishes) = self.others().get(address) {
            let _ = wishes.send(wish);
        }
    }

    fn wish_at(&self, home: Option<&str>, wish: Wish) {
        match home {
            Some(address) => self.wish_of(address, wish),
            None => self.wish(wish),
        }
    }

    /// For what is no thing of one computer, which [`Link::run`] tells this one.
    pub fn run_on(&self, home: Option<&str>, command: Command) {
        self.wish_at(home, Wish::Run(command));
    }

    pub fn run(&self, command: Command) {
        self.wish(Wish::Run(command));
    }

    /// Answered with [`News::Conversation`], which may only be the end of it.
    pub fn open(&self, thread: ThreadId) {
        self.wish(Wish::Open(thread));
    }

    /// Answered with [`News::Reloaded`].
    pub fn reload(&self, thread: ThreadId) {
        self.wish(Wish::Reload(thread));
    }

    /// What was said before a place. Answered with [`News::Earlier`].
    pub fn earlier(&self, thread: ThreadId, before: u64) {
        self.wish(Wish::Earlier(thread, before));
    }

    /// For the calls that are answered with all accounts.
    pub fn accounts(&self, call: Call) {
        self.wish(Wish::Accounts(call));
    }

    pub fn repository(&self, project: ProjectId) {
        self.wish(Wish::Repository(project));
    }

    pub fn switch(&self, project: ProjectId, branch: String, create: bool) {
        self.wish(Wish::Switch(project, branch, create));
    }

    /// Answered with [`News::Declared`].
    pub fn declared(&self, project: ProjectId) {
        self.wish(Wish::Declared(project));
    }

    /// Answered with [`News::Setup`].
    pub fn setup(&self, project: ProjectId) {
        self.wish(Wish::Setup(project));
    }

    /// Answered with [`News::PageDrawn`].
    pub fn draw_page(&self, thread: ThreadId, asked: crate::html::Asked) {
        self.wish(Wish::DrawPage(thread, asked));
    }

    /// Answered with [`News::Output`].
    pub fn output(&self, thread: ThreadId, item: ItemId) {
        self.wish(Wish::Output(thread, item));
    }

    /// Answered with [`News::Written`]. `task` is something in the background of that thread.
    pub fn written(&self, thread: ThreadId, task: &str) {
        self.wish(Wish::Written(thread, task.to_owned()));
    }

    /// Answered with [`News::Listening`].
    pub fn listening(&self, thread: ThreadId) {
        self.wish(Wish::Listening(thread));
    }

    pub fn end_program(&self, thread: ThreadId, program: &Listening) {
        self.wish(Wish::EndProgram(thread, program.pid, program.since));
    }

    /// Threads of the conversations the agents had in the project, which is added before if need be. Answered with
    /// [`News::Brought`].
    pub fn bring_threads(&self, project: ProjectId, add: Option<Command>) {
        self.wish(Wish::BringThreads(project, add));
    }

    /// Answered with [`News::AgentSessions`].
    pub fn agent_sessions(&self, asked: crate::settings::AskedSessions, call: Call) {
        self.wish(Wish::AgentSessions(asked, call));
    }

    /// Answered with [`News::KnownProjects`].
    pub fn known_projects(&self) {
        self.wish(Wish::KnownProjects);
    }

    /// Answered with [`News::Skills`].
    pub fn skills(&self, account: String, project: Option<ProjectId>) {
        self.wish(Wish::Skills(account, project));
    }

    /// For the sessions that start from now on. Answered with what is known of the servers again.
    pub fn switch_server(&self, account: String, name: String, on: bool) {
        self.wish(Wish::SwitchServer(account, name, on));
    }

    pub fn switch_skill(&self, account: String, name: String, on: bool) {
        self.wish(Wish::SwitchSkill(account, name, on));
    }

    /// Answered with [`News::Writing`], after changing it if there is something to change. A daemon that does not
    /// know it says nothing.
    pub fn writing(&self, set: Option<Writing>) {
        self.wish(Wish::Writing(set));
    }

    /// Answered with [`News::Retitled`].
    pub fn write_title(&self, thread: ThreadId) {
        self.wish(Wish::WriteTitle(thread));
    }

    /// Answered with [`News::ToolGroups`].
    pub fn revoke_tools(&self, leaves: Vec<ToolLeave>) {
        self.wish(Wish::RevokeTools(leaves));
    }

    /// Answered with [`News::ToolGroups`], after switching one if it is named.
    pub fn tool_groups(&self, switch: Option<(String, bool)>) {
        self.wish(Wish::ToolGroups(switch));
    }

    /// Answered with [`News::Tasks`].
    pub fn tasks(&self, home: Option<&str>) {
        self.wish_at(home, Wish::Tasks);
    }

    /// Answered with [`News::Tasks`].
    pub fn advised(&self, thread: ThreadId, on: bool) {
        self.wish(Wish::Advised(thread, on));
    }

    /// Answered with [`News::Tasks`].
    pub fn team(&self, thread: ThreadId, team: Option<crucible_proto::Team>, template: Option<String>) {
        self.wish(Wish::Team(thread, team, template));
    }

    /// One of the calls about the user's own team templates, answered with [`News::Templates`].
    pub fn templates(&self, call: Call) {
        self.wish(Wish::Templates(call));
    }

    /// One of the calls about signing in to MCP servers, answered with [`News::McpSign`] and the same number.
    pub fn mcp_sign(&self, number: u64, call: Call) {
        self.wish(Wish::McpSign(number, call));
    }

    /// One of the calls about MCP servers set up in Crucible, answered with [`News::Mcp`] or [`News::McpFound`].
    pub fn mcp(&self, call: Call) {
        self.wish(Wish::Mcp(call));
    }

    /// Where secrets are read from, answered with [`News::SecretStores`].
    pub fn secrets(&self, change: Option<SecretStoreChange>) {
        self.wish(Wish::Secrets(change));
    }

    /// Answered with [`News::KeyKept`]. A new thread will be at `place`.
    pub fn keep_key(&self, draft: Option<ThreadId>, number: u64, call: Call, place: Option<Thing>) {
        self.wish(Wish::KeepKey(draft, number, call, place));
    }

    /// Answered with [`News::SecretGiven`].
    pub fn give_secret(&self, thread: ThreadId, request: RequestId, call: Call) {
        self.wish(Wish::GiveSecret(thread, request, call));
    }

    pub fn check_secret(&self, secret: SecretReference) {
        self.wish(Wish::CheckSecret(secret));
    }

    /// One of the calls about services with a token, answered with [`News::Services`].
    pub fn services(&self, call: Call) {
        self.wish(Wish::Services(call));
    }

    /// One of the calls about the registry of agents, answered with [`News::Registry`] and the same number.
    pub fn registry(&self, number: u64, call: Call) {
        self.wish(Wish::Registry(number, call));
    }

    /// Answered with [`News::AccountAdded`].
    pub fn add_account(&self, call: Call) {
        self.wish(Wish::AddAccount(call));
    }

    /// One of the calls about services that only write, answered with [`News::Generators`] and the same number.
    pub fn generators(&self, number: u64, call: Call) {
        self.wish(Wish::Generators(number, call));
    }

    /// Answered with [`News::Installs`]. With `fresh`, the makers of the programs are asked again.
    pub fn installs(&self, fresh: bool) {
        self.wish(Wish::Installs(fresh, true));
    }

    /// The same on any computer, `None` for this one. Nothing is said if that does not work.
    pub fn look_at_installs(&self, home: Option<&str>, fresh: bool) {
        self.wish_at(home, Wish::Installs(fresh, false));
    }

    /// Installs or updates the program of an agent. Answered like [`Link::installs`] once that is over.
    pub fn install_program(&self, home: Option<&str>, provider: String) {
        self.wish_at(home, Wish::InstallProgram(provider));
    }

    /// Answered with [`News::Upkeep`], after changing it if there is a new one.
    pub fn upkeep(&self, set: Option<crucible_proto::Upkeep>) {
        self.wish(Wish::Upkeep(set));
    }

    /// Which servers of repositories can be reached, answered with [`News::Forges`].
    pub fn forges(&self) {
        self.wish(Wish::Forges);
    }

    /// Answered with [`News::ModelClasses`], after putting a model into a class if one is named.
    pub fn model_classes(&self, set: Option<(String, String, Option<crucible_proto::ModelClass>)>) {
        self.wish(Wish::ModelClasses(set));
    }

    /// Answered with [`News::AccountTasks`], after limiting one if it is named.
    pub fn account_tasks(&self, set: Option<(String, Option<u32>)>) {
        self.wish(Wish::AccountTasks(set));
    }

    pub fn tasks_at_once(&self, most: u32) {
        self.wish(Wish::TasksAtOnce(most));
    }

    /// Answered with [`News::Local`], or [`News::LocalFailed`].
    pub fn local_model(&self, model: String, act: crucible_proto::ModelAct) {
        self.wish(Wish::LocalModel(model, act));
    }

    /// Answered with [`News::Local`], or [`News::LocalFailed`].
    pub fn llama(&self, start: Option<crucible_proto::LlamaStart>) {
        self.wish(Wish::Llama(start));
    }

    pub fn pause_agents(&self, paused: bool) {
        self.wish(Wish::PauseAgents(paused));
    }

    /// Answered with [`News::Local`].
    pub fn local(&self) {
        self.wish(Wish::Local);
    }

    /// Answered with [`News::Load`].
    pub fn load(&self) {
        self.wish(Wish::Load);
    }

    /// A step of a handover on the computer `home`, `None` for this one. Answered with [`News::Hand`].
    pub fn hand(&self, home: Option<&str>, call: Call) {
        match home {
            Some(address) => self.wish_of(address, Wish::Hand(call)),
            None => self.wish(Wish::Hand(call)),
        }
    }

    pub fn switch_plugin(&self, account: String, id: String, on: bool) {
        self.wish(Wish::SwitchPlugin(account, id, on));
    }

    pub fn save_setup(&self, project: ProjectId, setup: WorktreeSetup) {
        self.wish(Wish::SaveSetup(project, setup));
    }

    /// To a worktree on this branch, or to the project's folder.
    pub fn move_thread(&self, thread: ThreadId, branch: Option<String>, carry: bool) {
        self.wish(Wish::MoveThread(thread, branch, carry));
    }

    /// To another project, or to none.
    pub fn move_thread_to(&self, thread: ThreadId, project: Option<ProjectId>) {
        self.wish(Wish::MoveThreadTo(thread, project));
    }

    pub fn move_project(&self, project: ProjectId, root: String) {
        self.wish(Wish::MoveProject(project, root));
    }

    /// Answered with [`News::Stands`].
    pub fn stands(&self, thread: ThreadId, path: String) {
        self.wish(Wish::Stands(thread, path));
    }

    /// To a branch, wherever that is checked out.
    pub fn switch_thread(&self, thread: ThreadId, branch: String, create: bool) {
        self.wish(Wish::SwitchThread(thread, branch, create));
    }

    pub fn load_to_copy(&self, thread: ThreadId) {
        self.wish(Wish::LoadToCopy(thread));
    }

    pub fn skip_setup(&self, thread: ThreadId, then: Command) {
        self.wish(Wish::SkipSetup(thread, then));
    }

    /// `against` is the branch they are compared to, unless the daemon chooses it.
    pub fn changes(&self, at: impl Into<Spot>, span: Span, ignore_space: bool, against: Option<String>) {
        self.about(at, Ask::Changes(span, ignore_space, against));
    }

    /// Answered with [`News::Compared`].
    pub fn compared(&self, at: impl Into<Spot>, against: Option<String>) {
        self.about(at, Ask::Compared(against));
    }

    /// How much is changed in `span`. Answered with [`News::Weighed`].
    pub fn weigh(&self, thread: ThreadId, turn: TurnId, span: Span) {
        self.wish(Wish::Weigh(thread, turn, span));
    }

    /// Answered with [`News::Worth`].
    pub fn worth(&self, thread: ThreadId, turn: TurnId) {
        self.wish(Wish::Worth(thread, turn));
    }

    /// Answered with [`News::Stirred`], once there is something to tell.
    pub fn stirred(&self, thread: ThreadId) {
        self.wish(Wish::Stirred(thread));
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
        against: Option<String>,
    ) {
        self.wish(Wish::Discard(thread, since, paths, section, against));
    }

    pub fn outgoing(&self, at: impl Into<Spot>, asked: u64, fetch: bool) {
        self.about(at, Ask::Outgoing(asked, fetch));
    }

    pub fn pull(&self, at: impl Into<Spot>) {
        self.about(at, Ask::Pull);
    }

    /// Answered with [`News::Pulls`].
    pub fn pulls(&self, project: ProjectId, asked: PullsAsked) {
        self.wish(Wish::Pulls(project, asked));
    }

    pub fn pull_detail(&self, project: ProjectId, number: u64) {
        self.wish(Wish::PullDetail(project, number));
    }

    /// Answered with [`News::Guide`], unless it fails.
    pub fn guide(&self, project: ProjectId, url: String) {
        self.wish(Wish::Guide(project, url));
    }

    /// Answered with [`News::GuideBegun`].
    pub fn write_guide(&self, project: ProjectId, number: u64) {
        self.wish(Wish::WriteGuide(project, number));
    }

    /// Answered with [`News::Reviewed`].
    pub fn review_pull(
        &self,
        project: ProjectId,
        number: u64,
        head: String,
        verdict: Verdict,
        body: String,
        remarks: Vec<LineRemark>,
    ) {
        self.wish(Wish::ReviewPull(project, number, head, verdict, body, remarks));
    }

    /// Answered with [`News::PullOptions`].
    pub fn pull_options(&self, project: ProjectId) {
        self.wish(Wish::PullOptions(project));
    }

    /// Answered with [`News::Suggested`].
    pub fn suggest(&self, project: ProjectId, what: Suggest, words: String) {
        self.wish(Wish::Suggest(project, what, words));
    }

    /// Answered with [`News::PullEdited`].
    pub fn edit_pull(&self, project: ProjectId, number: u64, edit: PullEdit) {
        self.wish(Wish::EditPull(project, number, edit));
    }

    /// Answered with [`News::MergedOnPage`].
    pub fn merge_on_page(&self, project: ProjectId, number: u64, head: String, act: MergeAct) {
        self.wish(Wish::MergeOnPage(project, number, head, act));
    }

    /// Answered with [`News::Discussed`].
    pub fn discuss(&self, project: ProjectId, number: u64, discussion: String, act: Discussing) {
        self.wish(Wish::Discuss(project, number, discussion, act));
    }

    /// Answered with [`News::History`].
    pub fn history(&self, project: ProjectId, file: Option<String>) {
        self.wish(Wish::History(project, file));
    }

    /// All branches with their commits. Counting the `lines` too takes longer. Answered with [`News::Graph`].
    pub fn graph(&self, project: ProjectId, lines: bool) {
        self.wish(Wish::Graph(project, lines));
    }

    /// Does something with the pull requests that are merged one after another, or only asks for them. Answered with
    /// [`News::MergeQueue`].
    pub fn merge_queue(&self, project: ProjectId, turn: u64, act: Option<QueueAct>) {
        self.wish(Wish::MergeQueue(project, turn, act));
    }

    /// Answered with [`News::Steps`].
    pub fn steps(&self, project: ProjectId) {
        self.wish(Wish::Steps(project));
    }

    /// Answered with [`News::WentBack`].
    pub fn go_back(&self, project: ProjectId, to: String) {
        self.wish(Wish::GoBack(project, to));
    }

    /// Answered with [`News::Blame`].
    pub fn blame(&self, project: ProjectId, file: String) {
        self.wish(Wish::Blame(project, file));
    }

    /// Answered with [`News::CommitDiff`].
    pub fn commit_diff(&self, project: ProjectId, id: String, since: Option<String>) {
        self.wish(Wish::CommitDiff(project, id, since));
    }

    /// Answered with [`News::PullDiff`].
    pub fn pull_diff(&self, project: ProjectId, number: u64, commit: Option<String>) {
        self.wish(Wish::PullDiff(project, number, commit));
    }

    /// Answered with [`News::PullKinds`].
    pub fn pull_kinds(&self, project: ProjectId, number: u64) {
        self.wish(Wish::PullKinds(project, number));
    }

    /// Answered with [`News::PullActed`].
    pub fn act_on_page(&self, project: ProjectId, number: u64, act: PullAct) {
        self.wish(Wish::PullAct(project, number, act));
    }

    /// Answered with [`News::PullTaken`].
    pub fn take_pull(&self, project: ProjectId, number: u64, switch: bool) {
        self.wish(Wish::TakePull(project, number, switch));
    }

    /// Answered with [`News::Tracking`]. With `fetch` the server is asked first.
    pub fn tracking(&self, project: ProjectId, fetch: bool) {
        self.wish(Wish::Tracking(project, fetch));
    }

    /// Answered with [`News::Tracking`].
    pub fn sync(&self, project: ProjectId) {
        self.wish(Wish::Sync(project));
    }

    /// Answered with [`News::Inbox`].
    pub fn inbox(&self, all: bool, participating: bool) {
        self.wish(Wish::Inbox(all, participating));
    }

    /// Answered with [`News::NoticesChanged`].
    pub fn act_on_notices(&self, ids: Vec<String>, act: NoticeAct) {
        self.wish(Wish::ActOnNotices(ids, act));
    }

    /// Answered with [`News::Issues`].
    pub fn issues(&self, project: ProjectId, asked: IssuesAsked) {
        self.wish(Wish::Issues(project, asked));
    }

    /// Answered with [`News::IssueDetail`].
    pub fn issue_detail(&self, project: ProjectId, number: u64) {
        self.wish(Wish::IssueDetail(project, number));
    }

    /// Answered with [`News::IssueTemplates`].
    pub fn issue_templates(&self, project: ProjectId) {
        self.wish(Wish::IssueTemplates(project));
    }

    /// Answered with [`News::IssueCreated`].
    pub fn create_issue(&self, project: ProjectId, issue: IssueTemplate) {
        self.wish(Wish::CreateIssue(project, issue));
    }

    /// Answered with [`News::IssueChanged`].
    pub fn act_on_issue(&self, project: ProjectId, number: u64, act: IssueAct) {
        self.wish(Wish::ActOnIssue(project, number, act));
    }

    /// Answered with [`News::Runs`].
    pub fn runs(&self, project: ProjectId) {
        self.wish(Wish::Runs(project));
    }

    /// Answered with [`News::RunDetail`].
    pub fn run_detail(&self, project: ProjectId, run: u64) {
        self.wish(Wish::RunDetail(project, run));
    }

    /// Answered with [`News::ActedOnRun`].
    pub fn act_on_run(&self, project: ProjectId, run: u64, act: RunAct) {
        self.wish(Wish::ActOnRun(project, run, act));
    }

    /// Answered with [`News::Releases`].
    pub fn releases(&self, project: ProjectId) {
        self.wish(Wish::Releases(project));
    }

    /// Answered with [`News::ReleaseDetail`].
    pub fn release_detail(&self, project: ProjectId, tag: String) {
        self.wish(Wish::ReleaseDetail(project, tag));
    }

    /// Answered with [`News::ReleaseChanged`].
    pub fn save_release(&self, project: ProjectId, was: Option<String>, release: ReleaseDraft) {
        self.wish(Wish::SaveRelease(project, was, release));
    }

    /// Answered with [`News::ReleaseChanged`].
    pub fn delete_release(&self, project: ProjectId, tag: String) {
        self.wish(Wish::DeleteRelease(project, tag));
    }

    /// Answered with [`News::ReleaseNotes`].
    pub fn release_notes(&self, project: ProjectId, tag: String, target: String) {
        self.wish(Wish::ReleaseNotes(project, tag, target));
    }

    /// Answered with [`News::Names`].
    pub fn names(&self, project: ProjectId) {
        self.wish(Wish::Names(project));
    }

    /// Answered with [`News::FilesAt`].
    pub fn files_at(&self, project: ProjectId, at: String) {
        self.wish(Wish::FilesAt(project, at));
    }

    /// Answered with [`News::FileAt`].
    pub fn file_at(&self, project: ProjectId, commit: String, path: String) {
        self.wish(Wish::FileAt(project, commit, path));
    }

    /// What a file holds at the last commit of a pull request. Answered with [`News::PullFile`].
    pub fn pull_file(&self, project: ProjectId, number: u64, commit: String, path: String) {
        self.wish(Wish::PullFile(project, number, commit, path));
    }

    /// Answered with [`News::CheckLog`].
    pub fn check_log(&self, project: ProjectId, url: String) {
        self.wish(Wish::CheckLog(project, url));
    }

    /// Answered with [`News::PullArtifacts`].
    pub fn pull_artifacts(&self, project: ProjectId, number: u64, head: String, page: u32) {
        self.wish(Wish::PullArtifacts(project, number, head, page));
    }

    /// With `write`, a model writes what is empty.
    pub fn open_pull(&self, at: Spot, title: String, body: String, draft: bool, write: bool) {
        let thread = at.thread;
        self.about(at, Ask::OnPull(Box::new(Call::OpenPull { thread, title, body, draft, write })));
    }

    pub fn ready_pull(&self, at: Spot, number: u64) {
        let thread = at.thread;
        self.about(at, Ask::OnPull(Box::new(Call::ReadyPull { thread, number })));
    }

    /// `head` is the last commit that the person saw.
    pub fn merge_pull(&self, at: Spot, number: u64, head: String, how: Merging) {
        let thread = at.thread;
        self.about(at, Ask::OnPull(Box::new(Call::MergePull { thread, number, head, how })));
    }

    /// With `write`, a model writes the message if it is empty.
    pub fn commit(&self, at: impl Into<Spot>, part: Part, push: bool) {
        self.about(at, Ask::Commit(part, push));
    }

    /// Answered with [`News::CaughtUp`].
    pub fn catch_up(&self, at: impl Into<Spot>) {
        self.about(at, Ask::CatchUp);
    }

    /// Those of the computer this thread is on, or of this one. Answered with [`News::ForgeHosts`].
    pub fn forge_hosts(&self, thread: Option<ThreadId>) {
        self.wish(Wish::ForgeHosts(thread));
    }

    /// That of whoever is signed in on this computer. Answered with [`News::GithubYear`].
    pub fn github_year(&self) {
        self.wish(Wish::GithubYear);
    }

    /// Answered with [`News::Published`].
    pub fn publish(&self, at: impl Into<Spot>, publish: Publish) {
        self.about(at, Ask::Publish(publish));
    }

    /// Answered with [`News::Hosted`].
    pub fn publish_project(&self, project: ProjectId, publish: Publish) {
        self.wish(Wish::PublishProject(project, publish));
    }

    /// Answered with [`News::Uncommitted`].
    pub fn uncommitted(&self, at: impl Into<Spot>) {
        self.about(at, Ask::Uncommitted);
    }

    pub fn storage(&self) {
        self.wish(Wish::Storage);
    }

    /// Does what the rules for tidying up say.
    pub fn clear_storage(&self) {
        self.wish(Wish::ClearStorage);
    }

    pub fn last_storage(&self) {
        self.wish(Wish::LastStorage);
    }

    pub fn machine(&self) {
        self.wish(Wish::Machine);
    }

    /// `home` is the address of another computer.
    pub fn spent(&self, home: Option<&str>, since: Time) {
        self.wish_at(home, Wish::Spent(since));
    }

    /// One of the calls about servers that say what is left of quotas, answered with [`News::Quotas`].
    pub fn quotas(&self, home: Option<&str>, call: Call) {
        self.wish_at(home, Wish::Quotas(call));
    }

    /// Uses up a reset credit of an account. Answered with [`News::LimitsReset`].
    pub fn reset_limits(&self, home: Option<&str>, account: String) {
        self.wish_at(home, Wish::ResetLimits(account));
    }

    /// Changes them before that, if there are any. Answered with [`News::Prices`].
    pub fn prices(&self, home: Option<&str>, set: Option<Prices>) {
        self.wish_at(home, Wish::Prices(set));
    }

    /// Before that allows or forbids to read the records of an account, if it is named.
    pub fn elsewhere(&self, home: Option<&str>, since: Time, allow: Option<(String, bool)>) {
        self.wish_at(home, Wish::Elsewhere(since, allow));
    }

    pub fn clean_storage(&self, path: String) {
        self.wish(Wish::CleanStorage(path));
    }

    /// Answered with [`News::Initialized`].
    pub fn init_repository(&self, project: ProjectId) {
        self.wish(Wish::InitRepository(project));
    }

    /// Answered with [`News::ProjectFolders`].
    pub fn project_folders(&self, project: ProjectId) {
        self.wish(Wish::ProjectFolders(project));
    }

    /// The same with addresses. An older daemon does not know any of it, and then there are none.
    pub fn clonable(&self, project: ProjectId) {
        self.wish(Wish::Clonable(project));
    }

    pub fn push(&self, at: impl Into<Spot>) {
        self.about(at, Ask::Push);
    }

    /// `discard` also removes what is not saved.
    pub fn remove_worktree(&self, tree: Tree, discard: bool) {
        self.wish(Wish::RemoveWorktree(tree, discard));
    }

    pub fn programs(&self) {
        self.wish(Wish::Programs);
    }

    pub fn clones(&self, home: Option<&str>) {
        self.wish_at(home, Wish::Clones);
    }

    pub fn clone_project(&self, project: ProjectId, address: String, folder: String) {
        self.wish(Wish::MakeProject(project, Some(address), folder));
    }

    pub fn create_project(&self, project: ProjectId, folder: String) {
        self.wish(Wish::MakeProject(project, None, folder));
    }

    /// `None` starts with an empty one.
    pub fn restore_database(&self, backup: Option<Time>) {
        self.wish(Wish::RestoreDatabase(backup));
    }

    pub fn replace_daemon(&self) {
        self.wish(Wish::Replace);
    }

    /// Brings the daemon that came with this program to another computer. Answered with [`News::Renewed`].
    pub fn renew(&self, address: Arc<str>, host: Host) {
        self.wish(Wish::Renew(address, host));
    }

    /// Makes a port of another computer one of this one. Answered with [`News::Forwarded`].
    pub fn forward(&self, address: Arc<str>, host: Host, port: u16) {
        self.wish(Wish::Forward(address, host, port));
    }

    /// The next connection starts the one that is there now.
    pub fn replace_daemon_of(&self, address: &str) {
        self.wish_of(address, Wish::Replace);
    }

    /// Answered with [`News::Ignored`].
    pub fn ignored(&self, project: ProjectId, words: String) {
        self.wish(Wish::Ignored(project, words));
    }

    /// Answered with [`News::Placed`].
    pub fn place(&self, place: copy::Place) {
        let side = |home: &Option<Arc<str>>| {
            copy::Side(match home {
                Some(address) => self.others().get(address).cloned(),
                None => Some(self.wishes.clone()),
            })
        };
        let (from, to) = (side(&place.source.0), side(&place.target.0));
        let _ = self.wishes.send(Wish::Place(Box::new(place), from, to));
    }

    pub fn stop_clone(&self, project: ProjectId) {
        self.wish(Wish::StopClone(project));
    }

    /// `program` is the id of one of the programs, or the user's own shell.
    pub fn open_terminal(
        &self,
        id: TerminalId,
        place: TerminalPlace,
        room: (u16, u16),
        program: Option<String>,
        action: Option<String>,
    ) {
        self.wish(Wish::OpenTerminal(id, place, room, [program, action, None, None]));
    }

    /// The account's program on `home`, for signing in to it.
    pub fn sign_in(&self, home: Option<&str>, id: TerminalId, room: (u16, u16), account: String) {
        if let Some(address) = home {
            self.homes.put(Thing::Terminal(id), &address.into());
        }
        self.wish_at(
            home,
            Wish::OpenTerminal(id, TerminalPlace::Machine, room, [None, None, Some(account), None]),
        );
    }

    /// The account's program, for signing in at one of its MCP servers.
    pub fn sign_in_server(&self, id: TerminalId, room: (u16, u16), account: String, server: String) {
        self.wish(Wish::OpenTerminal(
            id,
            TerminalPlace::Machine,
            room,
            [None, None, Some(account), Some(server)],
        ));
    }

    pub fn close_terminal(&self, id: TerminalId) {
        self.wish(Wish::CloseTerminal(id));
    }

    /// For what happens away from the window's thread.
    pub fn reporter(&self) -> Report {
        self.report.clone()
    }

    /// The screen of a virtual machine on `home`, `None` for this computer. Answered with [`News::Screening`].
    pub fn screen(
        &self,
        home: Option<&str>,
        shown: Shown,
        plain: bool,
        sink: impl FnMut(Heard) + Send + 'static,
    ) {
        self.wish_at(home, Wish::Screen(shown, plain, Box::new(sink)));
    }

    /// Answered with [`News::Watching`].
    pub fn watch(&self, id: TerminalId, sink: impl FnMut(TerminalData) + Send + 'static) {
        self.wish(Wish::Watch(id, Box::new(sink)));
    }

    /// Answered with [`News::Attached`].
    /// A new thread will be at `place`.
    pub fn attach(&self, draft: Option<ThreadId>, given: Given, place: Option<Thing>, whole: bool) {
        self.wish(Wish::Attach(draft, given, place, whole));
    }

    pub fn mentionable(&self, place: TerminalPlace) {
        self.wish(Wish::Mentionable(place));
    }

    pub fn files(&self, thread: ThreadId) {
        self.wish(Wish::Files(thread));
    }

    pub fn file(&self, thread: ThreadId, path: String, asked: u64) {
        self.wish(Wish::File(thread, path, asked));
    }

    /// The user follows a link to a file of this computer that is in no project. No daemon reads it. Answered
    /// with [`News::File`].
    pub fn file_outside(&self, thread: ThreadId, path: String, asked: u64) {
        let report = self.report.clone();
        std::thread::spawn(move || {
            let content = crate::outside::read(&path);
            report(News::File(thread, path, asked, content));
        });
    }

    /// Answered with [`News::Fetched`].
    pub fn fetch(&self, fetch: fetch::Fetch) {
        self.wish(Wish::Fetch(fetch.thread, fetch));
    }

    pub fn change_file(&self, thread: ThreadId, change: Change) {
        self.wish(Wish::ChangeFile(thread, change));
    }

    pub fn search(&self, thread: ThreadId, words: String, how: Strictly) {
        self.wish(Wish::Search(thread, words, how));
    }

    pub fn search_threads(&self, words: String, seeker: Seeker, among: Option<Vec<ThreadId>>) {
        self.wish(Wish::SearchThreads(words, seeker, among));
    }

    pub fn save_file(&self, thread: ThreadId, save: Save) {
        self.wish(Wish::SaveFile(thread, save));
    }

    /// Refused if there is such a file already.
    pub fn write_file(&self, thread: ThreadId, path: String, text: String) {
        self.wish(Wish::WriteFile(thread, path, text));
    }

    /// For news that do not come from the daemon's answers.
    pub fn report(&self) -> Report {
        self.report.clone()
    }

    fn about(&self, at: impl Into<Spot>, ask: Ask) {
        self.wish(Wish::About(at.into(), ask));
    }

    fn wish(&self, wish: Wish) {
        if let Some(address) = wish.thing().and_then(|it| self.homes.of(it)) {
            if let Some(made) = wish.makes() {
                self.homes.put(made, &address);
            }
            return self.wish_of(&address, wish);
        }
        // The thread only ends together with the window.
        let _ = self.wishes.send(wish);
    }
}

/// Does what is wished on one computer. `own` starts its daemon, if it is this one.
async fn serve(
    route: Route,
    own: Option<(Profile, Launch)>,
    known_hosts: PathBuf,
    mut wishes: mpsc::UnboundedReceiver<Wish>,
    report: Report,
) {
    let far = own.is_none();
    let start = |report: &Report| {
        if let Some((profile, launch)) = &own {
            start_daemon(profile, *launch, report);
        }
    };
    start(&report);
    let (client, mut updates) = Client::start(route, "crucible-desktop");
    let (commands, queue) = mpsc::unbounded_channel();
    tokio::spawn(run_in_order(client.clone(), queue, report.clone()));
    let (accounts, asked) = mpsc::unbounded_channel();
    tokio::spawn(accounts_in_order(client.clone(), asked, report.clone()));
    let mut connected = false;
    // The old one may take a while to leave.
    let mut replacing = false;
    loop {
        tokio::select! {
            update = updates.recv() => {
                let Some(update) = update else { return };
                if matches!(update, Update::Unanswered { .. }) {
                    // It says nothing about whether there is a connection.
                    report(update.into());
                    continue;
                }
                let lost = matches!(update, Update::Disconnected { .. });
                replacing &= lost;
                report(update.into());
                if lost && (connected || replacing) {
                    start(&report);
                }
                connected = !lost;
            }
            wish = wishes.recv() => match wish {
                None => return,
                Some(Wish::Run(command)) => {
                    let _ = commands.send(command);
                }
                Some(Wish::Join(address, route, inbox)) => {
                    let report = from_other(address, report.clone());
                    let (client, known) = (client.clone(), known_hosts.clone());
                    tokio::spawn(async move {
                        if let Route::There(host, _) = &route {
                            learn_way(&client, host).await;
                        }
                        serve_other(route, known, inbox, report).await;
                    });
                }
                Some(Wish::Look(host, patience)) => {
                    let (client, report, known) = (client.clone(), report.clone(), known_hosts.clone());
                    tokio::spawn(async move {
                        let until = tokio::time::Instant::now() + patience;
                        let found = loop {
                            learn_way(&client, &host).await;
                            let found = host.look(&known).await;
                            if found.is_ok() || tokio::time::Instant::now() >= until {
                                break found;
                            }
                            tokio::time::sleep(BETWEEN_LOOKS).await;
                        };
                        report(News::Looked(host, found));
                    });
                }
                Some(Wish::Way(host)) => {
                    let client = client.clone();
                    tokio::spawn(async move { learn_way(&client, &host).await });
                }
                Some(Wish::Keys(host)) => {
                    let (report, known) = (report.clone(), known_hosts.clone());
                    tokio::spawn(async move {
                        let keys = host.keys(&known).await;
                        report(News::Keys(host, keys));
                    });
                }
                Some(Wish::Trust(host, keys)) => {
                    let (report, known) = (report.clone(), known_hosts.clone());
                    tokio::spawn(async move {
                        let found = match keys.trust(&known) {
                            Ok(()) => host.look(&known).await,
                            Err(error) => Err(Trouble::Other(error.to_string())),
                        };
                        report(News::Looked(host, found));
                    });
                }
                Some(Wish::Install(host, program)) => {
                    let (report, known) = (report.clone(), known_hosts.clone());
                    tokio::spawn(async move {
                        let found = match host.install(&known, &program).await {
                            Ok(()) => host.look(&known).await,
                            Err(trouble) => Err(trouble),
                        };
                        report(News::Looked(host, found));
                    });
                }
                Some(Wish::Renew(address, host)) => {
                    let (report, known) = (report.clone(), known_hosts.clone());
                    tokio::spawn(async move {
                        let brought = async {
                            let found = host.look(&known).await.map_err(Some)?;
                            let program = program_for(&found).ok_or(None)?;
                            host.install(&known, &program).await.map_err(Some)
                        };
                        report(News::Renewed(address, brought.await));
                    });
                }
                Some(Wish::Forward(address, host, port)) => {
                    let (report, known) = (report.clone(), known_hosts.clone());
                    tokio::spawn(async move {
                        let forward = Forward::open(move |port| host.dial(&known, port), port).await;
                        report(News::Forwarded(address, port, forward));
                    });
                }
                Some(Wish::Reach(address)) => {
                    let (client, report) = (client.clone(), report.clone());
                    tokio::spawn(async move {
                        let reached = client.call(Call::ReachRepository { address: address.clone() }).await;
                        report(News::Reached(address, reached.map(drop).map_err(Failure::from)));
                    });
                }
                Some(Wish::Folder(address, path)) => {
                    let (client, report) = (client.clone(), report.clone());
                    tokio::spawn(async move {
                        let found = match client.call(Call::Folder { path: path.clone() }).await {
                            Ok(Reply::Folder(folder)) => Ok(folder),
                            Ok(_) => Err(Reason::Unknown.into()),
                            Err(error) => Err(error.into()),
                        };
                        report(News::Folder(address, path, found));
                    });
                }
                Some(Wish::Open(thread)) => ask(&client, part(thread, None), &report, move |reply| match reply {
                    Reply::Conversation(conversation) => Some(News::Conversation(thread, conversation)),
                    _ => None,
                }),
                Some(Wish::Reload(thread)) => {
                    ask_all(&client, thread, &report, move |parts| News::Reloaded(thread, parts));
                }
                Some(Wish::Earlier(thread, before)) => {
                    let (client, report) = (client.clone(), report.clone());
                    tokio::spawn(async move {
                        let part = match client.call(part(thread, Some(before))).await {
                            Ok(Reply::Conversation(part)) => Ok(part),
                            Ok(_) => Err(Reason::Unknown.into()),
                            // It is asked for again once there is a connection.
                            Err(ClientError::Disconnected) => return,
                            Err(error) => Err(error.into()),
                        };
                        report(News::Earlier(thread, before, part));
                    });
                }
                Some(Wish::Accounts(call)) => {
                    let _ = accounts.send(call);
                }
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
                Some(Wish::Discard(thread, since, paths, section, against)) => {
                    let call = Call::Discard { thread, since, paths: paths.clone(), section, against };
                    ask(&client, call, &report, move |reply| match reply {
                        Reply::Restored { before } => Some(News::Discarded { thread, paths, since, before }),
                        _ => None,
                    });
                }
                Some(Wish::Pulls(project, asked)) => {
                    let (client, report) = (client.clone(), report.clone());
                    tokio::spawn(async move {
                        // An old daemon only knows whether they ended.
                        let ended = !matches!(asked.query.which, None | Some(PullWhich::Open));
                        let search = Some(Box::new(asked.query.clone()));
                        let call = Call::Pulls { project, ended, search, most: Some(asked.most) };
                        let found = match client.call(call).await {
                            Ok(Reply::Pulls { pulls, more }) => Ok(PullsFound { pulls, more }),
                            Ok(_) => Err(Reason::Unknown.into()),
                            Err(error) => Err(error.into()),
                        };
                        report(News::Pulls(project, asked, found));
                    });
                }
                Some(Wish::PullDetail(project, number)) => {
                    let (client, report) = (client.clone(), report.clone());
                    tokio::spawn(async move {
                        let found = match client.call(Call::PullDetail { project, number }).await {
                            Ok(Reply::PullDetail(detail)) => Ok(*detail),
                            Ok(_) => Err(Reason::Unknown.into()),
                            Err(error) => Err(error.into()),
                        };
                        report(News::PullDetail(project, number, found));
                    });
                }
                Some(Wish::Guide(_, url)) => {
                    let (client, report) = (client.clone(), report.clone());
                    tokio::spawn(async move {
                        // An older daemon knows of none.
                        if let Ok(Reply::Guide(now)) = client.call(Call::Guide { url: url.clone() }).await {
                            report(News::Guide(url, now));
                        }
                    });
                }
                Some(Wish::WriteGuide(project, number)) => {
                    let (client, report) = (client.clone(), report.clone());
                    tokio::spawn(async move {
                        let begun = match client.call(Call::WriteGuide { project, number }).await {
                            Ok(Reply::Guide(now)) => Ok(now),
                            Ok(_) => Err(Reason::Unknown.into()),
                            Err(error) => Err(error.into()),
                        };
                        report(News::GuideBegun(project, number, begun));
                    });
                }
                Some(Wish::ReviewPull(project, number, head, verdict, body, remarks)) => {
                    let (client, report) = (client.clone(), report.clone());
                    tokio::spawn(async move {
                        let call = Call::ReviewPull { project, number, head, verdict, body, remarks };
                        let done = match client.call(call).await {
                            Ok(Reply::Done) => Ok(()),
                            Ok(_) => Err(Reason::Unknown.into()),
                            Err(error) => Err(error.into()),
                        };
                        report(News::Reviewed(project, number, done));
                    });
                }
                Some(Wish::PullOptions(project)) => {
                    let (client, report) = (client.clone(), report.clone());
                    tokio::spawn(async move {
                        let found = match client.call(Call::PullOptions { project }).await {
                            Ok(Reply::PullOptions(options)) => Ok(options),
                            Ok(_) => Err(Reason::Unknown.into()),
                            Err(error) => Err(error.into()),
                        };
                        report(News::PullOptions(project, found));
                    });
                }
                Some(Wish::Suggest(project, what, words)) => {
                    let (client, report) = (client.clone(), report.clone());
                    tokio::spawn(async move {
                        let call = Call::Suggest { project, what, words: words.clone() };
                        let found = match client.call(call).await {
                            Ok(Reply::Suggested(found)) => Ok(found),
                            Ok(_) => Err(Reason::Unknown.into()),
                            Err(error) => Err(error.into()),
                        };
                        report(News::Suggested(project, what, words, found));
                    });
                }
                Some(Wish::EditPull(project, number, edit)) => {
                    let (client, report) = (client.clone(), report.clone());
                    tokio::spawn(async move {
                        let done = match client.call(Call::EditPull { project, number, edit }).await {
                            Ok(Reply::Done) => Ok(()),
                            Ok(_) => Err(Reason::Unknown.into()),
                            Err(error) => Err(error.into()),
                        };
                        report(News::PullEdited(project, number, done));
                    });
                }
                Some(Wish::MergeOnPage(project, number, head, act)) => {
                    let (client, report) = (client.clone(), report.clone());
                    tokio::spawn(async move {
                        let done = match client.call(Call::MergeOnPage { project, number, head, act }).await {
                            Ok(Reply::Done) => Ok(()),
                            Ok(_) => Err(Reason::Unknown.into()),
                            Err(error) => Err(error.into()),
                        };
                        report(News::MergedOnPage(project, number, act, done));
                    });
                }
                Some(Wish::Discuss(project, number, discussion, act)) => {
                    let (client, report) = (client.clone(), report.clone());
                    tokio::spawn(async move {
                        let call = Call::Discuss { project, discussion: discussion.clone(), act: act.clone() };
                        let done = match client.call(call).await {
                            Ok(Reply::Done) => Ok(()),
                            Ok(_) => Err(Reason::Unknown.into()),
                            Err(error) => Err(error.into()),
                        };
                        report(News::Discussed(project, number, discussion, act, done));
                    });
                }
                Some(Wish::Blame(project, file)) => {
                    let (client, report) = (client.clone(), report.clone());
                    tokio::spawn(async move {
                        let found = match client.call(Call::Blame { project, file: file.clone() }).await {
                            Ok(Reply::Blame { chunks, cut }) => Ok((chunks, cut)),
                            Ok(_) => Err(Reason::Unknown.into()),
                            Err(error) => Err(error.into()),
                        };
                        report(News::Blame(project, file, found));
                    });
                }
                Some(Wish::Steps(project)) => {
                    let (client, report) = (client.clone(), report.clone());
                    tokio::spawn(async move {
                        let found = match client.call(Call::Steps { project }).await {
                            Ok(Reply::Steps { steps }) => Ok(steps),
                            Ok(_) => Err(Reason::Unknown.into()),
                            Err(error) => Err(error.into()),
                        };
                        report(News::Steps(project, found));
                    });
                }
                Some(Wish::GoBack(project, to)) => {
                    let (client, report) = (client.clone(), report.clone());
                    tokio::spawn(async move {
                        let done = client.call(Call::GoBack { project, to }).await.map(|_| ()).map_err(Failure::from);
                        report(News::WentBack(project, done));
                    });
                }
                Some(Wish::History(project, file)) => {
                    let (client, report) = (client.clone(), report.clone());
                    tokio::spawn(async move {
                        let found = match client.call(Call::History { project, file: file.clone() }).await {
                            Ok(Reply::History { commits }) => Ok(commits),
                            Ok(_) => Err(Reason::Unknown.into()),
                            Err(error) => Err(error.into()),
                        };
                        report(News::History(project, file, found));
                    });
                }
                Some(Wish::Graph(project, lines)) => {
                    let (client, report) = (client.clone(), report.clone());
                    tokio::spawn(async move {
                        let call = Call::Graph { project, most: Some(crate::graph::MOST), lines };
                        let found = match client.call(call).await {
                            Ok(Reply::Graph { commits, more, branches }) => {
                                Ok(crate::graph::Found { commits, more, branches })
                            }
                            Ok(_) => Err(Reason::Unknown.into()),
                            Err(error) => Err(error.into()),
                        };
                        report(News::Graph(project, lines, found));
                    });
                }
                Some(Wish::MergeQueue(project, turn, act)) => {
                    let (client, report) = (client.clone(), report.clone());
                    tokio::spawn(async move {
                        let call = match act.clone() {
                            Some(act) => Call::ActOnQueue { project, act },
                            None => Call::MergeQueue { project },
                        };
                        let found = match client.call(call).await {
                            Ok(Reply::MergeQueue(queue)) => Ok(queue),
                            Ok(_) => Err(Reason::Unknown.into()),
                            Err(error) => Err(error.into()),
                        };
                        report(News::MergeQueue(project, turn, act, found));
                    });
                }
                Some(Wish::CommitDiff(project, id, since)) => {
                    let (client, report) = (client.clone(), report.clone());
                    tokio::spawn(async move {
                        let found = match client.call(Call::CommitDiff { project, commit: id.clone(), since: since.clone() }).await {
                            Ok(Reply::Changes { changes: Some(changes) }) => Ok(changes),
                            Ok(_) => Err(Reason::Unknown.into()),
                            Err(error) => Err(error.into()),
                        };
                        report(News::CommitDiff(project, id, since, found));
                    });
                }
                Some(Wish::PullAct(project, number, act)) => {
                    let (client, report) = (client.clone(), report.clone());
                    tokio::spawn(async move {
                        let call = Call::ActOnPull { project, number, act: act.clone() };
                        let done = match client.call(call).await {
                            Ok(Reply::Done) => Ok(()),
                            Ok(_) => Err(Reason::Unknown.into()),
                            Err(error) => Err(error.into()),
                        };
                        report(News::PullActed(project, number, act, done));
                    });
                }
                Some(Wish::TakePull(project, number, switch)) => {
                    let (client, report) = (client.clone(), report.clone());
                    tokio::spawn(async move {
                        let taken = match client.call(Call::TakePull { project, number, switch }).await {
                            Ok(Reply::PullBranch { branch }) => Ok(branch),
                            Ok(_) => Err(Reason::Unknown.into()),
                            Err(error) => Err(error.into()),
                        };
                        report(News::PullTaken(project, number, taken));
                    });
                }
                Some(Wish::PullDiff(project, number, commit)) => {
                    let (client, report) = (client.clone(), report.clone());
                    tokio::spawn(async move {
                        let call = Call::PullDiff { project, number, commit: commit.clone() };
                        let found = match client.call(call).await {
                            Ok(Reply::Changes { changes: Some(changes) }) => Ok(changes),
                            Ok(_) => Err(Reason::Unknown.into()),
                            Err(error) => Err(error.into()),
                        };
                        report(News::PullDiff(project, number, commit, found));
                    });
                }
                Some(Wish::PullKinds(project, number)) => {
                    let (client, report) = (client.clone(), report.clone());
                    tokio::spawn(async move {
                        let call = Call::PullDiff { project, number, commit: None };
                        let kinds = match client.call(call).await {
                            Ok(Reply::Changes { changes: Some(it) }) => Some(by_kind(&it.patch)),
                            _ => None,
                        };
                        report(News::PullKinds(project, number, kinds));
                    });
                }
                Some(Wish::Tracking(project, fetch)) => {
                    let (client, report) = (client.clone(), report.clone());
                    tokio::spawn(async move {
                        let found = match client.call(Call::Tracking { project, fetch }).await {
                            Ok(Reply::Tracking { tracking }) => Ok(tracking),
                            Ok(_) => Err(Reason::Unknown.into()),
                            Err(error) => Err(error.into()),
                        };
                        report(News::Tracking(project, found, false));
                    });
                }
                Some(Wish::Sync(project)) => {
                    let (client, report) = (client.clone(), report.clone());
                    tokio::spawn(async move {
                        let found = match client.call(Call::Sync { project }).await {
                            Ok(Reply::Tracking { tracking }) => Ok(tracking),
                            Ok(_) => Err(Reason::Unknown.into()),
                            Err(error) => Err(error.into()),
                        };
                        report(News::Tracking(project, found, true));
                    });
                }
                Some(Wish::Inbox(all, participating)) => {
                    let (client, report) = (client.clone(), report.clone());
                    tokio::spawn(async move {
                        let found = match client.call(Call::Inbox { all, participating }).await {
                            Ok(Reply::Inbox { notices }) => Ok(notices),
                            Ok(_) => Err(Reason::Unknown.into()),
                            Err(error) => Err(error.into()),
                        };
                        report(News::Inbox(all, participating, found));
                    });
                }
                Some(Wish::ActOnNotices(ids, act)) => {
                    let (client, report) = (client.clone(), report.clone());
                    tokio::spawn(async move {
                        let (mut done, mut left, mut why) = (Vec::new(), Vec::new(), None);
                        let slowly = ids.len() > NOTICES_IN_A_HURRY;
                        // The daemon starts a program for each of them.
                        for few in ids.chunks(NOTICES_AT_ONCE) {
                            let next = tokio::time::Instant::now() + NOTICES_PACE;
                            let calls = few.iter().map(|id| {
                                let (client, notice) = (client.clone(), id.clone());
                                tokio::spawn(
                                    async move { client.call(Call::ActOnNotice { notice, act }).await },
                                )
                            });
                            for (id, call) in few.iter().zip(calls.collect::<Vec<_>>()) {
                                let failure = match call.await {
                                    Ok(Ok(_)) => {
                                        done.push(id.clone());
                                        continue;
                                    }
                                    Ok(Err(error)) => error.into(),
                                    Err(_) => Reason::Unknown.into(),
                                };
                                left.push(id.clone());
                                why = Some(failure);
                            }
                            if slowly {
                                tokio::time::sleep_until(next).await;
                            }
                        }
                        // One that failed must not bring back the others.
                        report(News::NoticesChanged(done, Ok(())));
                        if let Some(why) = why {
                            report(News::NoticesChanged(left, Err(why)));
                        }
                    });
                }
                Some(Wish::Issues(project, asked)) => {
                    let (client, report) = (client.clone(), report.clone());
                    tokio::spawn(async move {
                        let IssuesAsked { query, most } = asked.clone();
                        // An older daemon knows only these two.
                        let (closed, search) = (query.closed == Some(true), query.words.clone());
                        let (query, most) = (Some(Box::new(query)), Some(most));
                        let call = Call::Issues { project, closed, search, query, most };
                        let found = match client.call(call).await {
                            Ok(Reply::Issues { issues, more }) => Ok(IssuesFound { issues, more }),
                            Ok(_) => Err(Reason::Unknown.into()),
                            Err(error) => Err(error.into()),
                        };
                        report(News::Issues(project, asked, found));
                    });
                }
                Some(Wish::IssueDetail(project, number)) => {
                    let (client, report) = (client.clone(), report.clone());
                    tokio::spawn(async move {
                        let found = match client.call(Call::IssueDetail { project, number }).await {
                            Ok(Reply::IssueDetail(detail)) => Ok(*detail),
                            Ok(_) => Err(Reason::Unknown.into()),
                            Err(error) => Err(error.into()),
                        };
                        report(News::IssueDetail(project, number, found));
                    });
                }
                Some(Wish::IssueTemplates(project)) => {
                    let (client, report) = (client.clone(), report.clone());
                    tokio::spawn(async move {
                        // Without them a new issue is written from nothing, which is no failure.
                        let found = match client.call(Call::IssueTemplates { project }).await {
                            Ok(Reply::IssueTemplates { templates }) => templates,
                            _ => Vec::new(),
                        };
                        report(News::IssueTemplates(project, found));
                    });
                }
                Some(Wish::CreateIssue(project, issue)) => {
                    let (client, report) = (client.clone(), report.clone());
                    tokio::spawn(async move {
                        let IssueTemplate { title, body, labels, assignees, .. } = issue;
                        let call = Call::CreateIssue { project, title, body, labels, assignees };
                        let found = match client.call(call).await {
                            Ok(Reply::Issue { number }) => Ok(number),
                            Ok(_) => Err(Reason::Unknown.into()),
                            Err(error) => Err(error.into()),
                        };
                        report(News::IssueCreated(project, found));
                    });
                }
                Some(Wish::ActOnIssue(project, number, act)) => {
                    let (client, report) = (client.clone(), report.clone());
                    tokio::spawn(async move {
                        let call = Call::ActOnIssue { project, number, act: act.clone() };
                        let done = match client.call(call).await {
                            Ok(_) => Ok(()),
                            Err(error) => Err(error.into()),
                        };
                        report(News::IssueChanged(project, number, act, done));
                    });
                }
                Some(Wish::Runs(project)) => {
                    let (client, report) = (client.clone(), report.clone());
                    tokio::spawn(async move {
                        let found = match client.call(Call::Runs { project }).await {
                            Ok(Reply::Runs { runs }) => Ok(runs),
                            Ok(_) => Err(Reason::Unknown.into()),
                            Err(error) => Err(error.into()),
                        };
                        report(News::Runs(project, found));
                    });
                }
                Some(Wish::RunDetail(project, run)) => {
                    let (client, report) = (client.clone(), report.clone());
                    tokio::spawn(async move {
                        let found = match client.call(Call::RunDetail { project, run }).await {
                            Ok(Reply::RunDetail(detail)) => Ok(detail),
                            Ok(_) => Err(Reason::Unknown.into()),
                            Err(error) => Err(error.into()),
                        };
                        report(News::RunDetail(project, run, found));
                    });
                }
                Some(Wish::ActOnRun(project, run, act)) => {
                    let (client, report) = (client.clone(), report.clone());
                    tokio::spawn(async move {
                        let done = match client.call(Call::ActOnRun { project, run, act }).await {
                            Ok(Reply::Done) => Ok(()),
                            Ok(_) => Err(Reason::Unknown.into()),
                            Err(error) => Err(error.into()),
                        };
                        report(News::ActedOnRun(project, run, done));
                    });
                }
                Some(Wish::Releases(project)) => {
                    let (client, report) = (client.clone(), report.clone());
                    tokio::spawn(async move {
                        let found = match client.call(Call::Releases { project }).await {
                            Ok(Reply::Releases { releases }) => Ok(releases),
                            Ok(_) => Err(Reason::Unknown.into()),
                            Err(error) => Err(error.into()),
                        };
                        report(News::Releases(project, found));
                    });
                }
                Some(Wish::ReleaseDetail(project, tag)) => {
                    let (client, report) = (client.clone(), report.clone());
                    tokio::spawn(async move {
                        let found = match client.call(Call::ReleaseDetail { project, tag: tag.clone() }).await {
                            Ok(Reply::ReleaseDetail(detail)) => Ok(detail),
                            Ok(_) => Err(Reason::Unknown.into()),
                            Err(error) => Err(error.into()),
                        };
                        report(News::ReleaseDetail(project, tag, found));
                    });
                }
                Some(Wish::SaveRelease(project, was, release)) => {
                    let (client, report) = (client.clone(), report.clone());
                    tokio::spawn(async move {
                        let tag = release.tag.clone();
                        let done = match client.call(Call::SaveRelease { project, was, release }).await {
                            Ok(_) => Ok(()),
                            Err(error) => Err(error.into()),
                        };
                        report(News::ReleaseChanged(project, Some(tag), done));
                    });
                }
                Some(Wish::DeleteRelease(project, tag)) => {
                    let (client, report) = (client.clone(), report.clone());
                    tokio::spawn(async move {
                        let done = match client.call(Call::DeleteRelease { project, tag }).await {
                            Ok(_) => Ok(()),
                            Err(error) => Err(error.into()),
                        };
                        report(News::ReleaseChanged(project, None, done));
                    });
                }
                Some(Wish::ReleaseNotes(project, tag, target)) => {
                    let (client, report) = (client.clone(), report.clone());
                    tokio::spawn(async move {
                        let found = match client.call(Call::ReleaseNotes { project, tag, target }).await {
                            Ok(Reply::ReleaseNotes { name, body }) => Ok((name, body)),
                            Ok(_) => Err(Reason::Unknown.into()),
                            Err(error) => Err(error.into()),
                        };
                        report(News::ReleaseNotes(project, found));
                    });
                }
                Some(Wish::Names(project)) => {
                    let (client, report) = (client.clone(), report.clone());
                    tokio::spawn(async move {
                        let found = match client.call(Call::Names { project }).await {
                            Ok(Reply::Names { names }) => Ok(names),
                            Ok(_) => Err(Reason::Unknown.into()),
                            Err(error) => Err(error.into()),
                        };
                        report(News::Names(project, found));
                    });
                }
                Some(Wish::FilesAt(project, at)) => {
                    let (client, report) = (client.clone(), report.clone());
                    tokio::spawn(async move {
                        let found = match client.call(Call::FilesAt { project, at: at.clone() }).await {
                            Ok(Reply::FilesAt { commit, files }) => Ok((commit, files)),
                            Ok(_) => Err(Reason::Unknown.into()),
                            Err(error) => Err(error.into()),
                        };
                        report(News::FilesAt(project, at, found));
                    });
                }
                Some(Wish::FileAt(project, commit, path)) => {
                    let (client, report) = (client.clone(), report.clone());
                    tokio::spawn(async move {
                        let call =
                            Call::FileAt { project, commit: commit.clone(), path: path.clone(), pull: None };
                        let found = match client.call(call).await {
                            Ok(Reply::FileAt { content, data }) => Ok((content, data)),
                            Ok(_) => Err(Reason::Unknown.into()),
                            Err(error) => Err(error.into()),
                        };
                        report(News::FileAt(project, commit, path, found));
                    });
                }
                Some(Wish::PullFile(project, number, commit, path)) => {
                    let (client, report) = (client.clone(), report.clone());
                    tokio::spawn(async move {
                        let pull = Some(number);
                        let call = Call::FileAt { project, commit: commit.clone(), path: path.clone(), pull };
                        let found = match client.call(call).await {
                            Ok(Reply::FileAt { content: Some(Content::Text { text, .. }), .. }) => {
                                Ok(Some(text))
                            }
                            Ok(Reply::FileAt { .. }) => Ok(None),
                            Ok(_) => Err(Reason::Unknown.into()),
                            Err(error) => Err(error.into()),
                        };
                        report(News::PullFile(commit, path, found));
                    });
                }
                Some(Wish::CheckLog(project, url)) => {
                    let (client, report) = (client.clone(), report.clone());
                    tokio::spawn(async move {
                        let found = match client.call(Call::CheckLog { project, url: url.clone() }).await {
                            Ok(Reply::CheckLog { log }) => Ok(log),
                            Ok(_) => Err(Reason::Unknown.into()),
                            Err(error) => Err(error.into()),
                        };
                        report(News::CheckLog(url, found));
                    });
                }
                Some(Wish::PullArtifacts(project, number, head, page)) => {
                    let (client, report) = (client.clone(), report.clone());
                    tokio::spawn(async move {
                        let call = Call::PullArtifacts { project, number, head: head.clone(), page };
                        let found = match client.call(call).await {
                            Ok(Reply::PullArtifacts(found)) => Ok(found),
                            Ok(_) => Err(Reason::Unknown.into()),
                            Err(error) => Err(error.into()),
                        };
                        report(News::PullArtifacts(project, number, (head, page), found));
                    });
                }
                Some(Wish::ForgeHosts(_)) => {
                    let (client, report) = (client.clone(), report.clone());
                    tokio::spawn(async move {
                        report(News::ForgeHosts(match client.call(Call::ForgeHosts).await {
                            Ok(Reply::ForgeHosts { hosts }) => Ok(hosts),
                            Ok(_) => Err(Reason::Unknown.into()),
                            Err(error) => Err(error.into()),
                        }));
                    });
                }
                Some(Wish::GithubYear) => {
                    let (client, report) = (client.clone(), report.clone());
                    tokio::spawn(async move {
                        report(News::GithubYear(match client.call(Call::GithubYear).await {
                            Ok(Reply::GithubYear { year }) => Ok(year),
                            Ok(_) => Err(Reason::Unknown.into()),
                            Err(error) => Err(error.into()),
                        }));
                    });
                }
                Some(Wish::PublishProject(project, publish)) => {
                    let (client, report) = (client.clone(), report.clone());
                    tokio::spawn(async move {
                        let kind = publish.host.kind;
                        let call = Call::PublishProject { project, publish };
                        report(News::Hosted(kind, match client.call(call).await {
                            Ok(Reply::Published { published }) => Ok(published),
                            Ok(_) => Err(Reason::Unknown.into()),
                            Err(error) => Err(error.into()),
                        }));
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
                Some(Wish::ClearStorage) => {
                    let (client, report) = (client.clone(), report.clone());
                    tokio::spawn(async move {
                        report(News::Cleared(match client.call(Call::Clear).await {
                            Ok(Reply::Storage(found)) => Ok(found),
                            Ok(_) => Ok(Measured::default()),
                            Err(error) => Err(error.into()),
                        }));
                    });
                }
                Some(Wish::Machine) => {
                    let (client, report) = (client.clone(), report.clone());
                    tokio::spawn(async move {
                        let known = async {
                            let Reply::Status(status) = client.call(Call::Status).await? else {
                                return Ok(Err(Reason::Unknown.into()));
                            };
                            Ok::<_, ClientError>(Ok(status))
                        };
                        report(News::Machine(match known.await {
                            Ok(known) => known,
                            Err(error) => Err(error.into()),
                        }));
                    });
                }
                Some(Wish::Quotas(call)) => {
                    let (client, report) = (client.clone(), report.clone());
                    tokio::spawn(async move {
                        report(News::Quotas(None, match client.call(call).await {
                            Ok(Reply::Quotas { sources }) => Ok(sources),
                            Ok(_) => Err(Reason::Unknown.into()),
                            Err(error) => Err(error.into()),
                        }));
                    });
                }
                Some(Wish::ResetLimits(account)) => {
                    let (client, report) = (client.clone(), report.clone());
                    tokio::spawn(async move {
                        let outcome = match client.call(Call::ResetLimits { account: account.clone() }).await {
                            Ok(Reply::LimitsReset { outcome, accounts }) => {
                                report(News::Accounts(accounts));
                                Ok(outcome)
                            }
                            Ok(_) => Err(Reason::Unknown.into()),
                            Err(error) => Err(error.into()),
                        };
                        report(News::LimitsReset(None, account, outcome));
                    });
                }
                Some(Wish::Prices(set)) => {
                    let (client, report) = (client.clone(), report.clone());
                    let call = set.map_or(Call::Prices, |prices| Call::SetPrices { prices });
                    tokio::spawn(async move {
                        report(News::Prices(None, match client.call(call).await {
                            Ok(Reply::Prices(prices)) => Ok(prices),
                            Ok(_) => Err(Reason::Unknown.into()),
                            Err(error) => Err(error.into()),
                        }));
                    });
                }
                Some(Wish::Spent(since)) => {
                    let (client, report) = (client.clone(), report.clone());
                    tokio::spawn(async move {
                        report(News::Spent(None, match client.call(Call::Spent { since }).await {
                            Ok(Reply::Spent(spent)) => Ok(spent),
                            Ok(_) => Err(Reason::Unknown.into()),
                            Err(error) => Err(error.into()),
                        }));
                    });
                }
                Some(Wish::Elsewhere(since, allow)) => {
                    let (client, report) = (client.clone(), report.clone());
                    let call = match allow {
                        Some((account, allowed)) => Call::CountElsewhere { account, allowed, since },
                        None => Call::SpentElsewhere { since },
                    };
                    tokio::spawn(async move {
                        report(News::Elsewhere(None, match client.call(call).await {
                            Ok(Reply::SpentElsewhere(spent)) => Ok(spent),
                            Ok(_) => Err(Reason::Unknown.into()),
                            Err(error) => Err(error.into()),
                        }));
                    });
                }
                Some(Wish::LastStorage) => ask(&client, Call::LastStorage, &report, |reply| match reply {
                    Reply::Storage(found) => Some(News::LastStorage(found)),
                    _ => None,
                }),
                Some(Wish::Clones) => ask(&client, Call::Clones, &report, |reply| match reply {
                    Reply::Clones { clones } => Some(News::Clones(None, clones)),
                    _ => None,
                }),
                Some(Wish::Ask(call, answer)) => {
                    let client = client.clone();
                    tokio::spawn(async move {
                        let _ = answer.send(client.call(*call).await.map_err(Failure::from));
                    });
                }
                Some(Wish::Place(place, from, to)) => {
                    tokio::spawn(copy::place(*place, from, to, report.clone()));
                }
                Some(Wish::Ignored(project, words)) => {
                    let (client, report) = (client.clone(), report.clone());
                    tokio::spawn(async move {
                        let call = Call::IgnoredFiles { project, words: words.clone() };
                        let listed = match client.call(call).await {
                            Ok(Reply::Ignored { files, cut }) => Ok((files, cut)),
                            Ok(_) => Err(Reason::Unknown.into()),
                            Err(error) => Err(error.into()),
                        };
                        report(News::Ignored(project, words, listed));
                    });
                }
                Some(Wish::RestoreDatabase(backup)) => {
                    let (client, report) = (client.clone(), report.clone());
                    tokio::spawn(async move {
                        let restored = client.call(Call::RestoreDatabase { backup }).await;
                        report(News::RestoredDatabase(restored.map(drop).map_err(Failure::from)));
                    });
                }
                Some(Wish::Replace) => {
                    replacing = true;
                    ask(&client, Call::Shutdown, &report, |_| None);
                }
                Some(Wish::StopClone(project)) => {
                    ask(&client, Call::StopClone { project }, &report, |_| None);
                }
                Some(Wish::MakeProject(project, address, folder)) => {
                    let (client, report) = (client.clone(), report.clone());
                    let call = match address {
                        Some(address) => {
                            Call::CloneProject { project, address, folder, within: String::new() }
                        }
                        None => Call::CreateProject { project, folder },
                    };
                    tokio::spawn(async move {
                        let made = client.call(call).await.map(drop).map_err(Failure::from);
                        report(News::Made(project, made));
                    });
                }
                Some(Wish::Programs) => ask(&client, Call::Programs, &report, |reply| match reply {
                    Reply::Programs { programs } => Some(News::Programs(programs)),
                    _ => None,
                }),
                Some(Wish::OpenTerminal(terminal, place, (columns, rows), [program, action, login, server])) => {
                    let call =
                        Call::OpenTerminal { terminal, place, columns, rows, colors: None, program, action, login, server, afar: far };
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
                Some(Wish::Screen(shown, plain, sink)) => {
                    let (client, report) = (client.clone(), report.clone());
                    tokio::spawn(async move {
                        let screening = screen(&client, &shown, plain, sink).await;
                        report(News::Screening(shown, screening));
                    });
                }
                Some(Wish::BrowserTab(whose, tab, size, sink)) => {
                    let screening = client.browser(whose, &tab, size, sink);
                    report(News::BrowserShown(tab, screening));
                }
                Some(Wish::ClearProfile(profile)) => {
                    let (client, report) = (client.clone(), report.clone());
                    tokio::spawn(async move {
                        let done = client.call(Call::ClearProfile { profile }).await.map_err(Failure::from);
                        // An older daemon does not know what that is, and so keeps no such profile.
                        let done = done.map_or_else(|it| it.kind == FailureKind::Invalid, |_| true);
                        report(News::ProfileCleared(profile, done));
                    });
                }
                Some(Wish::Browse((project, thread, profile), act)) => {
                    let (client, report) = (client.clone(), report.clone());
                    tokio::spawn(async move {
                        let tabs = match client.call(Call::Browse { project, thread, profile, act }).await {
                            Ok(Reply::Browser { tabs, opened }) => Ok((tabs, opened)),
                            Ok(_) => Err(Reason::Unknown.into()),
                            Err(error) => Err(error.into()),
                        };
                        report(News::Browsed(None, tabs));
                    });
                }
                Some(Wish::Attach(draft, given, _, whole)) => {
                    let (client, report) = (client.clone(), report.clone());
                    let over = match &given {
                        Given::Drawn { over, .. } => Some(over.path.clone()),
                        _ => None,
                    };
                    tokio::spawn(async move {
                        let result = attach(&client, given, whole, far).await;
                        report(match over {
                            Some(over) => News::DrawnOver(draft, over, result),
                            None => News::Attached(draft, result),
                        });
                    });
                }
                Some(Wish::Mentionable(place)) => {
                    let call = match place {
                        TerminalPlace::Thread { thread } => Call::Files { thread },
                        TerminalPlace::Project { project } => Call::ProjectFiles { project },
                        TerminalPlace::Machine => continue,
                    };
                    let (client, report) = (client.clone(), report.clone());
                    tokio::spawn(async move {
                        // Without the list, the path can still be written.
                        if let Ok(Reply::Files(files)) = client.call(call).await {
                            report(News::Mentionable(place, files.paths));
                        }
                    });
                }
                Some(Wish::Files(thread)) => {
                    let (client, report) = (client.clone(), report.clone());
                    tokio::spawn(async move {
                        report(News::Files(thread, match client.call(Call::Files { thread }).await {
                            Ok(Reply::Files(files)) => Ok(files),
                            Ok(_) => Ok(Files::default()),
                            Err(error) => Err(error.into()),
                        }));
                    });
                }
                Some(Wish::ChangeFile(thread, change)) => {
                    let (client, report) = (client.clone(), report.clone());
                    let call = match change.clone() {
                        Change::Create(path) => Call::CreateFile { thread, path },
                        Change::Move { from, to } => Call::MoveFile { thread, from, to },
                    };
                    tokio::spawn(async move {
                        let done = client.call(call).await.map(drop).map_err(Failure::from);
                        report(News::FileChanged(thread, change, done));
                    });
                }
                Some(Wish::Search(thread, words, how)) => {
                    let (client, report) = (client.clone(), report.clone());
                    tokio::spawn(async move {
                        let call = Call::Search { thread, words: words.clone(), how };
                        let found = match client.call(call).await {
                            Ok(Reply::Found(found)) => Ok(found),
                            Ok(_) => Err(Reason::Unknown.into()),
                            Err(error) => Err(error.into()),
                        };
                        report(News::Found(thread, words, how, found));
                    });
                }
                Some(Wish::SearchThreads(words, seeker, among)) => {
                    let (client, report) = (client.clone(), report.clone());
                    tokio::spawn(async move {
                        let call = Call::SearchThreads { words: words.clone(), among };
                        let said = match client.call(call).await {
                            Ok(Reply::Said(said)) => Ok(said),
                            Ok(_) => Err(Reason::Unknown.into()),
                            Err(error) => Err(error.into()),
                        };
                        report(News::Said(words, seeker, said));
                    });
                }
                Some(Wish::File(thread, path, asked)) => {
                    let (client, report) = (client.clone(), report.clone());
                    tokio::spawn(async move {
                        let content = match client.call(Call::File { thread, path: path.clone() }).await {
                            Ok(Reply::File(content)) => Ok(content),
                            Ok(_) => Err(Reason::Unknown.into()),
                            Err(error) => Err(error.into()),
                        };
                        report(News::File(thread, path, asked, content));
                    });
                }
                Some(Wish::Fetch(_, fetch)) => {
                    let (client, report) = (client.clone(), report.clone());
                    let ask = async move |call| client.call(call).await.map_err(Failure::from);
                    tokio::spawn(fetch::fetch(fetch, ask, report));
                }
                Some(Wish::WriteFile(thread, path, text)) => {
                    let (client, report) = (client.clone(), report.clone());
                    tokio::spawn(async move {
                        let done = write_new(&client, thread, path.clone(), text).await;
                        report(News::WrittenFile(thread, path, done));
                    });
                }
                Some(Wish::SaveFile(thread, Save { path, text, version })) => {
                    let (client, report) = (client.clone(), report.clone());
                    tokio::spawn(async move {
                        let call = Call::SaveFile { thread, path: path.clone(), text, version };
                        let saved = match client.call(call).await {
                            Ok(Reply::Saved { version }) => Ok(version),
                            Ok(_) => Err(Reason::Unknown.into()),
                            Err(error) => Err(error.into()),
                        };
                        report(News::SavedFile(thread, path, saved));
                    });
                }
                Some(Wish::CleanStorage(path)) => {
                    let (client, report) = (client.clone(), report.clone());
                    tokio::spawn(async move {
                        let cleaned = client.call(Call::CleanStorage { path: path.clone() }).await;
                        report(News::Cleaned(path, cleaned.map(drop).map_err(Failure::from)));
                    });
                }
                Some(Wish::RemoveWorktree(tree, discard)) => {
                    let (client, report) = (client.clone(), report.clone());
                    let call = match tree.clone() {
                        Tree::Of(thread) => Call::RemoveWorktree { thread, discard },
                        Tree::Left(path) => Call::RemoveLeftover { path, discard },
                    };
                    tokio::spawn(async move {
                        let removed = client.call(call).await.map(|reply| match reply {
                            Reply::RemovedWorktree { unsaved } => unsaved,
                            _ => Vec::new(),
                        });
                        report(News::RemovedWorktree(tree, removed.map_err(Failure::from)));
                    });
                }
                Some(Wish::Repository(project)) => {
                    let (client, report) = (client.clone(), report.clone());
                    tokio::spawn(async move {
                        // Without an answer, for example because Git is missing, the project is only a folder.
                        if let Ok(reply) = client.call(Call::Repository { project }).await
                            && let Some(news) = repository(project, reply)
                        {
                            report(news);
                        }
                    });
                }
                Some(Wish::InitRepository(project)) => {
                    let (client, report) = (client.clone(), report.clone());
                    tokio::spawn(async move {
                        let made = client.call(Call::InitRepository { project }).await;
                        report(News::Initialized(project, match made {
                            Ok(Reply::Repository { repository, fresh }) => Ok((repository, fresh)),
                            Ok(_) => Err(Reason::Unknown.into()),
                            Err(error) => Err(error.into()),
                        }));
                    });
                }
                Some(Wish::ProjectFolders(project)) => {
                    ask(&client, Call::ProjectFolders { project, addresses: false }, &report, move |reply| match reply {
                        Reply::ProjectFolders { folders, offered, .. } => {
                            Some(News::ProjectFolders(project, Listed { folders, offered }))
                        }
                        _ => None,
                    });
                }
                Some(Wish::Clonable(project)) => {
                    let (client, report) = (client.clone(), report.clone());
                    tokio::spawn(async move {
                        let call = Call::ProjectFolders { project, addresses: true };
                        let folders = match client.call(call).await {
                            Ok(Reply::ProjectFolders { folders, .. }) => folders,
                            _ => Vec::new(),
                        };
                        report(News::Clonable(project, folders));
                    });
                }
                Some(Wish::Switch(project, branch, create)) => {
                    let call = Call::Switch { project, branch, create };
                    ask(&client, call, &report, move |it| repository(project, it));
                }
                Some(Wish::Declared(project)) => {
                    let (client, report) = (client.clone(), report.clone());
                    tokio::spawn(async move {
                        // An older daemon offers none, which is nothing to tell the user.
                        if let Ok(Reply::DeclaredActions { actions, invalid }) =
                            client.call(Call::DeclaredActions { project }).await
                        {
                            report(News::Declared(project, (!invalid).then_some(actions)));
                        }
                    });
                }
                Some(Wish::Setup(project)) => {
                    ask(&client, Call::WorktreeSetup { project }, &report, move |it| setup(project, it));
                }
                Some(Wish::DrawPage(_, asked)) => {
                    let (client, report) = (client.clone(), report.clone());
                    tokio::spawn(async move {
                        let (path, colors) = (asked.path.clone(), asked.colors.clone());
                        let (width, dark, file) = (asked.width, asked.dark, asked.file);
                        let call = Call::DrawPage { path, width, colors, dark, file };
                        let drawn = match client.call(call).await {
                            Ok(Reply::PageDrawn { pictures, height }) => Ok((pictures, height)),
                            Ok(_) => Err(crate::reason::own(&"the daemon answered with something else")),
                            Err(error) => Err(error.into()),
                        };
                        report(News::PageDrawn(asked, drawn));
                    });
                }
                Some(Wish::AgentSessions(asked, call)) => {
                    let (client, report) = (client.clone(), report.clone());
                    tokio::spawn(async move {
                        report(News::AgentSessions(asked, match client.call(call).await {
                            Ok(Reply::AgentSessions(listed)) => Ok(Some(listed)),
                            Ok(_) => Ok(None),
                            Err(error) => Err(error.into()),
                        }));
                    });
                }
                Some(Wish::KnownProjects) => {
                    let (client, report) = (client.clone(), report.clone());
                    tokio::spawn(async move {
                        report(News::KnownProjects(match client.call(Call::KnownProjects).await {
                            Ok(Reply::KnownProjects { projects }) => Ok(projects),
                            Ok(_) => Err(Reason::Unknown.into()),
                            Err(error) => Err(error.into()),
                        }));
                    });
                }
                Some(Wish::BringThreads(project, add)) => {
                    let (client, report) = (client.clone(), report.clone());
                    tokio::spawn(async move {
                        let bring = async {
                            if let Some(add) = add {
                                client.run(add).await?;
                            }
                            match client.call(Call::BringThreads { project }).await? {
                                Reply::Brought { threads, failed } => Ok((threads, failed)),
                                _ => Err(Reason::Unknown.into()),
                            }
                        };
                        report(News::Brought(project, bring.await));
                    });
                }
                Some(Wish::Listening(thread)) => {
                    ask(&client, Call::Listening { thread }, &report, move |it| listening(thread, it));
                }
                Some(Wish::Written(thread, id)) => {
                    let call = Call::Written { thread, task: id.clone() };
                    ask(&client, call, &report, move |it| match it {
                        Reply::Written { text } => Some(News::Written(thread, id, text)),
                        _ => None,
                    });
                }
                Some(Wish::EndProgram(thread, pid, since)) => {
                    let (client, report) = (client.clone(), report.clone());
                    tokio::spawn(async move {
                        if let Err(error) = client.call(Call::EndProgram { thread, pid, since }).await {
                            report(News::Problem(error.into()));
                        }
                        ask(&client, Call::Listening { thread }, &report, move |it| listening(thread, it));
                    });
                }
                Some(Wish::Writing(set)) => {
                    let call = set.map_or(Call::Writing, |writing| Call::SetWriting { writing });
                    ask(&client, call, &report, |reply| match reply {
                        Reply::Writing(now) => Some(News::Writing(now)),
                        _ => None,
                    });
                }
                Some(Wish::WriteTitle(thread)) => {
                    let (client, report) = (client.clone(), report.clone());
                    tokio::spawn(async move {
                        let failed = client.call(Call::WriteTitle { thread }).await.err();
                        report(News::Retitled(thread, failed.map(Failure::from)));
                    });
                }
                Some(Wish::ToolGroups(switch)) => {
                    let call = match switch {
                        Some((group, on)) => Call::SwitchToolGroup { group, on },
                        None => Call::ToolGroups,
                    };
                    ask(&client, call, &report, |reply| match reply {
                        Reply::ToolGroups { off, leaves } => Some(News::ToolGroups(off, leaves)),
                        _ => None,
                    });
                }
                Some(Wish::RevokeTools(leaves)) => {
                    ask(&client, Call::RevokeTools { leaves }, &report, |reply| match reply {
                        Reply::ToolGroups { off, leaves } => Some(News::ToolGroups(off, leaves)),
                        _ => None,
                    });
                }
                Some(Wish::Advised(thread, on)) => {
                    ask(&client, Call::Advised { thread, on }, &report, |reply| match reply {
                        Reply::Tasks { tasks, advised, teams, templated } => {
                            Some(News::Tasks(None, tasks, advised, teams, templated))
                        }
                        _ => None,
                    });
                }
                Some(Wish::Team(thread, team, template)) => {
                    ask(&client, Call::Team { thread, team, template }, &report, |reply| match reply {
                        Reply::Tasks { tasks, advised, teams, templated } => {
                            Some(News::Tasks(None, tasks, advised, teams, templated))
                        }
                        _ => None,
                    });
                }
                Some(Wish::Tasks) => {
                    ask(&client, Call::Tasks, &report, |reply| match reply {
                        Reply::Tasks { tasks, advised, teams, templated } => {
                            Some(News::Tasks(None, tasks, advised, teams, templated))
                        }
                        _ => None,
                    });
                }
                Some(Wish::Templates(call)) => {
                    let (client, report) = (client.clone(), report.clone());
                    tokio::spawn(async move {
                        report(match client.call(call).await {
                            Ok(Reply::TeamTemplates { templates }) => News::Templates(Ok(templates)),
                            Ok(_) => News::Templates(Err(Reason::Unknown.into())),
                            Err(error) => News::Templates(Err(error.into())),
                        });
                    });
                }
                Some(Wish::Mcp(call)) => {
                    let (client, report) = (client.clone(), report.clone());
                    let finds = matches!(call, Call::McpFound);
                    let troubles = matches!(call, Call::McpTroubles | Call::BarServer { .. });
                    tokio::spawn(async move {
                        report(match client.call(call).await {
                            Ok(Reply::McpSetups { servers }) => News::Mcp(Ok(servers)),
                            Ok(Reply::McpFound { servers }) => News::McpFound(Ok(servers)),
                            Ok(Reply::McpTroubles { barred, troubles }) => {
                                News::McpTroubles(Ok((barred, troubles)))
                            }
                            Err(error) if finds => News::McpFound(Err(error.into())),
                            Err(error) if troubles => News::McpTroubles(Err(error.into())),
                            Ok(_) => News::Mcp(Err(Reason::Unknown.into())),
                            Err(error) => News::Mcp(Err(error.into())),
                        });
                    });
                }
                Some(Wish::McpSign(number, call)) => {
                    let (client, report) = (client.clone(), report.clone());
                    tokio::spawn(async move {
                        report(News::McpSign(number, client.call(call).await.map_err(Into::into)));
                    });
                }
                Some(Wish::Secrets(change)) => {
                    let (client, report) = (client.clone(), report.clone());
                    tokio::spawn(async move {
                        let answer = match client.call(Call::SecretStores { change }).await {
                            Ok(Reply::SecretStores { stores }) => Ok(stores),
                            Ok(_) => Err(Reason::Unknown.into()),
                            Err(error) => Err(error.into()),
                        };
                        report(News::SecretStores(answer));
                    });
                }
                Some(Wish::CheckSecret(secret)) => {
                    let (client, report) = (client.clone(), report.clone());
                    tokio::spawn(async move {
                        let answer = client.call(Call::CheckSecret { secret: secret.clone() }).await;
                        report(News::SecretChecked(secret, answer.map(|_| ()).map_err(Failure::from)));
                    });
                }
                Some(Wish::KeepKey(draft, number, call, _)) => {
                    let (client, report) = (client.clone(), report.clone());
                    tokio::spawn(async move {
                        let answer = match client.call(call).await {
                            Ok(Reply::KeyKept { file }) => Ok(file),
                            Ok(_) => Err(Reason::Unknown.into()),
                            Err(error) => Err(error.into()),
                        };
                        report(News::KeyKept(draft, number, answer));
                    });
                }
                Some(Wish::GiveSecret(_, request, call)) => {
                    let (client, report) = (client.clone(), report.clone());
                    tokio::spawn(async move {
                        let answer = client.call(call).await.map(drop).map_err(Into::into);
                        report(News::SecretGiven(request, answer));
                    });
                }
                Some(Wish::Services(call)) => {
                    let (client, report) = (client.clone(), report.clone());
                    let sent = !matches!(call, Call::Services);
                    tokio::spawn(async move {
                        let answer = match client.call(call).await {
                            Ok(Reply::Services { services }) => Ok(services),
                            Ok(_) => Err(Reason::Unknown.into()),
                            Err(error) => Err(error.into()),
                        };
                        report(News::Services(sent, answer));
                    });
                }
                Some(Wish::Generators(number, call)) => {
                    let (client, report) = (client.clone(), report.clone());
                    tokio::spawn(async move {
                        let answer = match client.call(call).await {
                            Ok(Reply::Writing(now)) => Ok(Some(now)),
                            Ok(Reply::Done) => Ok(None),
                            Ok(_) => Err(Reason::Unknown.into()),
                            Err(error) => Err(error.into()),
                        };
                        report(News::Generators(number, answer));
                    });
                }
                Some(Wish::Registry(number, call)) => {
                    let (client, report) = (client.clone(), report.clone());
                    tokio::spawn(async move {
                        report(News::Registry(
                            number,
                            match client.call(call).await {
                                Ok(Reply::AcpAgents { agents }) => Ok(agents),
                                Ok(_) => Err(Reason::Unknown.into()),
                                Err(error) => Err(error.into()),
                            },
                        ));
                    });
                }
                Some(Wish::AddAccount(call)) => {
                    let (client, report) = (client.clone(), report.clone());
                    tokio::spawn(async move {
                        report(News::AccountAdded(match client.call(call).await {
                            Ok(Reply::Accounts { accounts }) => Ok(accounts),
                            Ok(_) => Err(Reason::Unknown.into()),
                            Err(error) => Err(error.into()),
                        }));
                    });
                }
                Some(Wish::Forges) => {
                    let (client, report) = (client.clone(), report.clone());
                    tokio::spawn(async move {
                        report(News::Forges(match client.call(Call::Hosts).await {
                            Ok(Reply::Hosts { git, hosts }) => Ok((git, hosts)),
                            Ok(_) => Err(Reason::Unknown.into()),
                            Err(error) => Err(error.into()),
                        }));
                    });
                }
                Some(Wish::ModelClasses(set)) => {
                    let call = match set {
                        Some((account, model, class)) => Call::ModelClass { account, model, class },
                        None => Call::ModelClasses,
                    };
                    ask(&client, call, &report, |reply| match reply {
                        Reply::ModelClasses { classes } => Some(News::ModelClasses(classes)),
                        _ => None,
                    });
                }
                Some(Wish::Installs(fresh, said)) => {
                    let report = report.clone();
                    let report: Report = Arc::new(move |news| {
                        if said || !matches!(news, News::Problem(_)) {
                            report(news);
                        }
                    });
                    ask(&client, Call::Installs { fresh }, &report, installed);
                }
                Some(Wish::InstallProgram(provider)) => {
                    let (client, report, accounts) = (client.clone(), report.clone(), accounts.clone());
                    tokio::spawn(async move {
                        let (reply, refused) = match client.call(Call::Install { provider: provider.clone() }).await {
                            Ok(reply) => (Ok(reply), None),
                            // Nothing runs any more then.
                            Err(error) => {
                                (client.call(Call::Installs { fresh: false }).await, Some(error.into()))
                            }
                        };
                        reply.ok().and_then(installed).into_iter().for_each(|it| report(it));
                        report(News::ProgramInstalled(None, provider, refused));
                        // Its version is another one now.
                        let _ = accounts.send(Call::Accounts);
                    });
                }
                Some(Wish::Upkeep(set)) => {
                    let call = set.map_or(Call::Upkeep, |upkeep| Call::SetUpkeep { upkeep });
                    ask(&client, call, &report, |reply| match reply {
                        Reply::Upkeep { upkeep, checked } => Some(News::Upkeep(upkeep, checked)),
                        _ => None,
                    });
                }
                Some(Wish::AccountTasks(set)) => {
                    let call = match set {
                        Some((account, most)) => Call::AccountTasksAtOnce { account, most },
                        None => Call::AccountTasks,
                    };
                    ask(&client, call, &report, |reply| match reply {
                        Reply::AccountTasks { limits } => Some(News::AccountTasks(limits)),
                        _ => None,
                    });
                }
                Some(Wish::TasksAtOnce(most)) => {
                    let (client, report) = (client.clone(), report.clone());
                    tokio::spawn(async move {
                        if let Err(error) = client.call(Call::TasksAtOnce { most }).await {
                            report(News::Problem(error.into()));
                        }
                    });
                }
                Some(Wish::Llama(start)) => {
                    let (client, report) = (client.clone(), report.clone());
                    tokio::spawn(async move {
                        report(match client.call(Call::Llama { start }).await {
                            Ok(Reply::Local(local)) => News::Local(Ok(local)),
                            Ok(_) => News::LocalFailed(Reason::Unknown.into()),
                            Err(error) => News::LocalFailed(error.into()),
                        });
                    });
                }
                Some(Wish::LocalModel(model, act)) => {
                    let (client, report) = (client.clone(), report.clone());
                    tokio::spawn(async move {
                        report(match client.call(Call::LocalModel { model, act }).await {
                            Ok(Reply::Local(local)) => News::Local(Ok(local)),
                            Ok(_) => News::LocalFailed(Reason::Unknown.into()),
                            Err(error) => News::LocalFailed(error.into()),
                        });
                    });
                }
                Some(Wish::PauseAgents(paused)) => {
                    let (client, report) = (client.clone(), report.clone());
                    tokio::spawn(async move {
                        if let Err(error) = client.call(Call::PauseAgents { paused }).await {
                            report(News::Problem(error.into()));
                        }
                    });
                }
                Some(Wish::Power(restart)) => {
                    let (client, report) = (client.clone(), report.clone());
                    tokio::spawn(async move {
                        match client.call(Call::Power { restart }).await {
                            // It may go before it says that it goes.
                            Ok(_) | Err(ClientError::Disconnected) => {}
                            Err(error) => report(News::Problem(error.into())),
                        }
                    });
                }
                Some(Wish::ReachAgain) => client.retry(),
                Some(Wish::Wake(cards)) => {
                    let (client, report) = (client.clone(), report.clone());
                    tokio::spawn(async move {
                        let sent = tokio::task::spawn_blocking(move || crucible_client::wake::wake(&cards)).await;
                        if let Err(error) = sent.map_err(|it| crate::reason::own(&it)).and_then(|it| it.map_err(|it| crate::reason::own(&it))) {
                            return report(News::Problem(error));
                        }
                        // A computer takes a while to start. Without this it would only be tried every half minute.
                        for _ in 0..WAKING / RETRY {
                            tokio::time::sleep(std::time::Duration::from_secs(RETRY)).await;
                            client.retry();
                        }
                    });
                }
                Some(Wish::Hand(call)) => {
                    let (client, report) = (client.clone(), report.clone());
                    tokio::spawn(async move {
                        report(News::Hand(client.call(call).await.map_err(Failure::from)));
                    });
                }
                Some(Wish::Vms(order)) => {
                    let (client, report) = (client.clone(), report.clone());
                    tokio::spawn(async move {
                        let acted = order.is_some();
                        let call = match order {
                            Some((vm, act)) => Call::VmAct { vm, act },
                            None => Call::Vms,
                        };
                        report(News::Vms(
                            None,
                            match client.call(call).await {
                                Ok(Reply::Vms(vms)) => Ok(vms),
                                Ok(_) => Err(Reason::Unknown.into()),
                                Err(error) => Err(error.into()),
                            },
                            acted,
                        ));
                    });
                }
                Some(Wish::Hosts(call, asked)) => {
                    let (client, report) = (client.clone(), report.clone());
                    tokio::spawn(async move {
                        let said = client.call(*call).await.map_err(Failure::from);
                        report(News::Hosts(None, asked, said));
                    });
                }
                Some(Wish::Stirred(thread)) => {
                    let (client, report) = (client.clone(), report.clone());
                    tokio::spawn(async move {
                        // An older daemon does not know how. Then it is as it was, and nobody has to be told.
                        let answer = client.call(Call::Stirred { thread }).await;
                        report(News::Stirred(thread, matches!(answer, Ok(Reply::Stirred))));
                    });
                }
                Some(Wish::Load) => {
                    let (client, report) = (client.clone(), report.clone());
                    tokio::spawn(async move {
                        report(News::Load(match client.call(Call::Load).await {
                            Ok(Reply::Load(load)) => Ok(load),
                            Ok(_) => Err(Reason::Unknown.into()),
                            Err(error) => Err(error.into()),
                        }));
                    });
                }
                Some(Wish::Local) => {
                    let (client, report) = (client.clone(), report.clone());
                    tokio::spawn(async move {
                        report(News::Local(match client.call(Call::Local).await {
                            Ok(Reply::Local(local)) => Ok(local),
                            Ok(_) => Err(Reason::Unknown.into()),
                            Err(error) => Err(error.into()),
                        }));
                    });
                }
                Some(Wish::SwitchPlugin(account, id, on)) => {
                    let (client, report) = (client.clone(), report.clone());
                    tokio::spawn(async move {
                        if let Err(error) = client.call(Call::SwitchPlugin { account, plugin: id, on }).await {
                            report(News::Problem(error.into()));
                        }
                    });
                }
                Some(Wish::SwitchSkill(account, name, on)) => {
                    let (client, report) = (client.clone(), report.clone());
                    tokio::spawn(async move {
                        if let Err(error) = client.call(Call::SwitchSkill { account, name, on }).await {
                            report(News::Problem(error.into()));
                        }
                    });
                }
                Some(Wish::SwitchServer(account, name, on)) => {
                    let (client, report) = (client.clone(), report.clone());
                    tokio::spawn(async move {
                        if let Err(error) = client.call(Call::SwitchServer { account, name, on }).await {
                            report(News::Problem(error.into()));
                        }
                    });
                }
                Some(Wish::Skills(account, project)) => {
                    let call = Call::Skills { account: account.clone(), project };
                    ask(&client, call, &report, move |reply| match reply {
                        Reply::Skills { skills, servers, plugins } => {
                            Some(News::Skills((account, project), skills, servers, plugins))
                        }
                        _ => None,
                    });
                }
                Some(Wish::SaveSetup(project, wanted)) => {
                    let (client, report) = (client.clone(), report.clone());
                    tokio::spawn(async move {
                        let call = Call::SaveWorktreeSetup { project, setup: wanted };
                        match client.call(call).await {
                            Ok(_) => ask(&client, Call::WorktreeSetup { project }, &report, move |it| setup(project, it)),
                            Err(error) => report(News::Problem(error.into())),
                        }
                    });
                }
                Some(Wish::MoveThread(thread, branch, carry)) => {
                    let (client, report) = (client.clone(), report.clone());
                    tokio::spawn(async move {
                        let moved = client.call(Call::MoveThread { thread, branch, carry }).await;
                        report(News::MovedThread(thread, moved.map(drop).map_err(Failure::from)));
                    });
                }
                Some(Wish::MoveThreadTo(thread, project)) => {
                    let (client, report) = (client.clone(), report.clone());
                    tokio::spawn(async move {
                        let moved = client.call(Call::MoveThreadTo { thread, project }).await;
                        report(News::Relocated(thread, moved.map(drop).map_err(Failure::from)));
                    });
                }
                Some(Wish::MoveProject(project, root)) => {
                    let (client, report) = (client.clone(), report.clone());
                    tokio::spawn(async move {
                        let moved = client.call(Call::MoveProject { project, root }).await;
                        report(News::Rehomed(moved.map(drop).map_err(Failure::from)));
                    });
                }
                Some(Wish::Stands(thread, path)) => {
                    let (client, report) = (client.clone(), report.clone());
                    tokio::spawn(async move {
                        let found = match client.call(Call::Folder { path: path.clone() }).await {
                            Ok(Reply::Folder(folder)) => Ok(folder),
                            Ok(_) => Err(Reason::Unknown.into()),
                            Err(error) => Err(error.into()),
                        };
                        report(News::Stands(thread, path, found));
                    });
                }
                Some(Wish::SwitchThread(thread, branch, create)) => {
                    let (client, report) = (client.clone(), report.clone());
                    tokio::spawn(async move {
                        let moved = client.call(Call::SwitchThread { thread, branch, create }).await;
                        report(News::Switched(thread, moved.map(drop).map_err(Failure::from)));
                    });
                }
                Some(Wish::Output(thread, item)) => {
                    let (client, report) = (client.clone(), report.clone());
                    tokio::spawn(async move {
                        let output = match client.call(Call::Output { thread, item }).await {
                            Ok(Reply::Output { output }) => Ok(output),
                            Ok(_) => Err(Reason::Unknown.into()),
                            Err(error) => Err(error.into()),
                        };
                        report(News::Output(thread, item, output));
                    });
                }
                Some(Wish::LoadToCopy(thread)) => {
                    let whole = move |parts| crucible_core::join(parts, thread).0;
                    ask_all(&client, thread, &report, move |parts| News::ToCopy(thread, whole(parts)));
                }
                Some(Wish::SkipSetup(thread, then)) => {
                    let (client, report, commands) = (client.clone(), report.clone(), commands.clone());
                    tokio::spawn(async move {
                        match client.call(Call::SkipSetup { thread }).await {
                            Ok(_) => drop(commands.send(then)),
                            Err(error) => report(News::Problem(error.into())),
                        }
                    });
                }
                Some(Wish::Weigh(thread, turn, span)) => {
                    let (client, report) = (client.clone(), report.clone());
                    tokio::spawn(async move {
                        let call = Call::Changes { thread, span, ignore_space: false, against: None };
                        let weight = match client.call(call).await {
                            Ok(Reply::Changes { changes }) => changes.map(Weight::of),
                            _ => None,
                        };
                        report(News::Weighed(thread, turn, weight));
                    });
                }
                Some(Wish::Worth(thread, turn)) => {
                    let (client, report) = (client.clone(), report.clone());
                    tokio::spawn(async move {
                        let call = Call::Changes { thread, span: Span::Turn { turn }, ignore_space: false, against: None };
                        let changes = match client.call(call).await {
                            Ok(Reply::Changes { changes }) => changes,
                            // Nobody asked for them, so nobody is told either.
                            _ => None,
                        };
                        report(News::Worth(thread, turn, changes));
                    });
                }
                Some(Wish::About(spot, ask)) => {
                    let asker = Asker { client: client.clone(), spot };
                    tokio::spawn(repository::serve(asker, ask, report.clone()));
                }
            },
        }
    }
}

/// How long a computer that was woken is tried often, and how often, in seconds.
const WAKING: u64 = 180;
const RETRY: u64 = 5;

/// In a box, because the one for this computer contains it.
/// Between two looks at a computer that is still starting.
const BETWEEN_LOOKS: Duration = Duration::from_secs(3);

/// Asks how to get to a machine that the daemon here looks after. Without an answer the last way stays.
async fn learn_way(client: &Client, host: &Host) {
    let Some((machine, vm)) = host.place() else { return };
    let asked = Call::WayIn { machine: machine.to_owned(), vm: vm.map(str::to_owned) };
    if let Ok(Reply::WayIn(way)) = client.call(asked).await {
        host.goes(way);
    }
}

fn serve_other(
    route: Route,
    known_hosts: PathBuf,
    wishes: mpsc::UnboundedReceiver<Wish>,
    report: Report,
) -> std::pin::Pin<Box<dyn Future<Output = ()> + Send>> {
    Box::pin(serve(route, None, known_hosts, wishes, report))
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

/// Every answer about the accounts is the whole list. One that was read before an account left must not arrive
/// after the one that no longer has it, so the next is only asked once the last is answered.
async fn accounts_in_order(client: Client, mut calls: mpsc::UnboundedReceiver<Call>, report: Report) {
    while let Some(call) = calls.recv().await {
        let again = asked_again(&call);
        match client.call(call).await {
            // The window shows that by itself.
            Err(ClientError::Disconnected) if again => {}
            Ok(Reply::Accounts { accounts }) => report(News::Accounts(accounts)),
            Ok(_) => {}
            Err(error) => report(News::Problem(error.into())),
        }
    }
}

/// A file that is no image the daemon can take is still one that the agent can read.
async fn attach(client: &Client, given: Given, whole: bool, far: bool) -> Result<Attachment, Failure> {
    let mut called = None;
    let (file, data) = match given {
        Given::Pasted(data) => (None, data),
        Given::Drawn { over, layer } => {
            let done = tokio::task::spawn_blocking(move || crate::enlarged::paint(&over, &layer)).await;
            let (name, data) = done.map_err(|error| own(&error))?.map_err(|error| own(&error))?;
            called = Some(name);
            (None, data)
        }
        Given::Text(name, text) => {
            called = Some(name);
            (None, text.into_bytes())
        }
        Given::File(path) => {
            let read = path.clone();
            let data = tokio::task::spawn_blocking(move || std::fs::read(read)).await;
            (Some(path), data.map_err(|error| own(&error))?.map_err(|error| own(&error))?)
        }
    };
    // An agent elsewhere has no use for a path of this computer.
    let file = file.as_deref().map(plain);
    let readable = |it: Option<Attachment>| it.filter(|_| !far);
    if data.len() > LARGEST {
        return readable(file).ok_or_else(|| Reason::TooLarge.into());
    }
    // A file that is here stays where it is.
    let keeps = far || called.is_some();
    let name = called.or_else(|| file.as_ref().map(|it| it.name.clone()));
    let name = name.unwrap_or_else(|| "image.png".to_owned());
    match client.call(Call::Attach { name, data: Blob(data), whole, file: keeps }).await {
        Ok(Reply::Attached { attachment }) => Ok(attachment),
        Ok(_) => Err(Reason::NoImage.into()),
        Err(error) => {
            let failure = Failure::from(error);
            // The daemon there is older and only keeps images.
            if keeps && failure.reason == Some(Reason::NoImage) {
                return Err(Reason::OtherMachine.into());
            }
            readable(file).filter(|_| failure.reason == Some(Reason::NoImage)).ok_or(failure)
        }
    }
}

/// Never in place of a file that is there.
async fn write_new(client: &Client, thread: ThreadId, path: String, text: String) -> Result<(), Failure> {
    client.call(Call::CreateFile { thread, path: path.clone() }).await?;
    let made = client.call(Call::File { thread, path: path.clone() }).await?;
    let Reply::File(Content::Text { version, .. }) = made else { return Err(Reason::Unknown.into()) };
    client.call(Call::SaveFile { thread, path, text, version }).await?;
    Ok(())
}

type HeardSink = Box<dyn FnMut(Heard) + Send>;

/// Opens a screen over RDP where the daemon knows how, and else, or if it is to be `plain`, over VNC.
async fn screen(
    client: &Client,
    shown: &Shown,
    plain: bool,
    mut sink: HeardSink,
) -> crucible_client::Screening {
    let Shown::Host { machine, vm, .. } = shown else {
        return client.screen(shown.name(), move |it| sink(Heard::Bytes(it)));
    };
    let vm = vm.as_deref();
    let asked = Call::OpenDesktop { machine: machine.clone(), vm: vm.map(str::to_owned) };
    // An older daemon does not know what that is.
    let desktop = if plain { None } else { Some(client.call(asked).await) };
    let desktop = desktop.and_then(|it| match it {
        Ok(it) => Some(it),
        Err(error) => {
            if let ClientError::Refused(failure) = error
                && failure.reason == Some(Reason::NoSecret)
            {
                sink(Heard::NoPassword(failure));
            }
            None
        }
    });
    let Some(Reply::Desktop(desktop)) = desktop else {
        return client.machine_screen(machine, vm, move |it| sink(Heard::Bytes(it)));
    };
    let port = desktop.port;
    sink(Heard::Desktop(desktop));
    client.desktop(machine, vm, port, move |it| sink(Heard::Bytes(it)))
}

/// Whether nothing is missing if the connection is lost before the answer: the window asks again once it is back,
/// or that is what it wanted.
fn asked_again(call: &Call) -> bool {
    use Call::{Accounts, Clones, Conversation, LastStorage, Programs, Shutdown, Written};
    matches!(
        call,
        Accounts | Clones | Conversation { .. } | LastStorage | Programs | Shutdown | Written { .. }
    )
}

fn repository(project: ProjectId, reply: Reply) -> Option<News> {
    match reply {
        Reply::Repository { repository, fresh } => Some(News::Repository(project, repository, fresh)),
        _ => None,
    }
}

fn listening(thread: ThreadId, reply: Reply) -> Option<News> {
    match reply {
        Reply::Listening { programs } => Some(News::Listening(thread, programs)),
        _ => None,
    }
}

fn setup(project: ProjectId, reply: Reply) -> Option<News> {
    match reply {
        Reply::WorktreeSetup { setup, found } => Some(News::Setup(project, Known { setup, found })),
        _ => None,
    }
}

fn installed(reply: Reply) -> Option<News> {
    match reply {
        Reply::Installs { installs } => Some(News::Installs(installs)),
        _ => None,
    }
}

/// Asks for the end of a conversation, or for what is before a place in it.
fn part(thread: ThreadId, before: Option<u64>) -> Call {
    Call::Conversation { thread, short: true, parts: true, before }
}

/// Asks for one part of a conversation after the other until all of them are there.
fn ask_all(
    client: &Client,
    thread: ThreadId,
    report: &Report,
    news: impl FnOnce(Vec<Conversation>) -> News + Send + 'static,
) {
    let (client, report) = (client.clone(), report.clone());
    tokio::spawn(async move {
        let mut parts: Vec<Conversation> = Vec::new();
        loop {
            match client.call(part(thread, parts.last().and_then(|it| it.earlier))).await {
                Ok(Reply::Conversation(part)) => parts.push(part),
                // The window shows that by itself, and asks again.
                Ok(_) | Err(ClientError::Disconnected) => return,
                Err(error) => return report(News::Problem(error.into())),
            }
            if parts.last().is_some_and(|it| it.earlier.is_none()) {
                return report(news(parts));
            }
        }
    });
}

fn ask(
    client: &Client,
    call: Call,
    report: &Report,
    news: impl FnOnce(Reply) -> Option<News> + Send + 'static,
) {
    let (client, report) = (client.clone(), report.clone());
    let again = asked_again(&call);
    tokio::spawn(async move {
        match client.call(call).await {
            // The window shows that by itself.
            Err(ClientError::Disconnected) if again => {}
            Ok(reply) => {
                if let Some(news) = news(reply) {
                    report(news);
                }
            }
            Err(error) => report(News::Problem(error.into())),
        }
    });
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;

    #[test]
    fn what_is_put_into_a_new_thread_goes_to_the_computer_of_its_project() {
        let (thread, project) = (Some(ThreadId::new()), Some(Thing::Project(ProjectId::new())));
        let given = || Given::Pasted(Vec::new());
        // Nobody knows a thread that nothing was sent in yet.
        assert_eq!(Wish::Attach(thread, given(), project, true).thing(), project);
        assert_eq!(Wish::KeepKey(thread, 1, Call::Tasks, project).thing(), project);
        assert_eq!(Wish::Attach(thread, given(), None, true).thing(), thread.map(Thing::Thread));
    }

    #[test]
    fn what_is_about_a_project_or_a_thread_goes_to_its_computer() {
        let (project, thread) = (ProjectId::new(), ThreadId::new());
        for wish in [
            Wish::Steps(project),
            Wish::Blame(project, "a".into()),
            Wish::GoBack(project, "1b0c665".into()),
            Wish::InitRepository(project),
            Wish::ProjectFolders(project),
            Wish::Clonable(project),
        ] {
            assert_eq!(wish.thing(), Some(Thing::Project(project)));
        }
        for wish in [Wish::Advised(thread, true), Wish::Team(thread, None, None)] {
            assert_eq!(wish.thing(), Some(Thing::Thread(thread)));
        }
    }

    #[tokio::test]
    async fn only_what_is_not_asked_again_is_reported_as_lost() {
        let dir = tempfile::tempdir().unwrap();
        // Nobody answers there.
        let (client, _updates) = Client::start(&Profile::new(dir.path().join("data")), "test");
        let lost = async |call: Call| {
            let (send, mut told) = mpsc::unbounded_channel();
            let report: Report = Arc::new(move |news| drop(send.send(news)));
            ask(&client, call, &report, |_| None);
            drop(report);
            matches!(told.recv().await, Some(News::Problem(_)))
        };
        assert!(!lost(Call::Accounts).await);
        assert!(
            !lost(Call::Conversation { thread: ThreadId::new(), short: false, parts: false, before: None })
                .await
        );
        assert!(lost(Call::StopClone { project: ProjectId::new() }).await);
    }
}
