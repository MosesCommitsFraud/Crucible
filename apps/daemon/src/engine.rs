//! The only owner of the state. Every input is decided, stored and applied here, one after the other;
//! then its events are published and its effects carried out.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, PoisonError};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use anyhow::{Context as _, Result, anyhow};
use crucible_agent::process::MARK;
use crucible_agent::{
    Crucible, Ended, Prompt, Provider, ProviderEvent, Session, SessionSpec, SignIn, catalog,
};
use crucible_client::Profile;
use crucible_core::{Context, CutShort, Effect, Goals, Input, State};
use crucible_git::Keeping;
use crucible_proto::message::Status;
use crucible_proto::{
    Account, AccountSetup, AcpSource, Answer, Attachment, Background, Blob, Branched, COMPACT, Changes,
    Chores, Cleared, Command, CommandId, Commit, Content, Cookies, Discussing, Elsewhere, Event, Failure,
    FailureKind, Files, FolderState, HandoverId, HtmlPage, IssueAct, IssueQuery, IssueTemplate, Item, ItemId,
    ItemKind, Keep, Kept, LargeFile, LineRemark, LinkKey, LinkedItem, Listening, Logged, McpSetup, McpState,
    Measured, Merging, NameKind, Named, NoticeAct, Outgoing, Prices, Project, ProjectAction, ProjectId,
    PullQuery, PullState, Reason, ReleaseDraft, Reply, Repos, Repository, RequestId, RequestKind,
    SecretReference, SecretWish, Section, Skill, Span, Submodules, TerminalPlace, ThreadId, ThreadState,
    Tidied, Time, ToolLeave, TrackedFolder, Trees, Turn, TurnId, TurnState, Upkeep, Verdict, WorktreeSetup,
    told_quotes,
};
use crucible_store::{Store, StoreError};
use tokio::sync::{Mutex, Notify, OwnedMutexGuard, broadcast, mpsc, oneshot};
use tokio::task::JoinSet;
use tokio::time::Instant;

use crate::Providers;
use crate::attachments::Attachments;
use crate::awake::Awake;
use crate::backups;
use crate::carry::Carry;
use crate::elsewhere;
use crate::expiry::{PREFIX, Tidying};
use crate::forge::Reader;
use crate::leftovers::Leftovers;
use crate::logins::{Logins, New};
use crate::said;
use crate::setup;
use crate::storage::{Owners, Rest, own, refused, remember};
use crate::terminals::{Around, Starts, Terminals};
use crate::tuning::Tuning;

use crate::own::reading::View;
use crate::own::threads::{Change, Waiting};
use agents::{Act, Letter};
use scripts::Begins;
use threads::{Afterwards, Aim};

/// How long a provider has to confirm a stop before its process is ended.
const STOP_TIME: Duration = Duration::from_secs(10);
/// Streamed text is collected this long, so that a fast answer does not become thousands of commits.
const COLLECT: Duration = Duration::from_millis(30);
/// The most of a patch that is sent. Nobody reads more, and drawing it would take long.
const LONGEST_PATCH: usize = 2 * 1024 * 1024;
/// How many files of a stand are listed at most.
const MOST_FILES: usize = 50_000;
/// Larger files of a stand are not sent.
const LONGEST_FILE: u64 = 2 * 1024 * 1024;
/// How the requests are named that Crucible itself asks, and how long one waits for the user.
const OWN_REQUEST: &str = "crucible:";
const CONFIRMING: Duration = Duration::from_secs(10 * 60);
/// How long a session may rest before its process is ended. The next message continues it.
const REST: Duration = Duration::from_secs(30 * 60);
/// So long after a provider should have been asked again, silence means that nothing comes any more.
const STALLED: Duration = Duration::from_secs(15 * 60);
/// How often resting sessions are looked for.
const ROUND: Duration = Duration::from_secs(60);
/// How often old checkpoints are looked for.
const TIDY: Duration = Duration::from_secs(24 * 60 * 60);
/// How often the forge is asked about the pull request of one resting thread. Each time asks a server.
/// How often a project that keeps up with its server asks it.
const NEWS: Duration = Duration::from_secs(5 * 60);
const PULLS: Duration = Duration::from_secs(30 * 60);
/// How old the last sizes have to be before a turn, which may have built something, is a reason for new ones.
const MEASURE: Time = 60 * 60 * 1000;
const LIVE_EVENTS: usize = 4096;

type Answered = Result<Reply, Failure>;

/// What the agent reads below the first message after its files went back. The user sees only their own words.
const RESTORED: &str = "(Note from the app: since your last turn, the user has set the files in this folder \
back to an earlier state. Your later changes may be gone. Read a file again before you rely on what you \
remember of it.)";

/// The same after the user took back a part of the conversation.
const AHEAD: &str = "(Note from the app: the user has gone back to this point of the conversation. The files in \
this folder may already hold work from messages that you no longer see. Read a file before you rely on what you \
remember of it.)";

/// The same after the thread moved, with the new folder in between.
const MOVED: [&str; 2] = [
    "(Note from the app: since your last turn, the user has moved this conversation to another folder. From now \
on, work only in",
    "and not in the folder from before. Files can be different there, and some of your changes may be missing. \
Read a file again before you rely on what you remember of it.)",
];

/// Before and after what happened on the computer a thread came from.
const CAME: [&str; 2] = [
    "(Note from the app: this conversation began on another computer and was handed over to this one. You do not \
remember it. The branch and the files came along, also what was not committed. What was said there, as the user \
confirmed it:",
    "Work only here from now on.)",
];

/// Before and after what was said in a thread whose session could not be continued.
const FORGOTTEN: [&str; 2] = [
    "(Note from the app: your session of this conversation could not be continued, so you do not remember it. This is \
what the user asked and what you answered before the message above:",
    "The files are as you left them. Read a file before you rely on what is said here about it.)",
];

/// Most that is named of what ended with a session.
const NAMED: usize = 10;

fn logged(it: crucible_git::Logged) -> Logged {
    Logged {
        id: it.id,
        title: it.title,
        author: it.author,
        at: it.at * 1000,
        refs: it.refs,
        tags: it.tags,
        parents: it.parents,
    }
}

/// What an agent hears of work in the background that ended without the user or itself wanting that.
fn dropped(work: &[Background]) -> String {
    let mut lines = vec![
        "(Note from the app: your session ended by itself in between, not by the user. This work in the background \
         ended with it and will not report back. Start again what you still need:"
            .to_owned(),
    ];
    let title =
        |it: &Background| it.title.lines().next().unwrap_or_default().chars().take(200).collect::<String>();
    lines.extend(work.iter().take(NAMED).map(|it| format!("- {}", title(it))));
    lines.extend(work.len().checked_sub(NAMED).filter(|it| *it > 0).map(|it| format!("- and {it} more")));
    lines.join("\n") + ")"
}

/// Before and after what happened in a thread that branched off from this one.
const MERGED: [&str; 2] = [
    "(Note from the app: a copy of this conversation went on by itself, and the user has brought it back. You do not \
remember what happened there. This is what the user asked and what was answered:",
    "Its changes to files count here only if it worked in the same folder or its branch was merged. Read a file \
before you rely on them.)",
];

/// What a new thread of an agent runs with. `other` and `classed` say where that is not as in the one that starts it.
struct Runs {
    other: Option<String>,
    classed: Option<(String, String)>,
    model: Option<String>,
    mode: crucible_proto::Mode,
}

/// Whose login is to go, and how its program forgets it. Without a way it is asked to.
type Leaving = Result<(Arc<dyn Provider>, Option<SignIn>), Failure>;

enum Message {
    /// Whether the agent of `from` may touch the thread `to`, and whether that is one of its own.
    Aim {
        from: ThreadId,
        to: ThreadId,
        reply: oneshot::Sender<Result<Aim, Failure>>,
    },
    ChangeThread {
        thread: ThreadId,
        change: (Change, serde_json::Value),
        reply: oneshot::Sender<Result<String, Failure>>,
    },
    ChangeQueue {
        thread: ThreadId,
        what: Waiting,
        reply: oneshot::Sender<Result<String, Failure>>,
    },
    /// What a thread is to do once its turn has ended.
    Afterwards {
        thread: ThreadId,
        what: Afterwards,
        reply: oneshot::Sender<Result<(), Failure>>,
    },
    /// The projects of the user, for an agent.
    Projects {
        thread: ThreadId,
        reply: oneshot::Sender<Result<String, Failure>>,
    },
    NameOf {
        project: ProjectId,
        reply: oneshot::Sender<Result<String, Failure>>,
    },
    ModeOf {
        thread: ThreadId,
        reply: oneshot::Sender<Result<crucible_proto::Mode, Failure>>,
    },
    /// The turn has ended that this waited for.
    AfterTurn {
        thread: ThreadId,
        what: Afterwards,
    },
    /// Whether a thread like this could be started.
    MayStart {
        from: ThreadId,
        wish: crate::own::TaskWish,
        reply: oneshot::Sender<Result<(), Failure>>,
    },
    /// What an agent wants from the state with one of its tools.
    Act {
        thread: ThreadId,
        act: Act,
        reply: oneshot::Sender<Result<String, Failure>>,
    },
    /// The other threads of the project.
    Peers {
        thread: ThreadId,
        reply: oneshot::Sender<Result<Vec<ThreadId>, Failure>>,
    },
    /// What is to be said about the threads once there is nothing to wait for any more, or at once if it is `late`.
    Standing {
        thread: ThreadId,
        threads: Vec<ThreadId>,
        late: bool,
        reply: oneshot::Sender<Result<Option<String>, Failure>>,
    },
    /// The title of the other thread, if it may do more without asking.
    Wider {
        from: ThreadId,
        to: ThreadId,
        reply: oneshot::Sender<Result<Option<String>, Failure>>,
    },
    /// Whether the agent of the thread may change anything outside of it.
    MayChange {
        thread: ThreadId,
        reply: oneshot::Sender<Result<(), Failure>>,
    },
    /// Asks the user in the thread. `reply` hears that the question stands, `answer` what they say.
    Confirm {
        thread: ThreadId,
        kind: RequestKind,
        answer: oneshot::Sender<Answer>,
        reply: oneshot::Sender<Result<RequestId, Failure>>,
    },
    /// What an agent wants to be given with a request that is still open.
    Wished {
        request: RequestId,
        reply: oneshot::Sender<Result<SecretWish, Failure>>,
    },
    /// Nobody answered in time.
    Unconfirmed {
        thread: ThreadId,
        id: RequestId,
    },
    Run {
        id: CommandId,
        command: Command,
        reply: oneshot::Sender<Answered>,
    },
    Subscribe {
        after: Option<u64>,
        reply: oneshot::Sender<Result<(Reply, Subscription), Failure>>,
    },
    Conversation {
        thread: ThreadId,
        reply: oneshot::Sender<Answered>,
    },
    Part {
        thread: ThreadId,
        before: Option<u64>,
        short: bool,
        reply: oneshot::Sender<Answered>,
    },
    Output {
        thread: ThreadId,
        item: ItemId,
        reply: oneshot::Sender<Answered>,
    },
    AcpAdded {
        reply: oneshot::Sender<Result<Vec<String>, Failure>>,
    },
    AddAccount {
        new: New,
        setup: Option<Box<AccountSetup>>,
        reply: oneshot::Sender<Result<Option<Arc<dyn Provider>>, Failure>>,
    },
    RenameAccount {
        account: String,
        name: String,
        reply: oneshot::Sender<Answered>,
    },
    RemoveAccount {
        account: String,
        reply: oneshot::Sender<Answered>,
    },
    /// Ends what works with the account, and holds its agent until [`Message::Hold`] lets it go.
    SignOut {
        account: String,
        reply: oneshot::Sender<Leaving>,
    },
    SetUpAccount {
        account: String,
        setup: AccountSetup,
        reply: oneshot::Sender<Result<Option<Arc<dyn Provider>>, Failure>>,
    },
    /// What accounts read from a password manager.
    WantedSecrets {
        reply: oneshot::Sender<Result<Vec<SecretReference>, Failure>>,
    },
    SecretsRead {
        reply: oneshot::Sender<Result<Vec<Arc<dyn Provider>>, Failure>>,
    },
    ForgetSecrets {
        store: String,
        reply: oneshot::Sender<Result<(), Failure>>,
    },
    /// As the thread's agent may use them.
    AccountsFor {
        thread: ThreadId,
        reply: oneshot::Sender<Answered>,
    },
    Rests {
        reply: oneshot::Sender<Result<bool, Failure>>,
    },
    Prices {
        set: Option<Prices>,
        reply: oneshot::Sender<Answered>,
    },
    Upkeep {
        set: Option<Upkeep>,
        reply: oneshot::Sender<Answered>,
    },
    Providers {
        reply: oneshot::Sender<Result<Providers, Failure>>,
    },
    /// Those to look at. Nothing if only those that are due are asked for, and none is.
    Chores {
        reply: oneshot::Sender<Result<Chores, Failure>>,
    },
    Looking {
        due: bool,
        reply: oneshot::Sender<Result<Providers, Failure>>,
    },
    Looked {
        reply: oneshot::Sender<Answered>,
    },
    Accounts {
        reply: oneshot::Sender<Answered>,
    },
    Release {
        thread: ThreadId,
        reply: oneshot::Sender<Result<Released, Failure>>,
    },
    Place {
        thread: ThreadId,
        turn: Option<TurnId>,
        reply: oneshot::Sender<Result<Place, Failure>>,
    },
    Measured(Measured),
    Tidied(Tidied),
    Cleared(Cleared),
    /// Where checkpoints may be.
    Tidying {
        reply: oneshot::Sender<Result<Tidying, Failure>>,
    },
    LastStorage {
        reply: oneshot::Sender<Answered>,
    },
    /// What the folder of a thread is on.
    RanOn {
        thread: ThreadId,
        branch: Option<String>,
    },
    /// The files went back to an earlier state.
    Restored {
        thread: ThreadId,
        reply: oneshot::Sender<Result<(), Failure>>,
    },
    Depart {
        thread: ThreadId,
        branch: Option<String>,
        reply: oneshot::Sender<Result<Departure, Failure>>,
    },
    /// The project goes on in another folder.
    Rehome {
        project: ProjectId,
        root: PathBuf,
        reply: oneshot::Sender<Result<(), Failure>>,
    },
    /// It goes on in another project, or without one.
    MoveTo {
        thread: ThreadId,
        project: Option<ProjectId>,
        reply: oneshot::Sender<Result<(), Failure>>,
    },
    /// Whether there is a worktree on that branch, where it goes on then. `home` says that the folder of the
    /// project is on it.
    Join {
        thread: ThreadId,
        branch: String,
        home: bool,
        reply: oneshot::Sender<Result<bool, Failure>>,
    },
    /// It can go on in its new place.
    Arrive {
        thread: ThreadId,
        workdir: PathBuf,
        branch: Option<String>,
        reply: oneshot::Sender<Result<(), Failure>>,
    },
    /// Where build folders may be.
    Owners {
        reply: oneshot::Sender<Result<Owners, Failure>>,
    },
    /// A step of a handover. A thread that is handed out ends its session.
    Hand {
        input: Input,
        reply: oneshot::Sender<Answered>,
    },
    /// What is needed to pack a thread that was just locked for a handover.
    Packing {
        thread: ThreadId,
        reply: oneshot::Sender<Result<handover::Packing, Failure>>,
    },
    /// Where a thread from another computer is unpacked, unless it was already.
    Unpacking {
        project: ProjectId,
        id: HandoverId,
        thread: ThreadId,
        reply: oneshot::Sender<Result<handover::Unpacking, Failure>>,
    },
    Project {
        project: ProjectId,
        reply: oneshot::Sender<Result<Project, Failure>>,
    },
    Root {
        project: ProjectId,
        reply: oneshot::Sender<Result<PathBuf, Failure>>,
    },
    /// The groups of tools that are off for a thread, as its project has them.
    GroupsOff {
        thread: ThreadId,
        reply: oneshot::Sender<Answered>,
    },
    /// The profile that browsers use unless another one is meant.
    UsualProfile {
        reply: oneshot::Sender<Result<Cookies, Failure>>,
    },
    /// The thread that gave a thread its task, if one did.
    GivenBy {
        thread: ThreadId,
        reply: oneshot::Sender<Result<Option<ThreadId>, Failure>>,
    },
    /// The project of a thread, if it has one.
    /// Puts something into the turn under way.
    Show {
        thread: ThreadId,
        kind: ItemKind,
        reply: oneshot::Sender<Result<(), Failure>>,
    },
    /// The file that a command in the background writes to.
    WrittenTo {
        thread: ThreadId,
        id: String,
        reply: oneshot::Sender<Result<Option<PathBuf>, Failure>>,
    },
    /// The computer that the thread came from, if it can go back there.
    CameFrom {
        thread: ThreadId,
        reply: oneshot::Sender<Result<Option<String>, Failure>>,
    },
    ProjectOf {
        thread: ThreadId,
        reply: oneshot::Sender<Result<ProjectId, Failure>>,
    },
    Trees {
        reply: oneshot::Sender<Result<Box<Trees>, Failure>>,
    },
    Repos {
        reply: oneshot::Sender<Result<Box<Repos>, Failure>>,
    },
    /// A project's own folder, and whether something may be changed in there.
    Checkout {
        project: ProjectId,
        reply: oneshot::Sender<Result<Checkout, Failure>>,
    },
    /// The folders of all projects.
    Roots {
        reply: oneshot::Sender<Result<Vec<(ProjectId, PathBuf)>, Failure>>,
    },
    Action {
        place: TerminalPlace,
        name: String,
        reply: oneshot::Sender<Result<ProjectAction, Failure>>,
    },
    /// See [`Worker::last`].
    Last {
        thread: ThreadId,
        reply: oneshot::Sender<Result<scripts::Last, Failure>>,
    },
    Status {
        reply: oneshot::Sender<Answered>,
    },
    PauseAgents {
        paused: bool,
        reply: oneshot::Sender<Answered>,
    },
    TaskLinks {
        reply: oneshot::Sender<Answered>,
    },
    /// Lets the agent of the thread ask an advisor, or no longer.
    Advised {
        thread: ThreadId,
        on: bool,
        reply: oneshot::Sender<Answered>,
    },
    /// Whether the agent of the thread may ask an advisor, and the team it leads.
    MayAdvise {
        thread: ThreadId,
        reply: oneshot::Sender<Result<(bool, Option<crucible_proto::Team>), Failure>>,
    },
    Team {
        thread: ThreadId,
        team: Option<crucible_proto::Team>,
        template: Option<String>,
        reply: oneshot::Sender<Answered>,
    },
    TasksAtOnce {
        most: u32,
        reply: oneshot::Sender<Answered>,
    },
    /// With `change`, adds, replaces or removes a server first.
    McpSetups {
        change: Option<McpChange>,
        reply: oneshot::Sender<Answered>,
    },
    /// Where the agents have their own settings about MCP servers.
    /// With their secrets.
    McpServers {
        reply: oneshot::Sender<Result<Vec<McpSetup>, Failure>>,
    },
    McpHomes {
        reply: oneshot::Sender<Result<crate::setups::found::Homes, Failure>>,
    },
    /// With `change`, keeps or forgets a token first.
    Services {
        change: Option<crate::services::Change>,
        reply: oneshot::Sender<Answered>,
    },
    TeamTemplates {
        change: Option<TemplateChange>,
        reply: oneshot::Sender<Answered>,
    },
    /// With `set`, puts a model into a class first, or out of all.
    ModelClasses {
        set: Option<(String, String, Option<crucible_proto::ModelClass>)>,
        reply: oneshot::Sender<Answered>,
    },
    /// With `set`, changes first how short texts are written.
    Writing {
        set: Option<crucible_proto::Writing>,
        reply: oneshot::Sender<Answered>,
    },
    ChangeGenerators {
        change: crate::generators::Change,
        reply: oneshot::Sender<Answered>,
    },
    /// The one that is kept, with its key, or `wanted` as it would be kept.
    Generator {
        wanted: Result<Box<crucible_proto::Generator>, String>,
        reply: oneshot::Sender<Result<crucible_proto::Generator, Failure>>,
    },
    /// What is needed to write a guide through a pull request.
    Guiding {
        project: ProjectId,
        reply: oneshot::Sender<Result<guides::Guiding, Failure>>,
    },
    /// What is needed to write the title of a thread anew.
    Retitling {
        thread: ThreadId,
        reply: oneshot::Sender<Result<writing::Retitling, Failure>>,
    },
    Describing {
        thread: ThreadId,
        reply: oneshot::Sender<Result<writing::Describing, Failure>>,
    },
    /// A title was written for a thread that was called `before`.
    Titled {
        thread: ThreadId,
        before: String,
        title: String,
    },
    /// With `set`, limits an account first, or lifts its limit.
    AccountTasks {
        set: Option<(String, Option<u32>)>,
        reply: oneshot::Sender<Answered>,
    },
    Hold {
        provider: String,
        held: bool,
        reply: oneshot::Sender<Result<(), Failure>>,
    },
    /// With `switch`, switches a group first.
    RevokeTools {
        leaves: Vec<ToolLeave>,
        reply: oneshot::Sender<Answered>,
    },
    ToolGroups {
        switch: Option<(String, bool)>,
        reply: oneshot::Sender<Answered>,
    },
    Provider {
        thread: ThreadId,
        instance: u64,
        event: ProviderEvent,
    },
    Skills {
        of: (String, Option<ProjectId>),
        reply: oneshot::Sender<Answered>,
    },
    SkillsInFolders {
        of: (String, Option<ProjectId>),
        skills: Vec<Skill>,
    },
    McpTroubles {
        /// A server that no agent gets from now on, or gets again.
        bar: Option<(String, bool)>,
        reply: oneshot::Sender<Answered>,
    },
    SwitchServer {
        account: String,
        name: String,
        on: bool,
        reply: oneshot::Sender<Answered>,
    },
    /// The thread that a token of Crucible's own tools belongs to.
    Holder {
        token: String,
        reply: oneshot::Sender<Result<ThreadId, Failure>>,
    },
    /// A message from the agent of one thread to another.
    Relay {
        from: ThreadId,
        to: ThreadId,
        text: String,
        urgent: bool,
        files: Vec<Attachment>,
        reply: oneshot::Sender<Result<String, Failure>>,
    },
    /// A question of the agent of `from` to its advisor. Answered with where the advice will come.
    Advise {
        from: ThreadId,
        question: String,
        account: Option<String>,
        reply: oneshot::Sender<Result<oneshot::Receiver<String>, Failure>>,
    },
    /// A task for a new thread, from the agent of `from`. Answered with what it can tell the agent.
    StartTask {
        from: ThreadId,
        wish: crate::own::TaskWish,
        reply: oneshot::Sender<Result<(ThreadId, String), Failure>>,
    },
    /// What the tasks of `from` do, its report to the thread that gave it, or the end of one of its tasks.
    Tasks {
        from: ThreadId,
        report: Option<String>,
        cancel: Option<ThreadId>,
        reply: oneshot::Sender<Result<String, Failure>>,
    },
    /// What one of Crucible's own tools says about the thread, as it is now.
    Told {
        thread: ThreadId,
        tool: String,
        reply: oneshot::Sender<Result<String, Failure>>,
    },
    StopTimedOut {
        thread: ThreadId,
        turn: TurnId,
    },
    /// The worktree a message waited for is there, or could not be made.
    Placed {
        thread: ThreadId,
        turn: TurnId,
        text: String,
        attachments: Vec<Attachment>,
        /// Whether its files were kept as they were before.
        kept: bool,
        result: Result<()>,
    },
    /// The branch of a thread was named after what it is for.
    Branched {
        thread: ThreadId,
        was: String,
        branch: String,
    },
    /// Something happens while a worktree is made ready.
    Preparing {
        thread: ThreadId,
        turn: TurnId,
        event: ProviderEvent,
    },
    /// The pull request of a resting thread's branch was merged or closed, at that time if it is known.
    PullEnded {
        thread: ThreadId,
        ended: Option<Time>,
    },
    /// Whether there is a pull request for a resting thread's branch that is still open.
    PullSeen {
        thread: ThreadId,
        open: bool,
    },
    /// A watched pull request was looked at, and may have news for the thread's agent.
    Watched {
        thread: ThreadId,
        looked: Box<crate::watch::Looked>,
    },
    /// Nobody needs the thread's session at the moment. With `serves` a server of its agent still listens.
    Resting {
        thread: ThreadId,
        serves: bool,
    },
    /// Time to look for sessions nobody needs at the moment.
    Round,
    ShutDown,
}

/// Events a client has missed, and those still to come.
pub struct Subscription {
    pub backlog: Vec<(u64, Event)>,
    pub live: broadcast::Receiver<(u64, Event)>,
}

type Guards = Vec<OwnedMutexGuard<()>>;
/// How long to wait while another worktree is made or removed, so that the user need not ask again.
const PATIENCE: Duration = Duration::from_secs(5);
/// A thread that is about to work in another folder.
struct Departure {
    from: PathBuf,
    /// The project's folder.
    root: PathBuf,
    /// Where its own worktree is or will be, if it goes there.
    tree: Option<Worktree>,
    placing: OwnedMutexGuard<()>,
    keeping: Arc<Mutex<()>>,
}

/// A worktree at rest, what holds it, and what has to be waited for.
type Released = (Worktree, OwnedMutexGuard<()>, Vec<Arc<Mutex<()>>>);

#[derive(Clone)]
pub struct Engine {
    inbox: mpsc::Sender<Message>,
    terminals: Terminals,
    profile: Profile,
    elsewhere: elsewhere::Shared,
    quotas: crate::quotas::Shared,
    listed: Arc<crate::listed::Listed>,
    browsers: crate::browser::Browsers,
    machines: crate::machines::Machines,
    found: Found,
    ways: underway::Ways,
    secrets: crate::secrets::Secrets,
    key_files: crate::secrets::files::KeyFiles,
    signing: crate::signing::SignIns,
    guides: Arc<guides::Guides>,
    /// Another repository of the project that this is about, by its path.
    within: Option<String>,
    registry: Arc<crate::registry::Registry>,
    clones: crate::clones::Clones,
    queues: Arc<crate::queue::Queues>,
}

/// The seldom tools each thread found with `find_tools`, until the daemon stops.
type Found = Arc<std::sync::Mutex<HashMap<ThreadId, std::collections::BTreeSet<String>>>>;

impl Engine {
    async fn ask<T>(
        &self,
        message: impl FnOnce(oneshot::Sender<Result<T, Failure>>) -> Message,
    ) -> Result<T, Failure> {
        let gone = || Failure::from(Reason::Stopping);
        let (reply, answer) = oneshot::channel();
        self.inbox.send(message(reply)).await.map_err(|_| gone())?;
        answer.await.map_err(|_| gone())?
    }

    /// The same for another repository of the project.
    pub fn within(&self, repository: String) -> Self {
        Self { within: Some(repository), ..self.clone() }
    }

    async fn place(&self, thread: ThreadId, turn: Option<TurnId>) -> Result<Place, Failure> {
        let place = self.ask(|reply| Message::Place { thread, turn, reply }).await?;
        match &self.within {
            Some(repository) => place.within(repository.clone()).await,
            None => Ok(place),
        }
    }

    pub async fn project_folders(&self, project: ProjectId, addresses: bool) -> Answered {
        let project = self.ask(|reply| Message::Project { project, reply }).await?;
        let looked = tokio::task::spawn_blocking(move || crate::tracked::list(&project)).await;
        let mut listed = looked.map_err(|error| Failure::new(FailureKind::Internal, error.to_string()))??;
        if let Reply::ProjectFolders { folders, .. } = &mut listed
            && addresses
        {
            for it in folders.iter_mut().filter(|it| it.state == FolderState::Git) {
                it.address = address(Path::new(&it.path)).await.1;
            }
        }
        Ok(listed)
    }

    /// Lets a repository belong to a project, unless it does already.
    pub async fn track(&self, id: ProjectId, folder: PathBuf) -> Answered {
        let project = self.ask(|reply| Message::Project { project: id, reply }).await?;
        let looked = tokio::task::spawn_blocking(move || crate::tracked::with(&project, &folder)).await;
        let looked = looked.map_err(|error| Failure::new(FailureKind::Internal, error.to_string()))?;
        if let Some(folders) = looked {
            self.run(CommandId::new(), Command::TrackFolders { project: id, folders }).await?;
        }
        Ok(Reply::Done)
    }

    pub async fn run(&self, id: CommandId, command: Command) -> Answered {
        if let Command::Send { attachments, .. } | Command::ChangeQueued { attachments, .. } = &command
            && !attachments.is_empty()
        {
            // A large document takes a while, which nothing else should have to wait for.
            let (folder, files) = (self.profile.attachments(), attachments.clone());
            let read = tokio::task::spawn_blocking(move || crate::documents::prepare(&folder, &files));
            let _ = read.await;
        }
        self.ask(|reply| Message::Run { id, command, reply }).await
    }

    pub async fn subscribe(&self, after: Option<u64>) -> Result<(Reply, Subscription), Failure> {
        self.ask(|reply| Message::Subscribe { after, reply }).await
    }

    pub async fn conversation(&self, thread: ThreadId) -> Answered {
        self.ask(|reply| Message::Conversation { thread, reply }).await
    }

    /// The same without what makes it long.
    pub async fn short_conversation(&self, thread: ThreadId) -> Answered {
        self.conversation(thread).await.map(|mut reply| {
            if let Reply::Conversation(conversation) = &mut reply {
                crucible_core::shorten(conversation);
            }
            reply
        })
    }

    /// As much of it as fills one part: its end, or what is before a place in it.
    pub async fn part(&self, thread: ThreadId, before: Option<u64>, short: bool) -> Answered {
        self.ask(|reply| Message::Part { thread, before, short, reply }).await
    }

    /// All that a tool gave back.
    pub async fn output(&self, thread: ThreadId, item: ItemId) -> Answered {
        self.ask(|reply| Message::Output { thread, item, reply }).await
    }

    pub async fn accounts(&self) -> Answered {
        self.ask(|reply| Message::Accounts { reply }).await
    }

    pub async fn repository(&self, project: ProjectId) -> Answered {
        let root = self.ask(|reply| Message::Root { project, reply }).await?;
        // Git may take its time, so the engine does not wait for it.
        let (found, (home, address)) = tokio::join!(crucible_git::repository(&root), address(&root));
        let found = found.map_err(|error| Failure::new(FailureKind::Internal, format!("{error:#}")))?;
        Ok(Reply::Repository {
            fresh: found.is_none() && crucible_git::in_repository(&root),
            repository: found.map(|it| Repository {
                branch: it.branch,
                branches: it.branches,
                servers: it.servers,
                usual: it.usual,
                home,
                within: Some(it.within),
                address,
            }),
        })
    }

    pub async fn init_repository(&self, project: ProjectId) -> Answered {
        let root = self.ask(|reply| Message::Root { project, reply }).await?;
        // One in there would hide the one that is around it.
        if !crucible_git::in_repository(&root) {
            crucible_git::init(&root).await.map_err(refused)?;
        }
        self.repository(project).await
    }

    pub async fn switch(&self, project: ProjectId, branch: &str, create: bool) -> Answered {
        let root = self.ask(|reply| Message::Root { project, reply }).await?;
        crucible_git::switch(&root, branch, create).await.map_err(refused)?;
        self.repository(project).await
    }

    /// Where a thread works.
    pub async fn folder_of(&self, thread: ThreadId) -> Result<PathBuf, Failure> {
        self.folder(TerminalPlace::Thread { thread }).await
    }

    /// Where a terminal starts.
    pub async fn folder(&self, place: TerminalPlace) -> Result<PathBuf, Failure> {
        let folder = match place {
            TerminalPlace::Thread { thread } => self.place(thread, None).await?.folder,
            TerminalPlace::Project { project } => self.ask(|reply| Message::Root { project, reply }).await?,
            TerminalPlace::Machine => std::env::home_dir().unwrap_or_else(std::env::temp_dir),
        };
        if folder.is_dir() { Ok(folder) } else { Err(Failure::from(Reason::NoFolder)) }
    }

    /// The same, with what the programs there are to know.
    pub async fn around(&self, place: TerminalPlace) -> Result<Around, Failure> {
        let folder = self.folder(place).await?;
        let project = match place {
            TerminalPlace::Thread { thread } => {
                self.place(thread, None).await?.repository.unwrap_or_else(|| folder.clone())
            }
            TerminalPlace::Project { .. } => folder.clone(),
            TerminalPlace::Machine => return Ok(folder.into()),
        };
        Ok(Around { environment: setup::variables(&project, &folder), folder })
    }

    /// With `acp` it is an agent that is not known, which is fetched first if it is not here.
    pub async fn add_account(
        &self,
        mut new: New,
        setup: Option<Box<AccountSetup>>,
        acp: Option<AcpSource>,
    ) -> Answered {
        if let Some(source) = acp {
            // The user has the program elsewhere.
            let own = setup.as_ref().is_some_and(|it| !it.program.trim().is_empty());
            new.acp = Some(crate::logins::Acp::of(source, &self.registry, !own).await?);
        }
        if let Some(provider) = self.ask(|reply| Message::AddAccount { new, setup, reply }).await? {
            self.look_with_secrets(provider).await?;
        }
        self.accounts().await
    }

    pub async fn acp_agents(&self, query: &str) -> Answered {
        let mut agents = self.registry.search(query).await?;
        let added = self.ask(|reply| Message::AcpAdded { reply }).await?;
        for it in &mut agents {
            it.added = added.contains(&it.id);
        }
        Ok(Reply::AcpAgents { agents })
    }

    pub async fn fetch_acp(&self, agent: &str) -> Answered {
        self.registry.start(agent, true).await?;
        Ok(Reply::AcpAgents { agents: vec![self.registry.listed(agent).await?] })
    }

    pub async fn rename_account(&self, account: String, name: String) -> Answered {
        self.ask(|reply| Message::RenameAccount { account, name, reply }).await
    }

    pub async fn remove_account(&self, account: String) -> Answered {
        self.ask(|reply| Message::RemoveAccount { account, reply }).await
    }

    pub async fn sign_out_account(&self, account: String) -> Answered {
        let (provider, how) = self.ask(|reply| Message::SignOut { account, reply }).await?;
        let done = match how {
            Some(how) => crucible_agent::process::run_alone(how).await,
            None => {
                let keeper = provider.keeper();
                let leave = move || keeper.map_or(Ok(()), |it| it.sign_out());
                tokio::task::spawn_blocking(leave).await.map_err(Into::into).flatten()
            }
        };
        let agent = provider.account().provider;
        let look = tokio::task::spawn_blocking(move || provider.check()).await;
        self.hold(&agent, false).await?;
        look.map_err(|error| Failure::new(FailureKind::Internal, error.to_string()))?;
        done.map_err(|error| Failure::new(FailureKind::Internal, format!("could not sign out: {error:#}")))?;
        self.accounts().await
    }

    /// All accounts as their programs said they are.
    pub async fn detected(&self) -> Result<Vec<Account>, Failure> {
        let providers = self.ask(|reply| Message::Providers { reply }).await?;
        Ok(providers.values().map(|it| it.account()).collect())
    }

    /// The accounts of the programs themselves, as they were last looked at.
    pub async fn programs(&self) -> Result<Vec<Account>, Failure> {
        let providers = self.ask(|reply| Message::Providers { reply }).await?;
        Ok(providers.values().map(|it| it.account()).filter(|it| it.id == it.provider).collect())
    }

    /// Whether no thread works, whichever agent it has.
    pub async fn rests(&self) -> Result<bool, Failure> {
        self.ask(|reply| Message::Rests { reply }).await
    }

    /// Ends the resting sessions of this provider and starts no others until it is let go again. Refused while a
    /// thread works with it.
    pub async fn hold(&self, provider: &str, held: bool) -> Result<(), Failure> {
        self.ask(|reply| Message::Hold { provider: provider.into(), held, reply }).await
    }

    /// Asks all of their programs at the same time.
    pub async fn check_accounts(&self) -> Answered {
        self.look_after(false).await
    }

    /// The same, or nothing with `due` if they were looked at not long ago.
    pub async fn look_after(&self, due: bool) -> Answered {
        if due && self.waits().await? {
            return self.accounts().await;
        }
        let providers = self.ask(|reply| Message::Looking { due, reply }).await?;
        if providers.is_empty() {
            return self.accounts().await;
        }
        let mut checks = JoinSet::new();
        for provider in providers.into_values() {
            checks.spawn_blocking(move || provider.check());
        }
        checks.join_all().await;
        self.ask(|reply| Message::Looked { reply }).await
    }

    /// Answers once its program was looked at with that.
    pub async fn set_up_account(&self, account: String, setup: AccountSetup) -> Answered {
        let provider = self.ask(|reply| Message::SetUpAccount { account, setup, reply }).await?;
        if let Some(provider) = provider {
            self.look_with_secrets(provider).await?;
        }
        self.accounts().await
    }

    pub async fn upkeep(&self, set: Option<Upkeep>) -> Answered {
        self.ask(|reply| Message::Upkeep { set, reply }).await
    }

    pub async fn prices(&self, set: Option<Prices>) -> Answered {
        self.ask(|reply| Message::Prices { set, reply }).await
    }

    /// The servers that say what is left of quotas, once they were asked if `read`.
    pub async fn quotas(&self, read: bool) -> Answered {
        if read {
            self.quotas.read(now()).await;
        }
        Ok(Reply::Quotas { sources: self.quotas.all() })
    }

    pub async fn add_quota(
        &self,
        label: &str,
        url: &str,
        token: &str,
        from: Option<SecretReference>,
    ) -> Answered {
        self.quotas.add(label, url, token, from).await?;
        self.quotas(true).await
    }

    pub async fn remove_quota(&self, id: &str) -> Answered {
        self.quotas.remove(id)?;
        self.quotas(false).await
    }

    /// Like [`Self::check_accounts`], but only for what is left of the limits.
    pub async fn check_limits(&self) -> Answered {
        let providers = self.ask(|reply| Message::Providers { reply }).await?;
        let Reply::Accounts { accounts } = self.accounts().await? else { unreachable!() };
        let on = |id: &str| accounts.iter().any(|it| it.id == id && !it.unused());
        let mut checks = JoinSet::new();
        for (_, provider) in providers.into_iter().filter(|it| on(&it.0)) {
            checks.spawn_blocking(move || provider.check_limits());
        }
        checks.join_all().await;
        self.accounts().await
    }

    /// Uses up a credit of the account that starts its limits over.
    pub async fn reset_limits(&self, account: &str) -> Answered {
        let mut providers = self.ask(|reply| Message::Providers { reply }).await?;
        let provider = providers.remove(account).ok_or(Reason::NoAccount)?;
        let reset = tokio::task::spawn_blocking(move || provider.reset_limits()).await;
        let reset = reset.map_err(|error| Failure::new(FailureKind::Internal, error.to_string()))?;
        let outcome = reset.ok_or(Reason::NoReset)?.map_err(|error| {
            log::warn!("a reset credit could not be used: {error:#}");
            Reason::NoReset
        })?;
        let Reply::Accounts { accounts } = self.accounts().await? else { unreachable!() };
        Ok(Reply::LimitsReset { outcome, accounts })
    }

    /// What the turns in Crucible used since then.
    pub async fn spent(&self, since: Time) -> Answered {
        let providers = self.ask(|reply| Message::Providers { reply }).await?;
        let histories =
            providers.into_iter().filter_map(|(id, it)| Some((id, (it.account(), it.history()?))));
        let histories: HashMap<_, _> = histories.collect();
        let Reply::Prices(prices) = self.prices(None).await? else { unreachable!() };
        let count = async || {
            let listed = histories.iter().map(|(id, (account, history))| {
                (id.clone(), (account.clone(), self.listed.with(history.clone())))
            });
            said::spent(self.profile.database(), listed.collect(), prices.clone(), since).await
        };
        let (spent, unpriced) = count().await?;
        if self.listed.ask(&unpriced, now()).await { Ok(count().await?.0) } else { Ok(spent) }
    }

    /// What the agents used without Crucible. Accounts that only Crucible uses have nothing to say about that.
    pub async fn spent_elsewhere(&self, since: Time, allow: Option<(String, bool)>) -> Answered {
        let spent = self.read_elsewhere(since, allow).await?;
        let unpriced = spent.uses.iter().filter(|it| it.cost.is_none()).map(|it| it.model.clone());
        let spent = if self.listed.ask(&unpriced.collect(), now()).await {
            self.read_elsewhere(since, None).await?
        } else {
            spent
        };
        Ok(Reply::SpentElsewhere(spent))
    }

    async fn read_elsewhere(&self, since: Time, allow: Option<(String, bool)>) -> Result<Elsewhere, Failure> {
        let providers = self.ask(|reply| Message::Providers { reply }).await?;
        let Reply::Prices(prices) = self.prices(None).await? else { unreachable!() };
        let (reading, database, listed) =
            (self.elsewhere.clone(), self.profile.database(), self.listed.clone());
        let look = move || {
            let others = providers.into_values().map(|it| (it.account(), it));
            let others = others.filter(|(account, _)| !account.own && !account.missing);
            let sources = others.filter_map(|(it, provider)| {
                let history = listed.with(provider.history()?);
                Some(elsewhere::Source { account: it.id.clone(), about: it, history })
            });
            let sources: Vec<_> = sources.collect();
            let own = crucible_store::natives(&database).map_err(|it| internal(&it))?;
            let mut reading = reading.lock().unwrap_or_else(PoisonError::into_inner);
            if let Some((account, allowed)) = allow {
                if !sources.iter().any(|it| it.account == account) {
                    return Err(Reason::NoAccount.into());
                }
                reading.allow(&account, allowed)?;
            }
            Ok(reading.spent(&sources, &own, &prices, since))
        };
        let spent = tokio::task::spawn_blocking(look).await;
        spent.map_err(|error| Failure::new(FailureKind::Internal, error.to_string()))?
    }

    pub async fn sign_in(&self, account: String, afar: bool) -> Result<Starts, Failure> {
        let providers = self.ask(|reply| Message::Providers { reply }).await?;
        let provider = providers.get(&account).ok_or(Reason::NoAccount)?;
        let how = if afar { provider.sign_in_from_afar() } else { provider.sign_in() };
        let how = how.ok_or(Reason::NoProgram)?;
        Ok(Starts::SignIn(provider.account().name, how))
    }

    pub async fn server_sign_in(&self, account: String, server: &str) -> Result<Starts, Failure> {
        let providers = self.ask(|reply| Message::Providers { reply }).await?;
        let provider = providers.get(&account).ok_or(Reason::NoAccount)?;
        let how = provider.server_sign_in(server).ok_or(Reason::NoProgram)?;
        Ok(Starts::SignIn(provider.account().name, how))
    }

    /// What the user keeps under this name for the project that a terminal belongs to.
    pub async fn action(&self, place: TerminalPlace, name: String) -> Result<ProjectAction, Failure> {
        self.ask(|reply| Message::Action { place, name, reply }).await
    }

    pub async fn changes(
        &self,
        thread: ThreadId,
        span: Span,
        ignore_space: bool,
        against: Option<&str>,
    ) -> Answered {
        let turn = if let Span::Turn { turn } = span { Some(turn) } else { None };
        let place = self.place(thread, turn).await?;
        let found = place.changes(&span, ignore_space, against).await;
        let found = found.map_err(|error| Failure::new(FailureKind::Internal, format!("{error:#}")))?;
        Ok(Reply::Changes {
            changes: found.map(|it| Changes { patch: it.patch, cut: it.cut, apart: Vec::new() }),
        })
    }

    pub async fn changes_since(&self, thread: ThreadId, since: Kept) -> Answered {
        let place = self.place(thread, None).await?;
        let name = kept(thread, since);
        let found = place.changes_since(&name).await;
        let found = found.map_err(|error| Failure::new(FailureKind::Internal, format!("{error:#}")))?;
        let changes = match found {
            Some(it) => {
                let apart = crucible_git::inner_repositories(&place.folder, &name).await.map_err(refused)?;
                Some(Changes { patch: it.patch, cut: it.cut, apart })
            }
            None => None,
        };
        Ok(Reply::Changes { changes })
    }

    pub async fn restore(&self, thread: ThreadId, to: Kept) -> Answered {
        if to == Kept::Committed {
            return Err(Failure::from(Reason::NotKept));
        }
        let (worktree, _held) = self.released(thread).await?;
        let (folder, name) = (&worktree.folder, kept(thread, to));
        if !folder.exists() || !crucible_git::known(folder, &name).await.map_err(refused)? {
            return Err(Failure::from(Reason::NotKept));
        }
        let before = unused(folder, thread).await.map_err(refused)?;
        crucible_git::restore(folder, &name, &kept(thread, before)).await.map_err(refused)?;
        // Before the next message can reach the agent, which still waits for this.
        self.ask(|reply| Message::Restored { thread, reply }).await?;
        Ok(Reply::Restored { before })
    }

    pub async fn discard(
        &self,
        thread: ThreadId,
        since: Option<Kept>,
        paths: &[String],
        section: Option<Section>,
        against: Option<&str>,
    ) -> Answered {
        let (place, _held) = self.resting(thread).await?;
        let since = match since {
            Some(since) => kept(thread, since),
            None => place.base(against).await.map_err(refused)?.commit,
        };
        let before = unused(&place.folder, thread).await.map_err(refused)?;
        let name = kept(thread, before);
        let done = match (section, paths) {
            (None, _) => crucible_git::discard(&place.folder, &since, paths, &name).await,
            (Some(Section { old, new, removed, added }), [path]) => {
                let section = crucible_git::Section { old, new, removed, added };
                crucible_git::discard_section(&place.folder, &since, path, &section, &name).await
            }
            (Some(_), _) => {
                return Err(Failure::new(FailureKind::Invalid, "a section belongs to one file"));
            }
        };
        done.map_err(refused)?;
        self.ask(|reply| Message::Restored { thread, reply }).await?;
        Ok(Reply::Restored { before })
    }

    /// The thread's folder, also while an agent works in it. Until the guards are dropped, messages for it wait.
    async fn held(&self, thread: ThreadId) -> Result<(Place, Guards), Failure> {
        let found = self.place(thread, None).await?;
        let mut guards = Vec::new();
        for keeping in found.allowed()? {
            guards.push(keeping.lock_owned().await);
        }
        Ok((found, guards))
    }

    /// The same while nobody works in it.
    async fn resting(&self, thread: ThreadId) -> Result<(Place, Guards), Failure> {
        let place = async || self.place(thread, None).await;
        let busy = || Failure::from(Reason::Running);
        let found = place().await?;
        if found.busy {
            return Err(busy());
        }
        let mut guards = Vec::new();
        for keeping in found.allowed()? {
            guards.push(keeping.lock_owned().await);
        }
        // One may have begun while this waited.
        let found = place().await?;
        if found.busy { Err(busy()) } else { Ok((found, guards)) }
    }

    pub async fn outgoing(&self, thread: ThreadId, fetch: bool) -> Answered {
        let place = self.place(thread, None).await?;
        // No turn waits for the server.
        if fetch
            && !self.waits().await?
            && place.trusted
            && let Err(error) = crucible_git::fetch(&place.folder).await
        {
            log::info!("fetching failed: {error:#}");
        }
        let found = place.outgoing().await;
        let mut outgoing =
            found.map_err(|error| Failure::new(FailureKind::Internal, format!("{error:#}")))?;
        // Said before anything is committed, so that nothing is done in vain.
        if let Some(it) = outgoing.as_mut().filter(|it| it.remote.is_some())
            && let Some(branch) = it.branch.clone()
        {
            it.guarded = crate::forge::guard(&place.folder, &branch).await;
        }
        Ok(Reply::Outgoing { outgoing })
    }

    /// What the forge says about the branch of the thread's folder.
    pub async fn pull(&self, thread: ThreadId) -> Answered {
        let place = self.place(thread, None).await?;
        Ok(seen(&place).await)
    }

    pub async fn pulls(
        &self,
        project: ProjectId,
        ended: bool,
        search: Option<Box<PullQuery>>,
        most: Option<u16>,
    ) -> Answered {
        let root = self.ask(|reply| Message::Root { project, reply }).await?;
        let usual = || if ended { PullQuery::ended() } else { PullQuery::open() };
        let search = search.map_or_else(usual, |it| *it);
        let (pulls, more) = crate::forge::pulls(&root, &search, most).await?;
        Ok(Reply::Pulls { pulls, more })
    }

    /// Whether nothing is to be done now that nobody asked for.
    async fn waits(&self) -> Result<bool, Failure> {
        Ok(crate::chores::holds(self.ask(|reply| Message::Chores { reply }).await?).await)
    }

    /// Asks the server first with `fetch`. Without a server or a sign-in, what is known here still counts.
    pub async fn tracking(&self, project: ProjectId, fetch: bool) -> Answered {
        let fetch = fetch && !self.waits().await?;
        let root = self.ask(|reply| Message::Root { project, reply }).await?;
        // Asked by itself now and then, so a server that cannot be reached is no failure: what is known stays.
        if fetch && let Err(error) = crucible_git::fetch(&root).await {
            log::info!("fetching failed: {error:#}");
        } else if fetch && self.ask(|reply| Message::Repos { reply }).await?.of(Some(project)).0 {
            self.take_news(project).await;
        }
        let found = crucible_git::tracking(&root).await.map_err(refused)?;
        Ok(Reply::Tracking { tracking: found.map(tracked) })
    }

    /// Brings the project's folder to what is known of the server, if nothing is in the way there.
    async fn take_news(&self, project: ProjectId) {
        let Ok(place) = self.ask(|reply| Message::Checkout { project, reply }).await else { return };
        let mut held = Vec::new();
        for it in &place.keeping {
            held.push(it.clone().lock_owned().await);
        }
        // A turn may have started while this waited.
        let now = self.ask(|reply| Message::Checkout { project, reply }).await;
        if now.is_ok_and(|it| !it.busy)
            && let Err(error) = crucible_git::forward(&place.root).await
        {
            log::warn!("a project could not take what is new: {error:#}");
        }
    }

    pub async fn sync(&self, project: ProjectId) -> Answered {
        let root = self.ask(|reply| Message::Root { project, reply }).await?;
        let found = crucible_git::sync(&root).await.map_err(refused)?;
        Ok(Reply::Tracking { tracking: found.map(tracked) })
    }

    /// `gh` asks the forge of the user's account, wherever it runs, so it runs in the home folder.
    pub async fn inbox(&self, all: bool, participating: bool) -> Answered {
        let roots = self.ask(|reply| Message::Roots { reply }).await?;
        let home = std::env::home_dir().unwrap_or_else(std::env::temp_dir);
        Ok(Reply::Inbox { notices: crate::inbox::list(&home, all, participating, &roots).await? })
    }

    pub async fn act_on_notice(&self, id: String, act: NoticeAct) -> Answered {
        let home = std::env::home_dir().unwrap_or_else(std::env::temp_dir);
        crate::inbox::change(&home, &id, act).await?;
        Ok(Reply::Done)
    }

    pub async fn issues(&self, project: ProjectId, query: IssueQuery, most: Option<u16>) -> Answered {
        let root = self.ask(|reply| Message::Root { project, reply }).await?;
        let (issues, more) = crate::issues::list(&root, &query, most).await?;
        Ok(Reply::Issues { issues, more })
    }

    pub async fn issue_detail(&self, project: ProjectId, number: u64) -> Answered {
        let root = self.ask(|reply| Message::Root { project, reply }).await?;
        Ok(Reply::IssueDetail(Box::new(crate::issues::detail(&root, number).await?)))
    }

    pub async fn issue_templates(&self, project: ProjectId) -> Answered {
        let root = self.ask(|reply| Message::Root { project, reply }).await?;
        let read = tokio::task::spawn_blocking(move || crate::issues::templates(&root));
        Ok(Reply::IssueTemplates { templates: read.await.unwrap_or_default() })
    }

    pub async fn create_issue(&self, project: ProjectId, issue: IssueTemplate) -> Answered {
        let root = self.ask(|reply| Message::Root { project, reply }).await?;
        Ok(Reply::Issue { number: crate::issues::create(&root, &issue).await? })
    }

    pub async fn act_on_issue(&self, project: ProjectId, number: u64, act: IssueAct) -> Answered {
        let root = self.ask(|reply| Message::Root { project, reply }).await?;
        crate::issues::change(&root, number, &act).await?;
        Ok(Reply::Done)
    }

    pub async fn runs(&self, project: ProjectId) -> Answered {
        let root = self.ask(|reply| Message::Root { project, reply }).await?;
        Ok(Reply::Runs { runs: crate::runs::list(&root).await? })
    }

    pub async fn run_detail(&self, project: ProjectId, run: u64) -> Answered {
        let root = self.ask(|reply| Message::Root { project, reply }).await?;
        Ok(Reply::RunDetail(crate::runs::detail(&root, run).await?))
    }

    pub async fn act_on_run(&self, project: ProjectId, run: u64, act: crucible_proto::RunAct) -> Answered {
        let root = self.ask(|reply| Message::Root { project, reply }).await?;
        crate::runs::act_on(&root, run, act).await?;
        Ok(Reply::Done)
    }

    pub async fn releases(&self, project: ProjectId) -> Answered {
        let root = self.ask(|reply| Message::Root { project, reply }).await?;
        Ok(Reply::Releases { releases: crate::releases::list(&root).await? })
    }

    pub async fn release_detail(&self, project: ProjectId, tag: String) -> Answered {
        let root = self.ask(|reply| Message::Root { project, reply }).await?;
        Ok(Reply::ReleaseDetail(crate::releases::detail(&root, &tag).await?))
    }

    pub async fn save_release(
        &self,
        project: ProjectId,
        was: Option<String>,
        release: ReleaseDraft,
    ) -> Answered {
        let root = self.ask(|reply| Message::Root { project, reply }).await?;
        crate::releases::save(&root, was.as_deref(), &release).await?;
        Ok(Reply::Done)
    }

    pub async fn delete_release(&self, project: ProjectId, tag: String) -> Answered {
        let root = self.ask(|reply| Message::Root { project, reply }).await?;
        crate::releases::delete(&root, &tag).await?;
        Ok(Reply::Done)
    }

    pub async fn release_notes(&self, project: ProjectId, tag: String, target: String) -> Answered {
        let root = self.ask(|reply| Message::Root { project, reply }).await?;
        let (name, body) = crate::releases::notes(&root, &tag, &target).await?;
        Ok(Reply::ReleaseNotes { name, body })
    }

    pub async fn names(&self, project: ProjectId) -> Answered {
        let root = self.ask(|reply| Message::Root { project, reply }).await?;
        let found = crucible_git::names(&root)
            .await
            .map_err(|error| Failure::new(FailureKind::Internal, format!("{error:#}")))?;
        let names = found
            .into_iter()
            .map(|it| Named {
                name: it.name,
                kind: match it.kind {
                    crucible_git::Kind::Branch => NameKind::Branch,
                    crucible_git::Kind::Remote => NameKind::Remote,
                    crucible_git::Kind::Tag => NameKind::Tag,
                },
            })
            .collect();
        Ok(Reply::Names { names })
    }

    /// The files as a branch, tag or commit has them, and which commit that is.
    pub async fn files_at(&self, project: ProjectId, at: String) -> Answered {
        let root = self.ask(|reply| Message::Root { project, reply }).await?;
        let internal = |error: anyhow::Error| Failure::new(FailureKind::Internal, format!("{error:#}"));
        let Some(commit) = crucible_git::resolve(&root, &at).await.map_err(internal)? else {
            return Ok(Reply::FilesAt { commit: None, files: Files::default() });
        };
        let (paths, cut) = crucible_git::files_at(&root, &commit, MOST_FILES).await.map_err(internal)?;
        Ok(Reply::FilesAt { commit: Some(commit), files: Files { paths, cut } })
    }

    pub async fn file_at(
        &self,
        project: ProjectId,
        commit: String,
        path: String,
        pull: Option<u64>,
    ) -> Answered {
        let root = self.ask(|reply| Message::Root { project, reply }).await?;
        let internal = |error: anyhow::Error| Failure::new(FailureKind::Internal, format!("{error:#}"));
        // Only what a commit is, not a name that may have moved since.
        let here = crucible_git::resolve(&root, &commit).await.map_err(internal)?.filter(|it| *it == commit);
        let found = match (here, pull) {
            (None, Some(number)) => guides::fetched(&root, number, &commit).await,
            (here, _) => here,
        };
        let Some(id) = found else {
            return Ok(Reply::FileAt { content: None, data: None });
        };
        let Some(bytes) = crucible_git::file_at(&root, &id, &path).await.map_err(internal)? else {
            return Ok(Reply::FileAt { content: None, data: None });
        };
        let size = bytes.len() as u64;
        let version = id;
        Ok(match String::from_utf8(bytes) {
            _ if size > LONGEST_FILE => {
                Reply::FileAt { content: Some(Content::Large { bytes: size, version }), data: None }
            }
            Ok(text) if !text.contains('\0') => {
                Reply::FileAt { content: Some(Content::Text { text, version }), data: None }
            }
            Ok(text) => Reply::FileAt {
                content: Some(Content::Binary { bytes: size, version }),
                data: Some(Blob(text.into_bytes())),
            },
            Err(error) => Reply::FileAt {
                content: Some(Content::Binary { bytes: size, version }),
                data: Some(Blob(error.into_bytes())),
            },
        })
    }

    pub async fn pull_detail(&self, project: ProjectId, number: u64) -> Answered {
        let root = self.ask(|reply| Message::Root { project, reply }).await?;
        Ok(Reply::PullDetail(Box::new(crate::forge::detail(&root, number).await?)))
    }

    pub async fn history(&self, project: ProjectId, file: Option<&str>) -> Answered {
        const MOST: usize = 200;
        let root = self.ask(|reply| Message::Root { project, reply }).await?;
        let found = crucible_git::history(&root, MOST, file).await.map_err(refused)?;
        let commits = found.into_iter().map(logged).collect();
        Ok(Reply::History { commits })
    }

    pub async fn graph(&self, project: ProjectId, most: Option<u16>, lines: bool) -> Answered {
        const USUAL: u16 = 300;
        const MOST: u16 = 1000;
        let root = self.ask(|reply| Message::Root { project, reply }).await?;
        let most = usize::from(most.unwrap_or(USUAL).clamp(1, MOST));
        let found = crucible_git::graph(&root, most, lines).await.map_err(refused)?;
        let branch = |it: crucible_git::Branched| Branched {
            name: it.name,
            tip: it.tip,
            at: it.at * 1000,
            server: it.server,
            here: it.here,
            usual: it.usual,
            base: it.base,
            ahead: it.ahead,
            behind: it.behind,
            added: it.lines.map(|it| it.0),
            removed: it.lines.map(|it| it.1),
        };
        Ok(Reply::Graph {
            commits: found.commits.into_iter().map(logged).collect(),
            more: found.more,
            branches: found.branches.into_iter().map(branch).collect(),
        })
    }

    pub async fn steps(&self, project: ProjectId) -> Answered {
        const MOST: usize = 30;
        let root = self.ask(|reply| Message::Root { project, reply }).await?;
        let found = crucible_git::steps(&root, MOST).await.map_err(refused)?;
        let steps = found
            .into_iter()
            .map(|it| crucible_proto::Step { before: it.before, what: it.what, at: it.at * 1000 })
            .collect();
        Ok(Reply::Steps { steps })
    }

    pub async fn blame(&self, project: ProjectId, file: &str) -> Answered {
        const MOST: usize = 5000;
        let root = self.ask(|reply| Message::Root { project, reply }).await?;
        let (found, cut) = crucible_git::blame(&root, file, MOST).await.map_err(refused)?;
        let chunks = found
            .into_iter()
            .map(|it| crucible_proto::Blamed {
                commit: it.commit,
                title: it.title,
                author: it.author,
                at: it.at * 1000,
                first: it.first,
                lines: it.lines,
            })
            .collect();
        Ok(Reply::Blame { chunks, cut })
    }

    pub async fn go_back(&self, project: ProjectId, to: &str) -> Answered {
        let root = self.ask(|reply| Message::Root { project, reply }).await?;
        crucible_git::go_back(&root, to).await.map_err(refused)?;
        Ok(Reply::Done)
    }

    pub async fn commit_diff(&self, project: ProjectId, id: &str, since: Option<&str>) -> Answered {
        let root = self.ask(|reply| Message::Root { project, reply }).await?;
        let found =
            crucible_git::changes_of(&root, id, since, LONGEST_PATCH, false).await.map_err(refused)?;
        let found = found.ok_or(Failure::from(Reason::NoCommit))?;
        let changes = Changes { patch: found.patch, cut: found.cut, apart: Vec::new() };
        Ok(Reply::Changes { changes: Some(changes) })
    }

    pub async fn pull_diff(&self, project: ProjectId, number: u64, commit: Option<String>) -> Answered {
        let root = self.ask(|reply| Message::Root { project, reply }).await?;
        Ok(Reply::Changes { changes: Some(crate::forge::diff(&root, number, commit.as_deref()).await?) })
    }

    pub async fn act_on_pull(
        &self,
        project: ProjectId,
        number: u64,
        act: crucible_proto::PullAct,
    ) -> Answered {
        let root = self.ask(|reply| Message::Root { project, reply }).await?;
        crate::forge::act_on_pull(&root, number, &act).await?;
        Ok(Reply::Done)
    }

    pub async fn take_pull(&self, project: ProjectId, number: u64, switch: bool) -> Answered {
        let root = self.ask(|reply| Message::Root { project, reply }).await?;
        Ok(Reply::PullBranch { branch: crate::forge::take(&root, number, switch).await? })
    }

    pub async fn review_pull(
        &self,
        project: ProjectId,
        number: u64,
        head: String,
        verdict: Verdict,
        body: String,
        remarks: Vec<LineRemark>,
    ) -> Answered {
        let root = self.ask(|reply| Message::Root { project, reply }).await?;
        crate::forge::review(&root, number, &head, verdict, &body, &remarks).await?;
        Ok(Reply::Done)
    }

    pub async fn suggest(
        &self,
        project: ProjectId,
        what: crucible_proto::Suggest,
        words: String,
    ) -> Answered {
        let root = self.ask(|reply| Message::Root { project, reply }).await?;
        Ok(Reply::Suggested(crate::forge::suggest(&root, what, words.trim()).await?))
    }

    pub async fn pull_options(&self, project: ProjectId) -> Answered {
        let root = self.ask(|reply| Message::Root { project, reply }).await?;
        Ok(Reply::PullOptions(crate::forge::options(&root).await?))
    }

    pub async fn edit_pull(
        &self,
        project: ProjectId,
        number: u64,
        edit: crucible_proto::PullEdit,
    ) -> Answered {
        let root = self.ask(|reply| Message::Root { project, reply }).await?;
        crate::forge::edit(&root, number, &edit).await?;
        Ok(Reply::Done)
    }

    pub async fn merge_on_page(
        &self,
        project: ProjectId,
        number: u64,
        head: String,
        act: crucible_proto::MergeAct,
    ) -> Answered {
        let root = self.ask(|reply| Message::Root { project, reply }).await?;
        let strip = self.ask(|reply| Message::Repos { reply }).await?.of(Some(project)).1;
        crate::forge::merge_on_page(&root, number, &head, act, strip).await?;
        Ok(Reply::Done)
    }

    pub async fn merge_queue(&self, project: ProjectId) -> Answered {
        self.ask(|reply| Message::Root { project, reply }).await?;
        Ok(Reply::MergeQueue(self.queues.of(project)))
    }

    pub async fn act_on_queue(&self, project: ProjectId, act: crucible_proto::QueueAct) -> Answered {
        self.ask(|reply| Message::Root { project, reply }).await?;
        Ok(Reply::MergeQueue(self.queues.change(project, act, now())?))
    }

    /// Where the repository of a project is, and whether agents are left out of what is written there.
    pub async fn merges_in(&self, project: ProjectId) -> Result<(PathBuf, bool), Failure> {
        let root = self.ask(|reply| Message::Root { project, reply }).await?;
        let strip = self.ask(|reply| Message::Repos { reply }).await?.of(Some(project)).1;
        Ok((root, strip))
    }

    pub async fn discuss(&self, project: ProjectId, discussion: String, act: Discussing) -> Answered {
        let root = self.ask(|reply| Message::Root { project, reply }).await?;
        crate::forge::discuss(&root, &discussion, &act).await?;
        Ok(Reply::Done)
    }

    pub async fn check_log(&self, project: ProjectId, url: String) -> Answered {
        let root = self.ask(|reply| Message::Root { project, reply }).await?;
        Ok(Reply::CheckLog { log: crate::forge::log(&root, &url, Reader::User).await? })
    }

    pub async fn pull_artifacts(&self, project: ProjectId, number: u64, head: &str, page: u32) -> Answered {
        let root = self.ask(|reply| Message::Root { project, reply }).await?;
        Ok(Reply::PullArtifacts(crate::forge::artifacts(&root, number, head, page).await?))
    }

    /// Pushes first, because the forge can only show what it has.
    /// With `write`, an empty title or description is written from what the branch changes.
    pub async fn open_pull(
        &self,
        thread: ThreadId,
        title: &str,
        body: &str,
        draft: bool,
        write: bool,
    ) -> Answered {
        let (title, body) = (title.trim(), body.trim());
        if title.is_empty() && !write {
            return Err(Failure::new(FailureKind::Invalid, "a pull request needs a title"));
        }
        if crucible_git::credits_agent(body) || crucible_git::credits_agent(title) {
            return Err(Reason::CreditsAgent.into());
        }
        self.push(thread).await?;
        let place = self.place(thread, None).await?;
        let found = place.outgoing().await.map_err(refused)?.unwrap_or_default();
        let written = if write && (title.is_empty() || body.is_empty()) && found.onto.is_some() {
            self.pull_words(thread, &place.folder, &found).await?
        } else {
            Default::default()
        };
        let title = if title.is_empty() { written.0.as_str() } else { title };
        let body = if body.is_empty() { written.1.as_str() } else { body };
        let branch = found.branch.ok_or(Reason::NoBranch)?;
        let onto = found.onto.ok_or(Reason::NoBranch)?;
        crate::forge::open(&place.folder, &branch, &onto, title, body, draft).await?;
        let seen = seen(&place).await;
        if let Reply::Pull { pull: Some(pull), .. } = &seen {
            self.link_own(thread, pull.clone()).await;
        }
        Ok(seen)
    }

    pub async fn ready_pull(&self, thread: ThreadId, number: u64) -> Answered {
        let place = self.place(thread, None).await?;
        place.allowed()?;
        crate::forge::ready(&place.folder, number).await?;
        Ok(seen(&place).await)
    }

    pub async fn merge_pull(&self, thread: ThreadId, number: u64, head: &str, how: Merging) -> Answered {
        let place = self.place(thread, None).await?;
        place.allowed()?;
        // A thread may have none.
        let project = self.ask(|reply| Message::ProjectOf { thread, reply }).await.ok();
        let strip = self.ask(|reply| Message::Repos { reply }).await?.of(project).1;
        crate::forge::merge(&place.folder, number, head, how, strip).await?;
        Ok(seen(&place).await)
    }

    pub async fn push(&self, thread: ThreadId) -> Answered {
        let place = self.place(thread, None).await?;
        let mut held = Vec::new();
        for keeping in place.allowed()? {
            held.push(keeping.lock_owned().await);
        }
        let way = self.ways.begin(thread);
        let done = crucible_git::push(&place.folder, &|it| way.hear(it)).await;
        drop(way);
        done.map_err(refused)?;
        self.outgoing(thread, false).await
    }

    pub async fn storage(&self) -> Answered {
        let owners = self.ask(|reply| Message::Owners { reply }).await?;
        let profile = self.profile.clone();
        let measured =
            tokio::task::spawn_blocking(move || Measured { own: own(&profile), ..owners.measure() }).await;
        let measured = measured.map_err(|error| Failure::new(FailureKind::Internal, error.to_string()))?;
        let states = self.ask(|reply| Message::Tidying { reply }).await?.count().await;
        let measured = Measured { at: Some(now()), states, ..measured };
        let _ = self.inbox.send(Message::Measured(measured)).await;
        self.last_storage().await
    }

    pub async fn last_storage(&self) -> Answered {
        self.ask(|reply| Message::LastStorage { reply }).await
    }

    /// Removes what the user wants removed on its own, right now.
    pub async fn clear(&self) -> Answered {
        self.clean_unused().await;
        self.last_storage().await
    }

    /// Deletes the build folders in worktrees that nobody has needed for a while, whole worktrees that the user does not
    /// want to keep any longer, and old logs.
    async fn clean_unused(&self) {
        let mut done = Vec::new();
        self.clean_builds(&mut done).await;
        self.clean_worktrees(None, &mut done).await;
        done.extend(self.clean_logs().await);
        let kept = done.iter().filter(|it| it.kept.is_some()).count();
        let bytes = done.iter().map(|it| it.bytes).sum();
        let cleared = Cleared { at: now(), removed: done.len() - kept, kept, bytes };
        let _ = self.inbox.send(Message::Cleared(cleared)).await;
    }

    async fn tell_tidied(&self, path: &Path, result: Result<u64, Failure>, done: &mut Vec<Tidied>) {
        let (bytes, kept) = match result {
            Ok(bytes) => (bytes, None),
            Err(failure) => {
                log::info!("a folder stays: {failure}");
                (0, Some(failure))
            }
        };
        let tidied = Tidied { at: now(), path: path.to_string_lossy().into_owned(), bytes, kept };
        done.push(tidied.clone());
        let _ = self.inbox.send(Message::Tidied(tidied)).await;
    }

    async fn clean_logs(&self) -> Option<Tidied> {
        let trees = self.ask(|reply| Message::Trees { reply }).await.ok()?;
        let old = self.profile.log().with_extension("old.log");
        let about = std::fs::metadata(&old).ok()?;
        let age = about.modified().ok()?.elapsed().ok()?;
        if age < TIDY * trees.logs? {
            return None;
        }
        let mut done = Vec::new();
        let gone = std::fs::remove_file(&old).map(|()| about.len());
        self.tell_tidied(
            &old,
            gone.map_err(|error| Failure::new(FailureKind::Internal, error.to_string())),
            &mut done,
        )
        .await;
        done.pop()
    }

    /// Whether the rules say that a worktree goes, as far as only the repository or the forge can tell.
    async fn is_spent(&self, worktree: &Path, about: &Rest, threads: &[ThreadId]) -> bool {
        /// One that was just made has no commits either.
        const SETTLES: Time = 60 * 60 * 1000;
        if about.due {
            return true;
        }
        let rules = about.rules;
        if !rules.unchanged && !rules.merged || now().saturating_sub(about.used) < SETTLES {
            return false;
        }
        let Some(thread) = threads.first() else { return false };
        let Ok(place) = self.ask(|reply| Message::Place { thread: *thread, turn: None, reply }).await else {
            return false;
        };
        let Some(repository) = place.repository else { return false };
        let adds_nothing = crucible_git::adds_nothing(&repository, worktree, place.base.as_deref());
        let adds_nothing = adds_nothing.await.unwrap_or(false);
        if rules.unchanged && adds_nothing {
            return true;
        }
        let head = crucible_git::head(worktree).await.ok().flatten();
        rules.merged
            && match crate::forge::pull(worktree).await {
                // Commits that came after it are in no other place.
                crate::forge::Seen::Pull(pull) => {
                    pull.state == PullState::Merged && (adds_nothing || head.as_ref() == Some(&pull.head))
                }
                _ => false,
            }
    }

    /// Removes the worktrees that the user does not want to keep any longer, or only this one if it is one of them.
    async fn clean_worktrees(&self, only: Option<&Path>, done: &mut Vec<Tidied>) {
        let Ok(owners) = self.ask(|reply| Message::Owners { reply }).await else { return };
        let resting = owners.resting.iter().filter(|(it, about)| about.rules.is_on() && it.is_dir());
        for (worktree, about) in resting.filter(|it| only.is_none_or(|only| only == it.0)) {
            let threads = owners.threads(worktree);
            if self.is_spent(worktree, about, threads).await {
                let left = self.leave(worktree, threads, keeping(about.rules.keep)).await;
                self.tell_tidied(worktree, left, done).await;
            }
        }
    }

    /// Removes the worktree of a thread that the user deleted, unless something would be lost.
    async fn drop_worktree(&self, thread: ThreadId, worktree: Worktree, keep: Keep) {
        let dropped = async {
            let size = size_of(&worktree.folder).await?;
            let placing = self.ask(|reply| Message::Owners { reply }).await?.placing;
            let _held = placing.lock_owned().await;
            let owners = self.ask(|reply| Message::Owners { reply }).await?;
            if !owners.threads(&worktree.folder).is_empty() {
                return Err(Failure::from(Reason::Working));
            }
            if self.terminals.used(TerminalPlace::Thread { thread }) {
                return Err(Failure::from(Reason::Open));
            }
            let unsaved = worktree.remove(Lose::Unless(keeping(keep))).await;
            if unsaved.map_err(refused)?.is_empty() { Ok(size) } else { Err(Failure::from(Reason::Unsaved)) }
        };
        let dropped = dropped.await;
        self.tell_tidied(&worktree.folder, dropped, &mut Vec::new()).await;
    }

    async fn clean_builds(&self, done: &mut Vec<Tidied>) {
        let Ok(owners) = self.ask(|reply| Message::Owners { reply }).await else { return };
        for worktree in owners.unused.iter().filter(|it| it.is_dir()) {
            let folder = worktree.clone();
            let found = tokio::task::spawn_blocking(move || crucible_disk::build_folders(&folder)).await;
            for path in found.unwrap_or_default() {
                let cleaned = match self.clean(path.clone(), true).await {
                    Ok(Reply::Cleaned { bytes }) => Ok(bytes),
                    Ok(_) => continue,
                    Err(failure) => Err(failure),
                };
                self.tell_tidied(&path, cleaned, done).await;
            }
        }
    }

    /// Removes a worktree that nobody needs any more, unless something would be lost, and says how much it took.
    async fn leave(&self, folder: &Path, threads: &[ThreadId], keeping: Keeping) -> Result<u64, Failure> {
        let thread = *threads.first().ok_or(Failure::from(Reason::NoWorktree))?;
        let bytes = size_of(folder).await?;
        let (worktree, _held) = self.released(thread).await?;
        // Somebody may have come back to it while this waited.
        if !self.ask(|reply| Message::Owners { reply }).await?.resting.contains_key(folder) {
            return Err(Failure::from(Reason::Working));
        }
        if threads.iter().any(|it| self.terminals.used(TerminalPlace::Thread { thread: *it })) {
            return Err(Failure::from(Reason::Open));
        }
        let unsaved = worktree.remove(Lose::Unless(keeping)).await;
        if unsaved.map_err(refused)?.is_empty() { Ok(bytes) } else { Err(Failure::from(Reason::Unsaved)) }
    }

    pub async fn clean_storage(&self, path: PathBuf) -> Answered {
        self.clean(path, false).await
    }

    async fn clean(&self, path: PathBuf, on_its_own: bool) -> Answered {
        let owners = self.ask(|reply| Message::Owners { reply }).await?;
        // Until these are dropped, no turn begins in there.
        let _placing = owners.placing.clone().lock_owned().await;
        let mut held = Vec::new();
        let threads = owners.of(&path).map(|(_, it)| it.threads.clone()).unwrap_or_default();
        for keeping in threads.iter().filter_map(|it| owners.keeping.get(it)) {
            held.push(keeping.clone().lock_owned().await);
        }
        // One may have begun while this waited.
        let owners = self.ask(|reply| Message::Owners { reply }).await?;
        let cleaned = tokio::task::spawn_blocking(move || {
            let _held = held;
            owners.clean(&path, on_its_own)
        });
        let cleaned =
            cleaned.await.map_err(|error| Failure::new(FailureKind::Internal, error.to_string()))?;
        let bytes = cleaned.map_err(refused)?;
        log::info!("deleted a build folder of {} MB", bytes / 1_000_000);
        Ok(Reply::Cleaned { bytes })
    }

    /// Asks again while another worktree is made or removed, which is over in a moment.
    async fn ask_patiently<T>(
        &self,
        message: impl Fn(oneshot::Sender<Result<T, Failure>>) -> Message,
    ) -> Result<T, Failure> {
        const PACE: Duration = Duration::from_millis(100);
        let start = Instant::now();
        loop {
            match self.ask(&message).await {
                Err(it) if it.reason == Some(Reason::Placing) && start.elapsed() < PATIENCE => {
                    tokio::time::sleep(PACE).await;
                }
                answer => return answer,
            }
        }
    }

    /// The thread's own worktree at rest. Until the guards are dropped, messages for it wait.
    async fn released(&self, thread: ThreadId) -> Result<(Worktree, Guards), Failure> {
        let (worktree, held, keeping) =
            self.ask_patiently(|reply| Message::Release { thread, reply }).await?;
        let mut guards = vec![held];
        // The last turn may have ended just now.
        for it in keeping {
            guards.push(it.lock_owned().await);
        }
        Ok((worktree, guards))
    }

    pub async fn remove_leftover(&self, path: &Path, discard: bool) -> Answered {
        let placing = self.ask(|reply| Message::Owners { reply }).await?.placing;
        let placing = tokio::time::timeout(PATIENCE, placing.lock_owned()).await;
        let _placing = placing.map_err(|_| Failure::from(Reason::Placing))?;
        if !self.ask(|reply| Message::Owners { reply }).await?.is_left_over(path) {
            return Err(Failure::from(Reason::NoWorktree));
        }
        let removed = crucible_git::remove_leftover(path, discard).await;
        removed.map(|unsaved| Reply::RemovedWorktree { unsaved }).map_err(refused)
    }

    pub async fn worktree_setup(&self, project: ProjectId) -> Answered {
        let root = self.ask(|reply| Message::Root { project, reply }).await?;
        let setup = setup::read(&root).map_err(refused)?;
        let found = if setup.is_none() { setup::find(&root) } else { None };
        Ok(Reply::WorktreeSetup { setup, found })
    }

    /// What a command in the background wrote last. Nothing if it has no file or that is gone.
    pub async fn written(&self, thread: ThreadId, id: String) -> Answered {
        let Some(file) = self.ask(|reply| Message::WrittenTo { thread, id, reply }).await? else {
            return Ok(Reply::Written { text: String::new() });
        };
        let read = tokio::task::spawn_blocking(move || crate::written::end(&file).unwrap_or_default());
        Ok(Reply::Written { text: read.await.unwrap_or_default() })
    }

    pub async fn declared_actions(&self, project: ProjectId) -> Answered {
        let root = self.ask(|reply| Message::Root { project, reply }).await?;
        let read = crate::files::blocking(move || Ok(crate::declared::read(&root))).await?;
        Ok(Reply::DeclaredActions { invalid: read.is_err(), actions: read.unwrap_or_default() })
    }

    pub async fn save_worktree_setup(&self, project: ProjectId, setup: WorktreeSetup) -> Answered {
        let root = self.ask(|reply| Message::Root { project, reply }).await?;
        // Says no if the project is not trusted.
        self.run(CommandId::new(), Command::AgreeToSetup { project, setup: setup.clone() }).await?;
        setup::write(&root, &setup).map(|()| Reply::Done).map_err(refused)
    }

    pub async fn skills(&self, account: String, project: Option<ProjectId>) -> Answered {
        let root = match project {
            Some(project) => self.ask(|reply| Message::Root { project, reply }).await.ok(),
            None => None,
        };
        let provider = self.ask(|reply| Message::Providers { reply }).await?.get(&account).cloned();
        if let Some(provider) = provider {
            let look = tokio::task::spawn_blocking(move || provider.skills(root.as_deref()));
            let of = (account.clone(), project);
            let skills = look.await.unwrap_or_default();
            let _ = self.inbox.send(Message::SkillsInFolders { of, skills }).await;
        }
        self.ask(|reply| Message::Skills { of: (account, project), reply }).await
    }

    pub async fn switch_server(&self, account: String, name: String, on: bool) -> Answered {
        self.ask(|reply| Message::SwitchServer { account, name, on, reply }).await
    }

    pub async fn mcp_troubles(&self, bar: Option<(String, bool)>) -> Answered {
        self.ask(|reply| Message::McpTroubles { bar, reply }).await
    }

    pub async fn own_tools(&self, token: String) -> Answered {
        let thread = self.ask(|reply| Message::Holder { token, reply }).await?;
        let off = self.groups_off_for(thread).await?;
        let advised = self.may_advise(thread).await;
        let mut tools = crate::own::tools();
        if self.browsers.is_there() {
            tools.extend(crate::html::tools());
        }
        tools.retain(|it| !off.iter().any(|group| group == crate::own::group(&it.name)));
        tools.retain(|it| advised || it.name != crate::own::ADVISOR);
        if !off.iter().any(|it| it == "machines") {
            tools.extend(crate::machines::agents::tools(&self.machines.access()));
            if self.ask(|reply| Message::CameFrom { thread, reply }).await?.is_some() {
                tools.push(crate::machines::agents::back());
            }
        }
        let found =
            self.found.lock().map(|it| it.get(&thread).cloned().unwrap_or_default()).unwrap_or_default();
        tools.retain(|it| {
            !crate::own::RARE.contains(&crate::own::group(&it.name)) || found.contains(&it.name)
        });
        if let Some(team) = self.team(thread).await
            && let Some(start) = tools.iter_mut().find(|it| it.name == crate::own::TASK_START)
        {
            start.description.push_str(&crate::own::team_note(team));
        }
        Ok(Reply::OwnTools { tools })
    }

    /// One of Crucible's own tools, for the thread of the token and no other.
    /// The browsers of the projects, which the window and the agents share.
    pub fn browsers(&self) -> crate::browser::Browsers {
        self.browsers.clone()
    }

    /// The repositories that are being cloned, for the user and for agents.
    pub fn clones(&self) -> crate::clones::Clones {
        self.clones.clone()
    }

    /// The machines of the user, which the window and the agents share.
    pub fn machines(&self) -> crate::machines::Machines {
        self.machines.clone()
    }

    /// Asks the user whether the thread goes back to where it came from.
    async fn ask_to_go_back(
        &self,
        thread: ThreadId,
        arguments: &serde_json::Value,
    ) -> Result<String, Failure> {
        self.ask(|reply| Message::MayChange { thread, reply }).await?;
        let to = crate::machines::agents::wants_back(arguments)?;
        let Some(from) = self.ask(|reply| Message::CameFrom { thread, reply }).await? else {
            let said = "This thread did not come from another computer.";
            return Err(Failure::new(FailureKind::Conflict, said));
        };
        self.run(CommandId::new(), Command::Onward { thread, to: Some(to) }).await?;
        Ok(format!(
            "The user is asked whether this thread goes back to {from}. End your turn now, since it only goes then. If \
             they agree, the agent there gets what you wrote as first. If they write here instead, go on here."
        ))
    }

    /// Uses a tool for the machines. What ends something there waits for the user.
    async fn machine_tool(
        &self,
        thread: ThreadId,
        tool: &str,
        arguments: &serde_json::Value,
    ) -> Result<String, Failure> {
        use crate::machines::agents::{LIST, LOOK, READ, SHOT};
        if ![LIST, LOOK, READ, SHOT].contains(&tool) {
            self.ask(|reply| Message::MayChange { thread, reply }).await?;
        }
        if tool == crate::machines::agents::CONTINUE {
            let (to, name) = self.machines.onward(arguments)?;
            if self.ask(|reply| Message::ProjectOf { thread, reply }).await.is_err() {
                let said = "Only a thread in a project can go on somewhere else.";
                return Err(Failure::new(FailureKind::Conflict, said));
            }
            self.run(CommandId::new(), Command::Onward { thread, to: Some(to) }).await?;
            return Ok(format!(
                "The user is asked whether this thread goes on in {name}. End your turn now, since it only goes then. \
                 If they agree, the agent there gets what you wrote as first. If they write here instead, go on here."
            ));
        }
        if let Some(question) = self.machines.question(tool, arguments)? {
            let crate::machines::agents::Question { title, input } = question;
            self.confirmed(thread, tool, title, input).await?;
        }
        log::info!("thread {thread}: {tool} on {}", arguments["machine"].as_str().unwrap_or("all machines"));
        self.machines.tool(tool, arguments, &self.profile.data().join("browser-pictures")).await
    }

    /// Draws a page for the agent alone, or shows it in the conversation.
    async fn page_tool(
        &self,
        thread: ThreadId,
        tool: &str,
        arguments: &serde_json::Value,
    ) -> Result<String, Failure> {
        let place = self.place(thread, None).await?;
        let html = crate::html::given(arguments, &place.folder)?;
        if tool == crate::html::PREVIEW {
            let shots = self.profile.data().join("browser-pictures");
            return crate::html::preview(&self.browsers, &html, arguments, &shots).await;
        }
        let title = crate::html::title(arguments)?;
        let drawn = crate::html::measured(&self.browsers, &html).await?;
        let path = crate::html::save(&self.profile.attachments(), &html)?;
        let path = path.to_string_lossy().into_owned();
        let said = format!("The user sees \"{title}\" now, {} px high.", drawn.height);
        let page = HtmlPage { title, path, height: drawn.height };
        self.ask(|reply| Message::Show { thread, kind: ItemKind::Page(page), reply }).await?;
        Ok(said + &crate::html::complaints(&drawn))
    }

    /// Draws a page of a conversation for the window.
    pub async fn draw_page(
        &self,
        (path, width): (&str, u32),
        colors: &std::collections::BTreeMap<String, String>,
        dark: bool,
    ) -> Answered {
        crate::html::draw(&self.browsers, &self.profile.attachments(), (path, width), colors, dark).await
    }

    pub async fn draw_file(&self, path: &str, width: u32) -> Answered {
        crate::html::draw_file(&self.browsers, path, width).await
    }

    /// Does something with a virtual machine for an agent, once the user agreed to what takes something away.
    async fn control_vm(
        &self,
        thread: ThreadId,
        vm: &str,
        act: crucible_proto::VmAct,
    ) -> Result<(), Failure> {
        self.ask(|reply| Message::MayChange { thread, reply }).await?;
        if let Some((title, input)) = crate::own::vm_question(vm, &act) {
            self.confirmed(thread, crate::own::VM_CONTROL, title, input).await?;
        }
        crate::vm::act(vm, &act).await.map_err(|it| Failure::new(FailureKind::Conflict, it))
    }

    pub async fn use_tool(&self, token: String, name: String, arguments: serde_json::Value) -> Answered {
        let thread = self.ask(|reply| Message::Holder { token, reply }).await?;
        let group = crate::own::group(&name);
        if self.groups_off_for(thread).await?.iter().any(|it| it == group) {
            let text = format!("The user switched off the tools of the group \"{group}\".");
            return Ok(Reply::Used { text, failed: true });
        }
        let said = match name.as_str() {
            crate::own::FIND => {
                let query = arguments.get("query").and_then(serde_json::Value::as_str).unwrap_or_default();
                let off = self.groups_off_for(thread).await?;
                let all = crate::own::tools();
                let seldom = all.iter().filter(|it| {
                    let group = crate::own::group(&it.name);
                    crate::own::RARE.contains(&group) && !off.iter().any(|it| it == group)
                });
                let seldom: Vec<_> = seldom.cloned().collect();
                let hits = crate::own::find(&seldom, query);
                if hits.is_empty() {
                    let none = "No tool fits. Some groups may be off; the user switches them on in Crucible.";
                    Ok(none.to_owned())
                } else {
                    if let Ok(mut found) = self.found.lock() {
                        found.entry(thread).or_default().extend(hits.iter().map(|it| it.name.clone()));
                    }
                    let lines: Vec<String> =
                        hits.iter().map(|it| format!("- {}: {}", it.name, it.description)).collect();
                    Ok(format!("These are listed now:\n{}", lines.join("\n")))
                }
            }
            crate::own::MACHINE => match self.status().await? {
                Reply::Status(status) => Ok(format!(
                    "Crucible {} runs since {} (seconds since 1970). It knows {} threads, {} agents work now. \
                     Messages between agents are {}.",
                    status.version,
                    status.started / 1000,
                    status.threads,
                    status.active_turns,
                    if status.agents_paused { "paused" } else { "on" },
                )),
                _ => Err(Failure::new(FailureKind::Internal, "no status")),
            },
            crate::own::MODELS => Ok(crate::own::local(&crate::local::all().await)),
            crate::own::VMS => Ok(crate::own::vms(&crate::vm::all().await)),
            crate::own::STORAGE => match self.storage().await? {
                Reply::Storage(measured) => Ok(crate::own::storage(&measured, thread)),
                _ => Err(Reason::Unknown.into()),
            },
            crate::own::CLEAN_BUILD => {
                let path = arguments.get("path").and_then(serde_json::Value::as_str).unwrap_or_default();
                // Only from what was measured, and only where no other thread works.
                let Reply::Storage(measured) = self.last_storage().await? else {
                    return Err(Reason::Unknown.into());
                };
                match measured.folders.iter().find(|it| it.path == path) {
                    None => {
                        Err(Failure::new(FailureKind::Invalid, "storage_status did not list that folder"))
                    }
                    Some(it) if it.threads != [thread] => {
                        Err(Failure::new(FailureKind::NotAllowed, "other threads work in that folder too"))
                    }
                    Some(_) => match self.clean_storage(path.into()).await? {
                        Reply::Cleaned { bytes } => {
                            Ok(format!("Deleted, {} free again.", crate::own::bytes(bytes)))
                        }
                        _ => Err(Reason::Unknown.into()),
                    },
                }
            }
            crate::own::VM_CONTROL => {
                let text = |key: &str| arguments.get(key).and_then(serde_json::Value::as_str);
                let vm = text("vm").unwrap_or_default().trim();
                match crate::own::vm_act(text("act").unwrap_or_default(), text("snapshot")) {
                    None => Err(Failure::new(
                        FailureKind::Invalid,
                        "act is one of start, shut_down, reboot, power_off, snapshot and revert; the last two need \
                         a snapshot",
                    )),
                    Some(act) => self
                        .control_vm(thread, vm, act)
                        .await
                        .map(|()| format!("Done: {} {vm}.", text("act").unwrap_or_default())),
                }
            }
            crate::own::MODEL_LOAD | crate::own::MODEL_UNLOAD => {
                let model = arguments.get("model").and_then(serde_json::Value::as_str).unwrap_or_default();
                let act = if name == crate::own::MODEL_LOAD {
                    crucible_proto::ModelAct::Load
                } else {
                    crucible_proto::ModelAct::Unload
                };
                crate::local::act(model, act)
                    .await
                    .map(|()| {
                        format!(
                            "Done: {model} is {}.",
                            if name == crate::own::MODEL_LOAD { "loaded" } else { "unloaded" }
                        )
                    })
                    .map_err(|it| Failure::new(FailureKind::Conflict, it))
            }
            crate::own::LLAMA_START => {
                let number = |key: &str| arguments.get(key).and_then(serde_json::Value::as_u64);
                let start = crucible_proto::LlamaStart {
                    model: arguments
                        .get("model")
                        .and_then(serde_json::Value::as_str)
                        .unwrap_or_default()
                        .to_owned(),
                    context: number("context").map_or(8192, |it| it.min(u64::from(u32::MAX)) as u32),
                    gpu_layers: number("gpu_layers").map_or(999, |it| it.min(999) as u32),
                    port: 0,
                    free_gpu: true,
                    idle_minutes: Some(30),
                };
                let freed = crate::local::unload_all().await;
                match freed.and_then(|()| crate::llama::start(start)) {
                    Ok(()) => {
                        tokio::time::sleep(std::time::Duration::from_millis(500)).await;
                        let port = crate::llama::running().map(|it| it.start.port).unwrap_or_default();
                        Ok(format!(
                            "llama-server starts on http://127.0.0.1:{port}. It stops after 30 minutes without a request."
                        ))
                    }
                    Err(said) => Err(Failure::new(FailureKind::Conflict, said)),
                }
            }
            crate::own::LLAMA_STOP => crate::llama::stop()
                .await
                .map(|()| "llama-server stopped.".to_owned())
                .map_err(|it| Failure::new(FailureKind::Conflict, it)),
            crate::own::issues::LIST
            | crate::own::ISSUE
            | crate::own::PULLS
            | crate::own::PULL
            | crate::own::CHECK_LOG
            | crate::own::GUIDE
            | crate::own::GUIDES_WRITE
            | crate::own::PULL_LINK
            | crate::own::PULL_UNLINK
            | crate::own::ISSUE_LINK
            | crate::own::ISSUE_UNLINK => self.forge_tool(thread, &name, &arguments).await,
            crate::machines::agents::BACK => self.ask_to_go_back(thread, &arguments).await,
            name if crate::machines::agents::ALL.contains(&name) => {
                self.machine_tool(thread, name, &arguments).await
            }
            name if crate::own::issues::WRITES.contains(&name) || crate::own::pulls::ALL.contains(&name) => {
                self.forging(thread, name, &arguments).await
            }
            name if crate::own::projects::ALL.contains(&name) => {
                self.project_tool(thread, name, &arguments).await
            }
            name if crate::own::threads::ALL.contains(&name) => {
                self.thread_tool(thread, name, &arguments).await
            }
            crate::own::SECRET => self.secret_tool(thread, &arguments).await,
            name if crate::html::TOOLS.contains(&name) => self.page_tool(thread, name, &arguments).await,
            name if crate::browser::TOOLS.contains(&name) => {
                // A thread without a project has the browser of none.
                let project = self.ask(|reply| Message::ProjectOf { thread, reply }).await.ok();
                let place = self.browser_place(project, Some(thread), None).await;
                self.browsers.tool(place, name, &arguments).await
            }
            crate::own::RENAME => {
                let title = arguments.get("title").and_then(serde_json::Value::as_str).map(str::trim);
                let Some(title) = title.filter(|it| !it.is_empty()) else {
                    return Ok(Reply::Used { text: "Give the thread a title.".into(), failed: true });
                };
                let rename = Command::Rename { thread, title: title.to_owned() };
                self.run(CommandId::new(), rename)
                    .await
                    .map(|_| format!("The thread is called \"{title}\" now."))
            }
            crate::own::SEND => {
                let text = arguments
                    .get("text")
                    .and_then(serde_json::Value::as_str)
                    .map(str::trim)
                    .unwrap_or_default();
                match crate::own::named(&arguments) {
                    Ok(_) if text.is_empty() => {
                        Err(Failure::new(FailureKind::Invalid, "the message is empty"))
                    }
                    Ok(to) => {
                        let urgent =
                            arguments.get("urgent").and_then(serde_json::Value::as_bool) == Some(true);
                        let files = crate::own::pulls::names(&arguments, "files");
                        self.send_letter(thread, Letter { to, text: text.to_owned(), urgent, files }).await
                    }
                    Err(failure) => Err(failure),
                }
            }
            crate::own::ACCOUNTS => match self.ask(|reply| Message::AccountsFor { thread, reply }).await {
                Ok(Reply::Accounts { accounts }) => match arguments["account"].as_str() {
                    Some(id) => {
                        let found = accounts.iter().find(|it| it.id == id && crate::own::usable(it));
                        let none =
                            || Failure::new(FailureKind::Invalid, format!("there is no usable account {id}"));
                        found.map(crate::own::choices).ok_or_else(none)
                    }
                    None => Ok(crate::own::accounts(accounts.into_iter())),
                },
                Ok(_) => unreachable!(),
                Err(failure) => Err(failure),
            },
            crate::own::TASK_START => {
                let started = match crate::own::wish(&arguments) {
                    Ok(wish) => self.ask(|reply| Message::StartTask { from: thread, wish, reply }).await,
                    Err(failure) => Err(failure),
                };
                match started {
                    Ok((child, _)) if arguments["wait"] == true => {
                        self.wait_for(thread, vec![child], 10).await
                    }
                    started => started.map(|it| it.1),
                }
            }
            crate::own::TASK_STATUS => {
                self.ask(|reply| Message::Tasks { from: thread, report: None, cancel: None, reply }).await
            }
            crate::own::TASK_CANCEL => match crate::own::named(&arguments) {
                Ok(child) => {
                    self.ask(|reply| Message::Tasks {
                        from: thread,
                        report: None,
                        cancel: Some(child),
                        reply,
                    })
                    .await
                }
                Err(failure) => Err(failure),
            },
            crate::own::TASK_REPORT => {
                let result = arguments.get("result").and_then(serde_json::Value::as_str).map(str::trim);
                match result.filter(|it| !it.is_empty()) {
                    Some(result) => {
                        let report = Some(result.to_owned());
                        self.ask(|reply| Message::Tasks { from: thread, report, cancel: None, reply }).await
                    }
                    None => Err(Failure::new(FailureKind::Invalid, "the result is empty")),
                }
            }
            crate::own::ADVISOR if !self.may_advise(thread).await => {
                Err(Failure::new(FailureKind::NotAllowed, "the user did not give this thread an advisor"))
            }
            crate::own::ADVISOR => {
                let text = |key: &str| arguments.get(key).and_then(serde_json::Value::as_str).map(str::trim);
                match text("question").filter(|it| !it.is_empty()) {
                    Some(question) => {
                        let (question, account) = (question.to_owned(), text("account").map(str::to_owned));
                        match self
                            .ask(|reply| Message::Advise { from: thread, question, account, reply })
                            .await
                        {
                            Ok(waiting) => {
                                match tokio::time::timeout(std::time::Duration::from_secs(20 * 60), waiting)
                                    .await
                                {
                                    Ok(Ok(said)) => Ok(said),
                                    Ok(Err(_)) => {
                                        Err(Failure::new(FailureKind::Internal, "the advisor went away"))
                                    }
                                    Err(_) => Err(Failure::new(
                                        FailureKind::Conflict,
                                        "the advisor did not answer in 20 minutes",
                                    )),
                                }
                            }
                            Err(failure) => Err(failure),
                        }
                    }
                    None => Err(Failure::new(FailureKind::Invalid, "ask a question")),
                }
            }
            crate::own::reading::READ => match crate::own::named(&arguments) {
                Ok(to) => self.act(thread, Act::Read { to, view: View::of(&arguments) }).await,
                Err(failure) => Err(failure),
            },
            crate::own::reading::SIBLINGS => self.siblings(thread, &arguments).await,
            crate::own::reading::WAIT => match crate::own::reading::awaited(&arguments) {
                Ok((threads, minutes)) => self.wait_for(thread, threads, minutes).await,
                Err(failure) => Err(failure),
            },
            _ => self.ask(|reply| Message::Told { thread, tool: name, reply }).await,
        };
        Ok(match said {
            Ok(text) => Reply::Used { text, failed: false },
            Err(failure) => Reply::Used { text: failure.message, failed: true },
        })
    }

    /// What GitHub says of the project of the thread.
    async fn forge_tool(
        &self,
        thread: ThreadId,
        name: &str,
        arguments: &serde_json::Value,
    ) -> Result<String, Failure> {
        let project = self.ask(|reply| Message::ProjectOf { thread, reply }).await?;
        let root = self.ask(|reply| Message::Root { project, reply }).await?;
        let flag = |key: &str| arguments.get(key).and_then(serde_json::Value::as_bool) == Some(true);
        let text = |key: &str| arguments.get(key).and_then(serde_json::Value::as_str).map(str::trim);
        let number = || {
            arguments
                .get("number")
                .and_then(serde_json::Value::as_u64)
                .ok_or_else(|| Failure::new(FailureKind::Invalid, "give the number"))
        };
        match name {
            crate::own::issues::LIST => {
                let query = crate::own::issues::query(arguments)?;
                let most = crate::own::issues::limit(arguments);
                let (found, more) = crate::issues::list(&root, &query, Some(most)).await?;
                Ok(crate::own::issues(&found) + &crate::own::issues::more(found.len(), more))
            }
            crate::own::ISSUE => {
                let number = number()?;
                Ok(crate::own::issue(number, &crate::issues::detail(&root, number).await?))
            }
            crate::own::PULLS => {
                let mut which = if flag("ended") { PullQuery::ended() } else { PullQuery::open() };
                which.words = text("search").unwrap_or_default().to_owned();
                let most = crate::own::issues::limit(arguments);
                let (found, more) = crate::forge::pulls(&root, &which, Some(most)).await?;
                Ok(crate::own::pulls(&found) + &crate::own::issues::more(found.len(), more))
            }
            crate::own::CHECK_LOG => {
                let url = text("url").ok_or_else(|| Failure::new(FailureKind::Invalid, "give the url"))?;
                crate::forge::log(&root, url, Reader::Agent).await
            }
            crate::own::GUIDE => {
                let number = number()?;
                let pull = crate::forge::brief(&root, number).await?.pull.ok_or(Reason::Unknown)?;
                Ok(self.told_guide(&pull))
            }
            crate::own::GUIDES_WRITE => self.begin_guides(project, arguments).await,
            crate::own::PULL_LINK => {
                let number = number()?;
                let pull = crate::forge::brief(&root, number).await?.pull.ok_or(Reason::Unknown)?;
                let item = LinkedItem::Pull(pull);
                self.run(CommandId::new(), Command::Link { thread, project, item }).await?;
                Ok(format!("Pull request #{number} is linked to this thread."))
            }
            crate::own::ISSUE_LINK => {
                let number = number()?;
                let issue = crate::issues::detail(&root, number).await?.issue.ok_or(Reason::Unknown)?;
                let item = LinkedItem::Issue(issue);
                self.run(CommandId::new(), Command::Link { thread, project, item }).await?;
                Ok(format!("Issue #{number} is linked to this thread."))
            }
            crate::own::PULL_UNLINK | crate::own::ISSUE_UNLINK => {
                let link = LinkKey { project, issue: name == crate::own::ISSUE_UNLINK, number: number()? };
                self.run(CommandId::new(), Command::Unlink { thread, link }).await?;
                Ok(format!("Number {} is not linked to this thread.", link.number))
            }
            _ => {
                let number = number()?;
                Ok(crate::own::pull(number, &crate::forge::detail(&root, number).await?))
            }
        }
    }

    pub async fn skip_setup(&self, thread: ThreadId) -> Answered {
        let (worktree, _held) = self.released(thread).await?;
        setup::finish(&worktree.folder);
        Ok(Reply::Done)
    }

    pub async fn move_thread(&self, thread: ThreadId, branch: Option<String>, carry: bool) -> Answered {
        let depart = |reply| Message::Depart { thread, branch: branch.clone(), reply };
        let departure = self.ask_patiently(depart).await?;
        let Departure { from, root, tree, placing, keeping } = departure;
        // The last turn may have ended just now.
        let _held = (placing, keeping.lock_owned().await);
        let carry = carry && from.exists();
        let (workdir, branch) = match tree {
            Some(tree) => {
                let branch = tree.receive(carry.then_some(from.as_path())).await.map_err(refused)?;
                (tree.folder, Some(branch))
            }
            None => {
                if carry {
                    crucible_git::carry(&from, &root).await.map_err(refused)?;
                }
                (root, None)
            }
        };
        self.ask(|reply| Message::Arrive { thread, workdir, branch, reply }).await?;
        Ok(Reply::Done)
    }

    pub async fn move_thread_to(&self, thread: ThreadId, project: Option<ProjectId>) -> Answered {
        self.ask(|reply| Message::MoveTo { thread, project, reply }).await?;
        Ok(Reply::Done)
    }

    pub async fn move_project(&self, project: ProjectId, root: PathBuf) -> Answered {
        let was = self.ask(|reply| Message::Root { project, reply }).await?;
        if was.is_dir() {
            return Err(Failure::new(FailureKind::Conflict, "the folder of the project is still there"));
        }
        if !root.is_absolute() {
            return Err(Reason::NoWholePath.into());
        }
        if !root.is_dir() {
            return Err(Reason::NoFolder.into());
        }
        self.ask(|reply| Message::Rehome { project, root, reply }).await?;
        Ok(Reply::Done)
    }

    pub async fn switch_thread(&self, thread: ThreadId, branch: String, create: bool) -> Answered {
        let place = self.ask(|reply| Message::Place { thread, turn: None, reply }).await?;
        if !create {
            let root = place.repository.as_ref();
            let home = match root {
                Some(root) => crucible_git::branch(root).await.is_ok_and(|it| it.as_ref() == Some(&branch)),
                None => false,
            };
            let join = |reply| Message::Join { thread, branch: branch.clone(), home, reply };
            if self.ask(join).await? {
                return Ok(Reply::Done);
            }
        }
        let (place, _held) = self.held(thread).await?;
        let was = crucible_git::branch(&place.folder).await.map_err(refused)?;
        crucible_git::switch(&place.folder, &branch, create).await.map_err(refused)?;
        // One of a server has a name of its own here.
        let now = crucible_git::branch(&place.folder).await.map_err(refused)?;
        if let Some((was, branch)) = was.zip(now) {
            let _ = self.inbox.send(Message::Branched { thread, was, branch }).await;
        }
        Ok(Reply::Done)
    }

    pub async fn remove_worktree(&self, thread: ThreadId, discard: bool) -> Answered {
        let (worktree, _held) = self.released(thread).await?;
        if !worktree.folder.exists() {
            return Ok(Reply::RemovedWorktree { unsaved: Vec::new() });
        }
        let lose = if discard { Lose::Anything } else { Lose::Nothing };
        worktree.remove(lose).await.map(|unsaved| Reply::RemovedWorktree { unsaved }).map_err(refused)
    }

    pub async fn status(&self) -> Answered {
        self.ask(|reply| Message::Status { reply }).await
    }

    pub async fn tool_groups(&self, switch: Option<(String, bool)>) -> Answered {
        self.ask(|reply| Message::ToolGroups { switch, reply }).await
    }

    pub async fn revoke_tools(&self, leaves: Vec<ToolLeave>) -> Answered {
        self.ask(|reply| Message::RevokeTools { leaves, reply }).await
    }

    /// Whose browser `thread` of `project` uses. A thread another agent started gets one of its own, without the
    /// user's logins, unless the user shares them. `profile` is `None` for the one agents use.
    pub async fn browser_place(
        &self,
        project: Option<ProjectId>,
        thread: Option<ThreadId>,
        profile: Option<Cookies>,
    ) -> crate::browser::Place {
        let profile = match profile {
            Some(profile) => profile,
            None => self.ask(|reply| Message::UsualProfile { reply }).await.unwrap_or_default(),
        };
        let Some(thread) = thread else { return crate::browser::Place::Project(project).with(profile) };
        let given = self.ask(|reply| Message::GivenBy { thread, reply }).await.ok().flatten().is_some();
        let shared = self.groups_off().await.is_ok_and(|off| !off.iter().any(|it| it == crate::own::LOGINS));
        crate::browser::Place::of(project, thread, given, shared).with(profile)
    }

    /// The groups that are off, unless a project says something else.
    async fn groups_off(&self) -> Result<Vec<String>, Failure> {
        match self.tool_groups(None).await? {
            Reply::ToolGroups { off, .. } => Ok(off),
            _ => Ok(Vec::new()),
        }
    }

    async fn groups_off_for(&self, thread: ThreadId) -> Result<Vec<String>, Failure> {
        match self.ask(|reply| Message::GroupsOff { thread, reply }).await? {
            Reply::ToolGroups { off, .. } => Ok(off),
            _ => Ok(Vec::new()),
        }
    }

    pub async fn model_classes(
        &self,
        set: Option<(String, String, Option<crucible_proto::ModelClass>)>,
    ) -> Answered {
        self.ask(|reply| Message::ModelClasses { set, reply }).await
    }

    pub async fn mcp_setups(&self, change: Option<McpChange>) -> Answered {
        self.ask(|reply| Message::McpSetups { change, reply }).await
    }

    /// How the user stands with those over HTTP that agents get.
    pub async fn mcp_states(&self, fresh: bool) -> Answered {
        let servers = self.ask(|reply| Message::McpServers { reply }).await?;
        if fresh {
            self.signing.look_again();
        }
        let mut looks = JoinSet::new();
        for (at, server) in servers.into_iter().enumerate().filter(|it| !it.1.off) {
            let signing = self.signing.clone();
            looks.spawn(async move {
                let sign = signing.state(&server).await?;
                Some((at, McpState { name: server.name, project: server.project, sign }))
            });
        }
        let mut states: Vec<_> = looks.join_all().await.into_iter().flatten().collect();
        states.sort_by_key(|it| it.0);
        Ok(Reply::McpStates { states: states.into_iter().map(|it| it.1).collect() })
    }

    async fn mcp_server(&self, name: &str, project: Option<ProjectId>) -> Result<McpSetup, Failure> {
        let servers = self.ask(|reply| Message::McpServers { reply }).await?;
        let found = servers.into_iter().find(|it| it.name == name && it.project == project);
        found.ok_or_else(|| Reason::McpNoSignIn.into())
    }

    pub async fn mcp_sign_in(&self, name: &str, project: Option<ProjectId>) -> Answered {
        let server = self.mcp_server(name, project).await?;
        Ok(Reply::McpPage { url: self.signing.start(&server).await? })
    }

    pub async fn mcp_signed_in(&self, name: &str, project: Option<ProjectId>, address: &str) -> Answered {
        let server = self.mcp_server(name, project).await?;
        self.signing.finish(&server, address).await?;
        self.mcp_states(false).await
    }

    pub async fn mcp_sign_out(&self, name: &str, project: Option<ProjectId>) -> Answered {
        self.signing.forget(&self.mcp_server(name, project).await?)?;
        self.mcp_states(false).await
    }

    /// What the agents have in their own settings.
    pub async fn mcp_found(&self) -> Answered {
        let homes = self.ask(|reply| Message::McpHomes { reply }).await?;
        let found = tokio::task::spawn_blocking(move || crate::setups::found::found(&homes)).await;
        let servers = found.map_err(|error| Failure::new(FailureKind::Internal, error.to_string()))?;
        Ok(Reply::McpFound { servers })
    }

    pub async fn services(&self, change: Option<crate::services::Change>) -> Answered {
        self.ask(|reply| Message::Services { change, reply }).await
    }

    /// The servers repositories can be on, and who is signed in there.
    pub async fn hosts(&self) -> Answered {
        let Reply::Services { services } = self.services(None).await? else {
            return Err(Reason::Unknown.into());
        };
        let (git, hosts) = crate::hosts::all(services).await;
        Ok(Reply::Hosts { git, hosts })
    }

    /// Keeps the token unless the service refuses it.
    pub async fn sign_in_to(&self, key: crucible_proto::HostKey) -> Answered {
        let key = crate::services::opened(key, &self.secrets).await?;
        let name = crate::hosts::owner(&key).await?;
        self.services(Some(crate::services::Change::Keep(key, name))).await
    }

    pub async fn team_templates(&self, change: Option<TemplateChange>) -> Answered {
        self.ask(|reply| Message::TeamTemplates { change, reply }).await
    }

    pub async fn account_tasks(&self, set: Option<(String, Option<u32>)>) -> Answered {
        self.ask(|reply| Message::AccountTasks { set, reply }).await
    }

    pub async fn tasks_at_once(&self, most: u32) -> Answered {
        self.ask(|reply| Message::TasksAtOnce { most, reply }).await
    }

    pub async fn task_links(&self) -> Answered {
        self.ask(|reply| Message::TaskLinks { reply }).await
    }

    pub async fn advised(&self, thread: ThreadId, on: bool) -> Answered {
        self.ask(|reply| Message::Advised { thread, on, reply }).await
    }

    async fn may_advise(&self, thread: ThreadId) -> bool {
        let (advised, team) =
            self.ask(|reply| Message::MayAdvise { thread, reply }).await.unwrap_or((false, None));
        advised || team.is_some()
    }

    /// The team the thread leads, if it leads one.
    async fn team(&self, thread: ThreadId) -> Option<crucible_proto::Team> {
        self.ask(|reply| Message::MayAdvise { thread, reply }).await.ok().and_then(|(_, team)| team)
    }

    pub async fn set_team(
        &self,
        thread: ThreadId,
        team: Option<crucible_proto::Team>,
        template: Option<String>,
    ) -> Answered {
        self.ask(|reply| Message::Team { thread, team, template, reply }).await
    }

    pub async fn pause_agents(&self, paused: bool) -> Answered {
        self.ask(|reply| Message::PauseAgents { paused, reply }).await
    }

    /// Whether requests are no longer answered.
    pub fn has_stopped(&self) -> bool {
        self.inbox.is_closed()
    }

    pub async fn shut_down(&self) {
        let _ = self.inbox.send(Message::ShutDown).await;
    }
}

struct Open {
    instance: u64,
    spec: SessionSpec,
    session: Box<dyn Session>,
    /// When it last did or was told something.
    used: Instant,
}

struct Worker {
    browsers: crate::browser::Browsers,
    machines: crate::machines::Machines,
    /// Who waits for the user's answer to one of Crucible's own questions, by the name of the request.
    confirming: HashMap<String, oneshot::Sender<Answer>>,
    store: Store,
    state: State,
    providers: Providers,
    /// Those that were added in Crucible.
    logins: Logins,
    tuning: Tuning,
    secrets: crate::secrets::Secrets,
    signing: crate::signing::SignIns,
    registry: Arc<crate::registry::Registry>,
    /// Those whose program is being replaced.
    held: HashSet<String>,
    sessions: HashMap<ThreadId, Open>,
    instances: u64,
    live: broadcast::Sender<(u64, Event)>,
    inbox: mpsc::Sender<Message>,
    started: Time,
    /// The folder for the threads' own worktrees.
    worktrees: PathBuf,
    /// The one for threads without a project.
    folders: PathBuf,
    attachments: Attachments,
    terminals: Terminals,
    profile: Profile,
    elsewhere: elsewhere::Shared,
    /// Held while a worktree is made or removed. Messages for one wait and then find a finished folder.
    placing: Arc<Mutex<()>>,
    /// Turns whose folder is made ready. Their agent has not heard of them yet.
    preparing: HashMap<ThreadId, (TurnId, Arc<Notify>)>,
    /// Held while a thread's checkpoint is made, so that its next turn changes nothing before that.
    keeping: HashMap<ThreadId, Arc<Mutex<()>>>,
    /// What still keeps the end of a turn, to give that up once the next one has waited for long.
    late: HashMap<ThreadId, std::sync::Weak<keeping::Late>>,
    /// What agents can do, by account and project. Only as long as the daemon runs, sessions say it again.
    skills: HashMap<(String, Option<ProjectId>), Vec<Skill>>,
    /// Those that were found without a session, until one says more.
    skills_in_folders: HashMap<(String, Option<ProjectId>), Vec<Skill>>,
    servers: HashMap<(String, Option<ProjectId>), troubles::Heard>,
    wanted: wanted::Told,
    plugins: HashMap<(String, Option<ProjectId>), Vec<crucible_proto::Plugin>>,
    /// The MCP servers the user switched off, by account. Kept in a file of the profile.
    off: crate::servers::Off,
    /// The program for Crucible's own tools, and the token of each thread that got them.
    own_tools: Option<PathBuf>,
    tokens: HashMap<ThreadId, String>,
    /// How often the messages that reached each thread were passed on from agent to agent.
    hops: HashMap<ThreadId, u8>,
    /// The advisor of each thread that asked one, and how often it asked since the user wrote.
    advisors: HashMap<ThreadId, (ThreadId, u8)>,
    /// Who waits for the answer of an advisor.
    advice: HashMap<ThreadId, oneshot::Sender<String>>,
    /// What waits for the end of the turn that runs in a thread.
    afterwards: HashMap<ThreadId, Afterwards>,
    /// Whether messages between agents wait.
    quiet: crate::quiet::Quiet,
    /// The groups of own tools that are off.
    groups: crate::groups::Groups,
    leaves: crate::leaves::Leaves,
    tasks: crate::tasks::Tasks,
    classes: crate::classes::Classes,
    choices: crate::writing::Choices,
    generators: crate::generators::Generators,
    setups: crate::setups::Setups,
    services: crate::services::Services,
    templates: crate::templates::Templates,
    found: Found,
    clones: crate::clones::Clones,
    ways: underway::Ways,
    guides: Arc<guides::Guides>,
    queues: Arc<crate::queue::Queues>,
    quotas: crate::quotas::Shared,
    listed: Arc<crate::listed::Listed>,
    /// When old checkpoints were looked for.
    tidied: Option<Instant>,
    /// When the forge was last asked about the pull request of a resting thread.
    pulls: HashMap<ThreadId, Instant>,
    /// Whether it had an open one then.
    open_pulls: HashMap<ThreadId, bool>,
    /// When the forge was last asked about a watched pull request.
    watched: crate::watch::Rounds,
    /// When the server of a project that keeps up with it was last asked.
    news: HashMap<ProjectId, Instant>,
    /// What the build folders took last.
    measured: Measured,
    /// A turn ended after that was measured.
    worked: bool,
    carry: Carry,
    leftovers: Leftovers,
    awake: Awake,
}

/// Says of each account whose login another one before it has too. The agent's own login comes before added ones.
fn same_logins(accounts: &mut [Account]) {
    for at in 0..accounts.len() {
        let one = &accounts[at];
        let same = accounts.iter().enumerate().find(|(other, it)| {
            let before = (it.own, *other) < (one.own, at);
            before && one.who.is_some() && it.who == one.who && it.provider == one.provider
        });
        accounts[at].same_as = same.map(|it| it.1.id.clone());
    }
}

/// Whether a pull request ended after the user last brought its thread back. Once they did, a time is needed.
fn ended_since(ended: Option<Time>, revived: Option<Time>) -> bool {
    match (revived, ended) {
        (None, _) => true,
        (Some(revived), Some(ended)) => ended > revived,
        (Some(_), None) => false,
    }
}

pub fn now() -> Time {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |time| time.as_millis() as Time)
}

fn internal(error: &StoreError) -> Failure {
    log::error!("store: {error}");
    let kind = if matches!(error, StoreError::DifferentCommand) {
        FailureKind::Conflict
    } else {
        FailureKind::Internal
    };
    Failure::new(kind, error.to_string())
}

/// Recovers what the last daemon left behind and starts the engine. The receiver resolves when it stopped.
pub fn start(
    (store, state): (Store, State),
    mut providers: Providers,
    profile: &Profile,
    attachments: Attachments,
    terminals: Terminals,
    own_tools: Option<PathBuf>,
) -> Result<(Engine, oneshot::Receiver<()>)> {
    let (sender, mut receiver) = mpsc::channel(1024);
    let (live, _) = broadcast::channel(LIVE_EVENTS);
    let logins = Logins::open(profile, &mut providers)?;
    let recalled = crate::recalled::Recalled::open(profile, &providers);
    let secrets = crate::secrets::Secrets::open(profile);
    let key_files = crate::secrets::files::KeyFiles::new(profile);
    let signing = crate::signing::SignIns::open(profile);
    let registry = Arc::new(crate::registry::Registry::new(profile));
    let tuning = Tuning::open(profile, &providers, &secrets)?;
    let elsewhere = Arc::new(std::sync::Mutex::new(elsewhere::Reading::open(profile, now())?));
    let browsers = crate::browser::Browsers::new(
        profile.data().join("browser"),
        profile.data().join("browser-pictures"),
    );
    crate::hosts::choose(&state.repos.hosts);
    browsers.keep_shots(state.trees.shots);
    browsers.film_as(state.defaults.videos);
    browsers.keep_tidy();
    let machines = crate::machines::Machines::open(profile, secrets.clone());
    let found = Found::default();
    let clones = crate::clones::Clones::default();
    let ways = underway::Ways::default();
    let guides = Arc::new(guides::Guides::open(profile));
    let quotas = Arc::new(crate::quotas::Quotas::open(profile, &secrets));
    let listed = Arc::new(crate::listed::Listed::new(profile));
    let queues = Arc::new(crate::queue::Queues::open(profile));
    let mut worker = Worker {
        found: found.clone(),
        clones: clones.clone(),
        guides: guides.clone(),
        queues: queues.clone(),
        ways: ways.clone(),
        quotas: quotas.clone(),
        listed: listed.clone(),
        browsers: browsers.clone(),
        machines: machines.clone(),
        confirming: HashMap::new(),
        store,
        state,
        providers,
        logins,
        tuning,
        held: HashSet::new(),
        sessions: HashMap::new(),
        instances: 0,
        live,
        inbox: sender.clone(),
        started: now(),
        worktrees: profile.worktrees(),
        folders: profile.folders(),
        attachments,
        terminals: terminals.clone(),
        profile: profile.clone(),
        elsewhere: elsewhere.clone(),
        placing: Arc::default(),
        preparing: HashMap::new(),
        keeping: HashMap::new(),
        late: HashMap::new(),
        skills: HashMap::new(),
        skills_in_folders: HashMap::new(),
        servers: HashMap::new(),
        wanted: Default::default(),
        plugins: HashMap::new(),
        off: crate::servers::Off::open(profile),
        own_tools,
        tokens: HashMap::new(),
        hops: HashMap::new(),
        advisors: HashMap::new(),
        advice: HashMap::new(),
        afterwards: HashMap::new(),
        quiet: crate::quiet::Quiet::open(profile),
        groups: crate::groups::Groups::open(profile),
        leaves: crate::leaves::Leaves::open(profile),
        tasks: crate::tasks::Tasks::open(profile),
        classes: crate::classes::Classes::open(profile),
        choices: crate::writing::Choices::open(profile),
        generators: crate::generators::Generators::open(profile, &secrets),
        secrets: secrets.clone(),
        signing: signing.clone(),
        registry: registry.clone(),
        setups: crate::setups::Setups::open(profile),
        services: crate::services::Services::open(profile, &secrets),
        templates: crate::templates::Templates::open(profile),
        tidied: None,
        pulls: HashMap::new(),
        open_pulls: HashMap::new(),
        watched: crate::watch::Rounds::default(),
        news: HashMap::new(),
        measured: Measured::default(),
        worked: false,
        carry: Carry::open(profile),
        leftovers: Leftovers::end(profile),
        awake: Awake::new(),
    };
    let unclear = worker.store.take_unclear()?;
    if !unclear.is_empty() {
        log::warn!("{} effects of the last run were not confirmed and are not repeated", unclear.len());
    }
    let cut = worker.state.cut_short();
    worker.signing.renew(worker.setups.all());
    worker.step(None, Input::Recover).map_err(anyhow::Error::from).context("could not recover")?;
    let cut = worker.carry.take(cut, now());
    let rounds = sender.clone();
    tokio::spawn(async move {
        loop {
            tokio::time::sleep(ROUND).await;
            if rounds.send(Message::Round).await.is_err() {
                return;
            }
        }
    });
    let (done, stopped) = oneshot::channel();
    tokio::spawn(async move {
        worker.go_on(&cut);
        while let Some(message) = receiver.recv().await {
            if matches!(message, Message::ShutDown) {
                break;
            }
            worker.handle(message);
            worker.stay_awake();
        }
        let cut = worker.state.cut_short();
        worker.carry.keep(cut);
        worker.sessions.values_mut().for_each(|open| open.session.kill());
        // Turns that were running are shown as interrupted, also if nobody starts the daemon again.
        let _ = worker.step(None, Input::Recover);
        drop(worker);
        let _ = done.send(());
    });
    let engine = Engine {
        inbox: sender,
        terminals,
        profile: profile.clone(),
        elsewhere,
        browsers,
        machines,
        found,
        clones,
        ways,
        guides,
        secrets,
        key_files: key_files.clone(),
        signing,
        within: None,
        registry,
        quotas,
        listed,
        queues: queues.clone(),
    };
    tokio::spawn(queues.go_on(engine.clone()));
    engine.look_after_secrets();
    tokio::spawn(recalled.keep(engine.clone()));
    tokio::spawn(key_files.look_after());
    Ok((engine, stopped))
}

impl Worker {
    fn handle(&mut self, message: Message) {
        match message {
            Message::Run { id, command, reply } => {
                // The user wrote, so agents may pass messages on again.
                if let Command::Send { thread, .. } = &command {
                    self.hops.remove(thread);
                    if let Some((_, asked)) = self.advisors.get_mut(thread) {
                        *asked = 0;
                    }
                }
                // Stopping a thread stops the tasks it gave.
                if let Command::Stop { thread } = &command {
                    for child in self.tasks.descendants(*thread) {
                        let _ = self.run(CommandId::new(), Command::Stop { thread: child });
                    }
                }
                let resumes = matches!(command, Command::Resume { .. });
                let first = match &command {
                    Command::Send { thread, text, attachments, .. }
                        if self.state.threads.get(thread).is_some_and(|it| it.title.is_empty()) =>
                    {
                        Some((*thread, text.clone(), attachments.clone()))
                    }
                    _ => None,
                };
                let done = self.run(id, command);
                if let (Ok(_), Some((thread, text, attachments))) = (&done, first) {
                    self.begin_title(thread, &text, attachments);
                }
                let _ = reply.send(done);
                if resumes {
                    self.after_limits();
                }
            }
            Message::Subscribe { after, reply } => {
                let _ = reply.send(self.subscribe(after));
            }
            Message::Conversation { thread, reply } => {
                let found = if self.state.threads.contains_key(&thread) {
                    self.store.conversation(thread).map(Reply::Conversation).map_err(|error| internal(&error))
                } else {
                    Err(Failure::from(Reason::NoThread))
                };
                let _ = reply.send(found);
            }
            Message::Part { thread, before, short, reply } => {
                let found = match self.state.threads.contains_key(&thread) {
                    true => self.store.part(thread, before, short).map_err(|error| internal(&error)),
                    false => Err(Reason::NoThread.into()),
                };
                let _ = reply.send(found.map(Reply::Conversation));
            }
            Message::Output { thread, item, reply } => {
                let found = self.store.item(thread, item).map_err(|error| internal(&error));
                let _ = reply.send(found.and_then(|it| match it.map(|it| it.kind) {
                    Some(ItemKind::Tool(tool)) => Ok(Reply::Output { output: tool.output }),
                    _ => Err(Failure::new(FailureKind::NotFound, "this is not in the conversation")),
                }));
            }
            Message::Accounts { reply } => {
                let _ = reply.send(Ok(self.accounts()));
            }
            Message::Providers { reply } => {
                let _ = reply.send(Ok(self.providers.clone()));
            }
            Message::AcpAdded { reply } => {
                let _ = reply.send(Ok(self.logins.agents()));
            }
            Message::AddAccount { new, setup, reply } => {
                let _ = reply.send(self.add_account(new, setup));
            }
            Message::RenameAccount { account, name, reply } => {
                let renamed = self.rename_account(&account, name.trim());
                let _ = reply.send(renamed.map(|()| self.accounts()));
            }
            Message::SetUpAccount { account, setup, reply } => {
                let _ = reply.send(self.set_up_account(&account, setup));
            }
            Message::WantedSecrets { reply } => {
                let mut wanted = self.tuning.wanted();
                wanted.extend(self.services.wanted().cloned());
                let _ = reply.send(Ok(wanted));
            }
            Message::SecretsRead { reply } => {
                let _ = reply.send(Ok(self.secrets_read()));
            }
            Message::ForgetSecrets { store, reply } => {
                let _ = reply.send(self.forget_secrets(&store));
            }
            Message::AccountsFor { thread, reply } => {
                let project = self.state.threads.get(&thread).and_then(|it| it.project);
                let _ = reply.send(Ok(Reply::Accounts { accounts: self.accounts_in(project) }));
            }
            Message::Rests { reply } => {
                let _ = reply.send(Ok(!self.state.threads.keys().any(|it| self.works(it))));
            }
            Message::Prices { set, reply } => {
                let done = set.map_or(Ok(()), |it| self.tuning.set_prices(it));
                let _ = reply.send(done.map(|()| Reply::Prices(self.tuning.prices())));
            }
            Message::Upkeep { set, reply } => {
                let done = set.map_or(Ok(()), |it| self.tuning.set_upkeep(it));
                let (upkeep, checked) = (self.tuning.upkeep(), self.tuning.checked);
                let _ = reply.send(done.map(|()| Reply::Upkeep { upkeep, checked }));
            }
            Message::Chores { reply } => {
                let _ = reply.send(Ok(self.state.terms.chores));
            }
            Message::Looking { due, reply } => {
                let mut providers = Providers::new();
                if !due || self.tuning.due() {
                    self.tuning.begin();
                    let on = self.providers.iter().filter(|it| !self.tuning.unused(it.0));
                    providers.extend(on.map(|(id, it)| (id.clone(), it.clone())));
                }
                let _ = reply.send(Ok(providers));
            }
            Message::Looked { reply } => {
                self.tuning.checked = Some(now());
                let _ = reply.send(Ok(self.accounts()));
            }
            Message::RemoveAccount { account, reply } => {
                let _ = reply.send(self.remove_account(&account));
            }
            Message::SignOut { account, reply } => {
                let _ = reply.send(self.sign_out(&account));
            }
            Message::Hold { provider, held, reply } => {
                let _ = reply.send(self.hold(provider, held));
            }
            Message::Release { thread, reply } => {
                let _ = reply.send(self.release(thread));
            }
            Message::Place { thread, turn, reply } => {
                if let Err(error) = self.look_at_project(thread) {
                    let _ = reply.send(Err(error));
                    return;
                }
                let turn = turn.map(|id| AskedTurn {
                    start: checkpoint(thread, id, "start"),
                    end: checkpoint(thread, id, "end"),
                    running: self.state.active_turn(thread).is_some_and(|it| it.id == id),
                });
                let keeping = |folder: &str, engine: &mut Self| {
                    let users = engine.state.threads.values().filter(|it| it.workdir == folder);
                    users.map(|it| engine.keeping.entry(it.id).or_default().clone()).collect()
                };
                let found = self.state.threads.get(&thread).cloned().map(|it| Place {
                    tracked: it
                        .project
                        .and_then(|it| self.state.projects.get(&it))
                        .map(|it| it.tracked.clone())
                        .unwrap_or_default(),
                    turn,
                    busy: self.state.threads.values().any(|other| {
                        other.workdir == it.workdir && self.state.active_turn(other.id).is_some()
                    }),
                    trusted: it
                        .project
                        .is_none_or(|it| self.state.projects.get(&it).is_some_and(|it| it.trusted)),
                    keeping: keeping(&it.workdir, self),
                    folder: PathBuf::from(&it.workdir),
                    repository: self.worktree(thread).map(|it| it.repository),
                    base: it.base.clone(),
                });
                let missing = || Failure::from(Reason::NoThread);
                let _ = reply.send(found.ok_or_else(missing));
            }
            Message::Owners { reply } => {
                let (places, placing) = (self.places(), self.placing.clone());
                let keeping = |it| self.keeping.entry(it).or_default().clone();
                let mut owners = Owners::new(&self.state, places, placing, now(), keeping);
                owners.database = Some(self.profile.database());
                let _ = reply.send(Ok(owners));
            }
            Message::Action { place, name, reply } => {
                let project = match place {
                    TerminalPlace::Thread { thread } => {
                        self.state.threads.get(&thread).and_then(|it| it.project)
                    }
                    TerminalPlace::Project { project } => Some(project),
                    TerminalPlace::Machine => None,
                };
                let project = project.and_then(|it| self.state.projects.get(&it));
                let found = project
                    .and_then(|it| self.state.defaults.actions_of(it).iter().find(|it| it.name == name));
                let _ = reply.send(found.cloned().ok_or(Reason::NoAction.into()));
            }
            Message::Last { thread, reply } => {
                let _ = reply.send(self.last(thread));
            }
            Message::Trees { reply } => {
                let _ = reply.send(Ok(self.state.trees.clone()));
            }
            Message::Repos { reply } => {
                let _ = reply.send(Ok(self.state.repos.clone()));
            }
            Message::Checkout { project, reply } => {
                let found = self.state.projects.get(&project).map(|it| PathBuf::from(&it.root));
                let found = found.map(|root| {
                    // One may work further inside.
                    let there = |it: &&crucible_proto::Thread| Path::new(&it.workdir).starts_with(&root);
                    let users: Vec<_> = self.state.threads.values().filter(there).map(|it| it.id).collect();
                    let busy = users.iter().any(|it| self.state.active_turn(*it).is_some());
                    let keeping =
                        users.into_iter().map(|it| self.keeping.entry(it).or_default().clone()).collect();
                    Checkout { root, busy, keeping }
                });
                let _ = reply.send(found.ok_or_else(|| Reason::NoProject.into()));
            }
            Message::Roots { reply } => {
                let all = self.state.projects.values().map(|it| (it.id, PathBuf::from(&it.root)));
                let _ = reply.send(Ok(all.collect()));
            }
            Message::Project { project, reply } => {
                let _ =
                    reply.send(self.state.projects.get(&project).cloned().ok_or(Reason::NoProject.into()));
            }
            Message::Root { project, reply } => {
                let found = self.state.projects.get(&project).map(|it| PathBuf::from(&it.root));
                let missing = || Failure::from(Reason::NoProject);
                let _ = reply.send(found.ok_or_else(missing));
            }
            Message::Hand { input, reply } => {
                let out = match &input {
                    Input::HandOut { thread, .. } => Some(*thread),
                    _ => None,
                };
                let answer = self.step(None, input).map(|_| Reply::Done);
                if answer.is_ok()
                    && let Some(thread) = out
                {
                    // At rest it may still have a session, which must not do anything here any more.
                    self.close(thread);
                }
                let _ = reply.send(answer);
            }
            Message::Packing { thread, reply } => {
                let _ = reply.send(self.packing(thread));
            }
            Message::Unpacking { project, id, thread, reply } => {
                let found = self.state.projects.get(&project).map(|it| PathBuf::from(&it.root));
                let answer = found.ok_or(Failure::from(Reason::NoProject)).map(|root| handover::Unpacking {
                    known: self
                        .state
                        .threads
                        .values()
                        .find(|it| it.came.as_ref().is_some_and(|it| it.id == id))
                        .map(|it| it.id),
                    folder: self.tree_of(thread, &root),
                    root,
                    placing: self.placing.clone(),
                });
                let _ = reply.send(answer);
            }
            Message::Status { reply } => {
                let _ = reply.send(Ok(Reply::Status(self.status())));
            }
            Message::Provider { thread, event: ProviderEvent::Skills(skills), .. } => {
                if let Some(it) = self.state.threads.get(&thread) {
                    self.skills.insert((it.account.clone(), it.project), skills);
                }
            }
            Message::Provider { thread, event: ProviderEvent::Plugins(plugins), .. } => {
                if let Some(it) = self.state.threads.get(&thread) {
                    self.plugins.insert((it.account.clone(), it.project), plugins);
                }
            }
            Message::Provider { thread, event: ProviderEvent::Servers(servers), .. } => {
                let Some(it) = self.state.threads.get(&thread) else { return };
                let of = (it.account.clone(), it.project);
                if self.state.turns.get(&thread).is_some_and(|it| it.state.is_active()) {
                    let known = self.marked(&of, servers.clone());
                    self.wanted.news(thread, &known).into_iter().for_each(|it| self.report(thread, it));
                }
                self.servers.insert(of, troubles::Heard { thread, servers });
            }
            Message::Provider { thread, instance, event } => self.provider(thread, instance, event),
            Message::SkillsInFolders { of, skills } => {
                self.skills_in_folders.insert(of, skills);
            }
            Message::Skills { of, reply } => {
                let skills = self.off.mark_skills(&of.0, self.known_skills(&of).to_vec());
                let servers = self.servers.get(&of).map(|it| it.servers.clone()).unwrap_or_default();
                let servers = self.marked(&of, servers);
                let plugins =
                    self.off.mark_plugins(&of.0, self.plugins.get(&of).cloned().unwrap_or_default());
                let _ = reply.send(Ok(Reply::Skills { skills, servers, plugins }));
            }
            Message::SwitchServer { account, name, on, reply } => {
                let all: Vec<String> = self.providers.keys().cloned().collect();
                let _ = reply.send(self.off.switch(&account, &name, on, &all).map(|()| Reply::Done));
            }
            Message::McpTroubles { bar, reply } => {
                let _ = reply.send(match bar {
                    Some((name, barred)) => self.bar_server(&name, barred),
                    None => Ok(self.mcp_troubles()),
                });
            }
            Message::Show { thread, kind, reply } => {
                let works = self.state.turns.get(&thread).is_some_and(|it| it.state.is_active());
                if works {
                    self.report(thread, ProviderEvent::Item { id: ItemId::new(), kind });
                }
                let none = || Failure::new(FailureKind::Conflict, "this belongs to a running turn");
                let _ = reply.send(works.then_some(()).ok_or_else(none));
            }
            Message::Aim { from, to, reply } => {
                let _ = reply.send(self.aim(from, to));
            }
            Message::ChangeThread { thread, change: (change, arguments), reply } => {
                let _ = reply.send(self.change_thread(thread, change, &arguments));
            }
            Message::ChangeQueue { thread, what, reply } => {
                let _ = reply.send(self.change_queue(thread, what));
            }
            Message::Afterwards { thread, what, reply } => {
                let _ = reply.send(self.note_afterwards(thread, what));
            }
            Message::Projects { thread, reply } => {
                let _ = reply.send(Ok(crate::own::projects::list(&self.state, thread)));
            }
            Message::NameOf { project, reply } => {
                let _ = reply.send(self.name_of(project));
            }
            Message::ModeOf { thread, reply } => {
                let _ = reply.send(self.mode_of(thread));
            }
            Message::AfterTurn { thread, what } => self.after_turn(thread, what),
            Message::MayStart { from, wish, reply } => {
                let _ = reply.send(self.wished(from, &wish).map(drop));
            }
            Message::Act { thread, act, reply } => {
                let _ = reply.send(self.acted(thread, act));
            }
            Message::Peers { thread, reply } => {
                let _ = reply.send(Ok(self.peers(thread)));
            }
            Message::Standing { thread, threads, late, reply } => {
                let _ = reply.send(self.standing(thread, &threads, late));
            }
            Message::Wider { from, to, reply } => {
                let _ = reply.send(self.wider(from, to));
            }
            Message::MayChange { thread, reply } => {
                let _ = reply.send(self.only_reads(thread));
            }
            Message::Confirm { thread, kind, answer, reply } => {
                let _ = reply.send(self.confirm(thread, kind, answer));
            }
            Message::Wished { request, reply } => {
                let wish = self.state.requests.get(&request).and_then(|it| match &it.kind {
                    RequestKind::Secret(wish) => Some(wish.clone()),
                    _ => None,
                });
                let gone = || Failure::new(FailureKind::Conflict, "the agent no longer waits for this");
                let _ = reply.send(wish.ok_or_else(gone));
            }
            Message::Unconfirmed { thread, id } => {
                self.confirming.remove(&format!("{OWN_REQUEST}{id}"));
                self.report(thread, ProviderEvent::RequestClosed { id });
            }
            Message::Holder { token, reply } => {
                let holder = self.tokens.iter().find(|(_, it)| **it == token).map(|(thread, _)| *thread);
                let refused = || Failure::new(FailureKind::NotAllowed, "this token belongs to no thread");
                let _ = reply.send(holder.ok_or_else(refused));
            }
            Message::Relay { from, to, text, urgent, files, reply } => {
                let may = self.only_reads(from);
                let _ = reply.send(may.and_then(|()| self.relay((from, to), &text, urgent, files)));
            }
            Message::StartTask { from, wish, reply } => {
                let _ = reply.send(self.start_task(from, &wish));
            }
            Message::Advise { from, question, account, reply } => {
                let _ = reply.send(self.advise(from, &question, account.as_deref()));
            }
            Message::ToolGroups { switch, reply } => {
                let switched = switch.map_or(Ok(()), |(group, on)| self.groups.switch(&group, on));
                let _ = reply.send(switched.map(|()| self.tool_groups()));
            }
            Message::RevokeTools { leaves, reply } => {
                let _ = reply.send(self.leaves.revoke(&leaves).map(|()| self.tool_groups()));
            }
            Message::McpSetups { change, reply } => {
                let changed = change.as_ref().map(|it| match it {
                    McpChange::Set(server) => server.name.clone(),
                    McpChange::Remove(name, _) => name.clone(),
                });
                let done = match change {
                    Some(McpChange::Set(server)) => self.setups.set(*server),
                    Some(McpChange::Remove(name, project)) => self.setups.remove(&name, project),
                    None => Ok(()),
                };
                if let Some(name) = changed.filter(|_| done.is_ok()) {
                    self.forget_server(&name);
                    self.signing.keep_only(self.setups.all());
                }
                let servers = self.setups.told();
                let _ = reply.send(done.map(|()| Reply::McpSetups { servers }));
            }
            Message::McpServers { reply } => {
                let _ = reply.send(Ok(self.setups.all().to_vec()));
            }
            Message::McpHomes { reply } => {
                let _ = reply.send(Ok(crate::setups::found::Homes {
                    user: std::env::home_dir().unwrap_or_else(std::env::temp_dir),
                    claude: self.tuning.home("claude"),
                    codex: self.tuning.home("codex"),
                    variable: |it| std::env::var(it).ok(),
                }));
            }
            Message::Services { change, reply } => {
                let done = change.map_or(Ok(()), |it| self.services.change(it));
                let _ = reply.send(done.map(|()| Reply::Services { services: self.services.all() }));
            }
            Message::ModelClasses { set, reply } => {
                let Reply::Accounts { accounts } = self.accounts() else { unreachable!() };
                let done = match set {
                    Some((account, model, class)) => self.classes.set(&accounts, &account, &model, class),
                    None => Ok(()),
                };
                let classes = self.classes.of(&accounts);
                let _ = reply.send(done.map(|()| Reply::ModelClasses { classes }));
            }
            Message::Writing { set, reply } => {
                let _ = reply.send(self.writing(set));
            }
            Message::ChangeGenerators { change, reply } => {
                let done = self.generators.change(change);
                let _ = reply.send(done.and_then(|()| self.writing(None)));
            }
            Message::Generator { wanted, reply } => {
                let taken = |it: &str| {
                    self.providers.iter().any(|(id, known)| id == it || known.account().provider == it)
                };
                let _ = reply.send(match wanted {
                    Ok(wanted) => self.generators.complete(*wanted, taken),
                    Err(id) => self.generators.get(&id),
                });
            }
            Message::Guiding { project, reply } => {
                let _ = reply.send(self.guiding(project));
            }
            Message::Retitling { thread, reply } => {
                let _ = reply.send(self.retitling(thread));
            }
            Message::Describing { thread, reply } => {
                let _ = reply.send(self.describing(thread));
            }
            Message::Titled { thread, before, title } => self.titled(thread, &before, title),
            Message::AccountTasks { set, reply } => {
                let done = match set {
                    Some((account, most)) => self.tasks.set_account(&account, most.map(|it| it as usize)),
                    None => Ok(()),
                };
                let per_account =
                    self.tasks.per_account().iter().map(|(it, most)| (it.clone(), *most as u32));
                let _ = reply.send(done.map(|()| Reply::AccountTasks { limits: per_account.collect() }));
            }
            Message::TasksAtOnce { most, reply } => {
                let _ = reply.send(self.tasks.set_most(most as usize).map(|()| Reply::Done));
            }
            Message::TaskLinks { reply } => {
                let _ = reply.send(Ok(self.task_links()));
            }
            Message::Advised { thread, on, reply } => {
                let _ = reply.send(self.tasks.advise(thread, on).map(|()| self.task_links()));
            }
            Message::MayAdvise { thread, reply } => {
                let team = self.tasks.teams().get(&thread).copied();
                let _ = reply.send(Ok((self.tasks.advised().contains(&thread), team)));
            }
            Message::Team { thread, team, template, reply } => {
                let project = self.state.threads.get(&thread).and_then(|it| it.project);
                let team = match &template {
                    Some(name) => match self.templates.find(name, project) {
                        Some(it) => Ok(Some(it.base)),
                        None => {
                            Err(Failure::new(FailureKind::NotFound, format!("there is no template {name}")))
                        }
                    },
                    None => Ok(team),
                };
                let done = team
                    .and_then(|team| self.tasks.set_team(thread, team))
                    .and_then(|()| self.templates.choose(thread, template));
                let _ = reply.send(done.map(|()| self.task_links()));
            }
            Message::TeamTemplates { change, reply } => {
                let done = match change {
                    Some(TemplateChange::Set(template)) => self.templates.set(*template),
                    Some(TemplateChange::Remove(name, project)) => {
                        let threads = &self.state.threads;
                        self.templates.remove(&name, project, |it| threads.get(&it).and_then(|it| it.project))
                    }
                    None => Ok(()),
                };
                let templates = self.templates.all().to_vec();
                let _ = reply.send(done.map(|()| Reply::TeamTemplates { templates }));
            }
            Message::PauseAgents { paused, reply } => {
                let answer = self.quiet.pause(paused).map(|free| {
                    for held in free {
                        if let Err(failure) =
                            self.pass_on(held.to, held.text, held.files, crucible_proto::Delivery::Queue)
                        {
                            log::warn!(
                                "thread {}: a message from thread {} was lost: {failure}",
                                held.to,
                                held.from
                            );
                        }
                    }
                    Reply::Done
                });
                let _ = reply.send(answer);
            }
            Message::Tasks { from, report, cancel, reply } => {
                let answer = match (report, cancel) {
                    (Some(result), _) => match self.tasks.parent_of(from) {
                        Some(parent) => {
                            let said = format!("The result of the task:\n\n{result}");
                            self.relay((from, parent), &said, false, Vec::new())
                        }
                        None => Err(Failure::new(FailureKind::NotAllowed, "this thread was given no task")),
                    },
                    (None, Some(child)) if self.tasks.parent_of(child) == Some(from) => {
                        self.stop_with_tasks(child);
                        Ok("Stopped.".to_owned())
                    }
                    (None, Some(_)) => {
                        Err(Failure::new(FailureKind::NotAllowed, "this thread did not give that task"))
                    }
                    (None, None) => Ok(crate::own::tasks(&self.state, &self.tasks.children(from))),
                };
                let _ = reply.send(answer);
            }
            Message::GroupsOff { thread, reply } => {
                let off = self.groups_off(self.state.threads.get(&thread).and_then(|it| it.project));
                let _ = reply.send(Ok(Reply::ToolGroups { off, leaves: Vec::new() }));
            }
            Message::UsualProfile { reply } => {
                let _ = reply.send(Ok(self.state.defaults.usual_profile()));
            }
            Message::GivenBy { thread, reply } => {
                let _ = reply.send(Ok(self.tasks.parent_of(thread)));
            }
            Message::WrittenTo { thread, id, reply } => {
                let tasks = self.state.threads.get(&thread).map_or(&[][..], |it| &it.background);
                let task = tasks.iter().find(|it| it.id == id);
                let _ = reply.send(Ok(task.and_then(|it| it.file.as_ref()).map(PathBuf::from)));
            }
            Message::CameFrom { thread, reply } => {
                let came = self.state.threads.get(&thread).and_then(|it| it.came.as_ref());
                let _ = reply.send(Ok(came.filter(|it| it.open).map(|it| it.from.clone())));
            }
            Message::ProjectOf { thread, reply } => {
                let found = self.state.threads.get(&thread).ok_or(Failure::from(Reason::NoThread));
                let _ = reply.send(found.and_then(|it| {
                    it.project
                        .ok_or_else(|| Failure::new(FailureKind::Invalid, "this thread is in no project"))
                }));
            }
            Message::Told { thread, tool, reply } => {
                let _ = reply.send(crate::own::told(&self.state, thread, &tool));
            }
            Message::Measured(measured) => {
                let tidied = std::mem::take(&mut self.measured.tidied);
                self.measured = Measured { tidied, cleared: self.measured.cleared.take(), ..measured };
            }
            Message::Tidied(tidied) => remember(&mut self.measured.tidied, tidied),
            Message::Cleared(cleared) => self.measured.cleared = Some(Box::new(cleared)),
            Message::Tidying { reply } => {
                let _ = reply.send(Ok(Tidying::new(&self.state)));
            }
            Message::LastStorage { reply } => {
                let _ = reply.send(Ok(Reply::Storage(self.measured.clone())));
            }
            Message::RanOn { thread, branch } => {
                let _ = self.step(None, Input::RanOn { thread, branch });
            }
            Message::Restored { thread, reply } => {
                let _ = reply.send(self.restored(thread));
            }
            Message::Depart { thread, branch, reply } => {
                let _ = reply.send(self.depart(thread, branch));
            }
            Message::Arrive { thread, workdir, branch, reply } => {
                let workdir = workdir.to_string_lossy().into_owned();
                let project = self.state.threads.get(&thread).and_then(|it| it.project);
                let moved = self.step(None, Input::Moved { thread, project, workdir, branch });
                let _ = reply.send(moved.map(drop));
            }
            Message::Join { thread, branch, home, reply } => {
                let _ = reply.send(self.join(thread, &branch, home));
            }
            Message::MoveTo { thread, project, reply } => {
                let _ = reply.send(self.move_to(thread, project));
            }
            Message::Rehome { project, root, reply } => {
                let _ = reply.send(self.rehome(project, root));
            }
            Message::StopTimedOut { thread, turn } => {
                let _ = self.step(None, Input::StopTimedOut { thread, turn });
            }
            Message::Placed { thread, turn, text, attachments, kept, result } => {
                // The user may have stopped the turn meanwhile.
                if self.preparing.get(&thread).is_none_or(|it| it.0 != turn) {
                    return;
                }
                self.preparing.remove(&thread);
                match result {
                    Ok(()) => {
                        self.deliver(thread, &text, &attachments);
                        // Only now: whatever is said in a turn means that the agent knows what it had to be told.
                        if !kept {
                            let kind = ItemKind::Notice { text: crucible_proto::UNKEPT.into() };
                            self.report(thread, ProviderEvent::Item { id: ItemId::new(), kind });
                        }
                    }
                    Err(error) if error.is::<setup::Failed>() => {
                        let how = Ended::Failed(error.to_string());
                        self.report(thread, ProviderEvent::TurnEnded { how, usage: None });
                    }
                    Err(error) => self.check(thread, Err(error)),
                }
            }
            Message::Branched { thread, was, branch } => {
                let _ = self.step(None, Input::Branched { thread, was, branch });
            }
            Message::Preparing { thread, turn, event } => {
                if self.preparing.get(&thread).is_some_and(|it| it.0 == turn) {
                    self.report(thread, event);
                }
            }
            Message::PullEnded { thread, ended } => {
                self.settle_merged(thread, ended);
                let it = self.state.threads.get(&thread);
                let goes = it.filter(|it| self.state.trees.of(it.project).2.merged);
                if let Some(folder) = goes.map(|it| PathBuf::from(&it.workdir)) {
                    let engine = self.engine();
                    tokio::spawn(async move {
                        engine.clean_worktrees(Some(&folder), &mut Vec::new()).await;
                    });
                }
            }
            Message::PullSeen { thread, open } => drop(self.open_pulls.insert(thread, open)),
            Message::Watched { thread, looked } => {
                self.watched.saw(thread, looked.before);
                if let Some(found) = looked.found {
                    self.tell_watched(thread, found);
                }
            }
            Message::Resting { thread, serves } => self.end_resting(thread, serves),
            Message::Round => {
                self.signing.renew(self.setups.all());
                self.rest();
                if let Err(error) = self.store.shrink() {
                    log::warn!("the database does not get smaller: {error}");
                }
                self.end_stalled();
                let open = &self.sessions;
                self.leftovers.keep(|id, pid| open.get(&id).is_some_and(|it| it.session.pid() == Some(pid)));
                self.after_limits();
                self.compact();
                self.settle();
                self.watch_pulls();
                self.look_at_watched();
                self.keep_up();
                self.tidy();
                self.measure();
            }
            Message::ShutDown => {}
        }
    }

    /// The accounts as they are for what is done in `project`.
    fn accounts_in(&self, project: Option<ProjectId>) -> Vec<Account> {
        let Reply::Accounts { accounts } = self.accounts() else { return Vec::new() };
        accounts.into_iter().map(|it| it.within(project)).collect()
    }

    fn accounts(&self) -> Reply {
        let account = |it: &Arc<dyn Provider>| {
            let account = it.account();
            let leaves = || match account.email {
                Some(_) => it.sign_out().is_some(),
                None => it.keeper().is_some_and(|it| it.leaves()),
            };
            let signs_out = account.problem.is_none() && leaves();
            self.tuning.dress(Account { unchecked: catalog::unchecked(&account), signs_out, ..account })
        };
        let mut accounts: Vec<_> = self.providers.values().map(account).collect();
        // The first one is what a new window begins with.
        accounts.sort_by_key(|it| !it.common());
        same_logins(&mut accounts);
        Reply::Accounts { accounts }
    }

    fn rename_account(&mut self, account: &str, name: &str) -> Result<(), Failure> {
        let Reply::Accounts { accounts } = self.accounts() else { unreachable!() };
        let known = accounts.iter().find(|it| it.id == account).ok_or(Reason::NoAccount)?;
        if known.name == name {
            return Ok(());
        }
        if accounts.iter().any(|it| it.name == name) {
            return Err(crate::logins::taken());
        }
        if known.own {
            return self.logins.rename(&mut self.providers, account, name);
        }
        let usual = self.providers.get(account).is_some_and(|it| it.account().name == name);
        self.tuning.rename(account, if usual { "" } else { name })
    }

    /// Returns the provider if it has to be looked at again.
    fn add_account(
        &mut self,
        new: New,
        setup: Option<Box<AccountSetup>>,
    ) -> Result<Option<Arc<dyn Provider>>, Failure> {
        let id = self.logins.add(&mut self.providers, new)?;
        let Some(setup) = setup else { return Ok(None) };
        let done = self.set_up_account(&id, *setup);
        if done.is_err() {
            self.logins.remove(&mut self.providers, &id)?;
        }
        done
    }

    /// Returns the provider if it has to be looked at again.
    fn set_up_account(
        &mut self,
        account: &str,
        setup: AccountSetup,
    ) -> Result<Option<Arc<dyn Provider>>, Failure> {
        let provider = self.providers.get(account).ok_or(Reason::NoAccount)?.clone();
        let off = setup.unused();
        let Some(told) = self.tuning.set(account, setup)? else { return Ok(None) };
        provider.set_up(told);
        self.close_resting(account);
        Ok((!off).then_some(provider))
    }

    /// Those at rest go on with the new setup. One that works keeps the old one until it rests.
    fn close_resting(&mut self, account: &str) {
        let rests = |id: &&ThreadId| {
            let uses = self.state.threads.get(id).is_some_and(|it| it.account == account);
            uses && !self.works(id)
        };
        let open: Vec<ThreadId> = self.sessions.keys().filter(rests).copied().collect();
        open.into_iter().for_each(|id| self.close(id));
    }

    /// Whether something would be lost with the thread's session.
    fn works(&self, id: &ThreadId) -> bool {
        let busy = self.sessions.get(id).is_some_and(|it| it.session.busy());
        busy || self.state.active_turn(*id).is_some() || self.state.requests_of(*id).next().is_some()
    }

    fn hold(&mut self, provider: String, held: bool) -> Result<(), Failure> {
        if !held {
            self.held.remove(&provider);
            return Ok(());
        }
        let uses = |id: &ThreadId| self.provider_of(*id).is_some_and(|it| it == provider);
        let open: Vec<ThreadId> = self.sessions.keys().copied().filter(uses).collect();
        if open.iter().any(|it| self.works(it)) {
            return Err(Reason::AgentWorks.into());
        }
        open.into_iter().for_each(|id| self.close(id));
        self.held.insert(provider);
        Ok(())
    }

    /// Returns how its program forgets the login. Until then nothing starts with the agent.
    fn sign_out(&mut self, account: &str) -> Leaving {
        let provider = self.providers.get(account).ok_or(Reason::NoAccount)?.clone();
        let how = provider.sign_out();
        if how.is_none() && provider.keeper().is_none_or(|it| !it.leaves()) {
            return Err(Reason::NoAccount.into());
        }
        if !self.held.insert(provider.account().provider) {
            return Err(Reason::AgentWorks.into());
        }
        let uses = |id: &ThreadId| self.state.threads.get(id).is_some_and(|it| it.account == account);
        let open: Vec<ThreadId> = self.sessions.keys().copied().filter(uses).collect();
        for thread in open {
            if self.works(&thread) {
                self.check(thread, Err(anyhow!("the account was signed out")));
            } else {
                self.close(thread);
            }
        }
        Ok((provider, how))
    }

    fn provider_of(&self, thread: ThreadId) -> Option<String> {
        let account = &self.state.threads.get(&thread)?.account;
        self.providers.get(account).map(|it| it.account().provider)
    }

    fn remove_account(&mut self, account: &str) -> Answered {
        let threads: Vec<_> = self.state.threads.values().filter(|it| it.account == account).collect();
        if threads.iter().any(|it| it.state != ThreadState::Archived) {
            return Err(Reason::AccountUsed.into());
        }
        // A resting one may still have its files open.
        for thread in threads.into_iter().map(|it| it.id).collect::<Vec<_>>() {
            self.close(thread);
        }
        self.logins.remove(&mut self.providers, account)?;
        self.tuning.forget(account)?;
        Ok(self.accounts())
    }

    fn run(&mut self, id: CommandId, command: Command) -> Answered {
        if let Some(seq) = self.store.receipt(id, &command).map_err(|error| internal(&error))? {
            return Ok(Reply::Accepted { seq });
        }
        if let Command::CreateThread { account, .. } = &command
            && !self.providers.contains_key(account)
        {
            return Err(Failure::from(Reason::NoAccount));
        }
        if let Command::Send { thread, .. } | Command::Compact { thread, .. } = &command {
            if self.state.threads.get(thread).is_some_and(|it| self.tuning.off(&it.account, it.project)) {
                return Err(Reason::AccountOff.into());
            }
            if self.provider_of(*thread).is_some_and(|it| self.held.contains(&it)) {
                return Err(Reason::Updating.into());
            }
            self.look_at_project(*thread)?;
        }
        let placed = self.place(command.clone())?;
        let trust = match &command {
            Command::TrustProject { project, trusted } => Some((*project, *trusted)),
            _ => None,
        };
        let input = match &placed {
            Command::MergeBack { thread } => {
                let since = self.state.threads.get(thread).map_or(0, |it| it.created);
                let conversation = self.store.conversation(*thread).map_err(|error| internal(&error))?;
                Input::MergeBack { thread: *thread, story: handover::story_since(&conversation, since) }
            }
            Command::GoBack { thread, turn: Some(_) } | Command::Fork { thread, .. } => {
                if !self.can_fork(*thread)? {
                    return Err(Failure::from(Reason::NoWayBack));
                }
                let conversation = self.store.conversation(*thread).map_err(|error| internal(&error))?;
                let workdir = match &placed {
                    Command::Fork { id, thread, branch: Some(_), .. } => {
                        Some(self.tree_beside(*id, *thread)?)
                    }
                    _ => None,
                };
                Input::InConversation { command: placed, conversation, workdir }
            }
            _ => Input::Command(placed),
        };
        let going = match &command {
            Command::DeleteThread { thread } if self.state.takes_worktree(*thread) => {
                let project = self.state.threads.get(thread).and_then(|it| it.project);
                let keep = self.state.trees.of(project).2.keep;
                self.own_worktree(*thread).filter(|it| it.folder.is_dir()).map(|it| (*thread, it, keep))
            }
            _ => None,
        };
        let sets_trees = matches!(command, Command::SetTrees { .. });
        let sets_defaults = matches!(command, Command::SetDefaults { .. });
        let seq = self.step(Some((id, command)), input)?;
        if sets_defaults {
            self.browsers.film_as(self.state.defaults.videos);
        }
        if let Some((thread, worktree, keep)) = going {
            let engine = self.engine();
            tokio::spawn(async move { engine.drop_worktree(thread, worktree, keep).await });
        }
        if sets_trees {
            self.browsers.keep_shots(self.state.trees.shots);
        }
        match trust {
            Some((project, true)) => self.look_at(project)?,
            Some((project, false)) => {
                // A resting agent would still use what it found there.
                let threads = self.state.threads.values().filter(|it| it.project == Some(project));
                for thread in threads.map(|it| it.id).collect::<Vec<_>>() {
                    self.close(thread);
                }
            }
            None => {}
        }
        Ok(Reply::Accepted { seq })
    }

    /// Trust was given to a folder, not to whatever may take its place later.
    fn look_at(&mut self, project: ProjectId) -> Result<(), Failure> {
        let root = self.state.projects.get(&project).map(|it| PathBuf::from(&it.root));
        // A folder that is not there, such as one on a drive, may come back as it was.
        let Some(folder) = root.and_then(|it| identity(&it)) else { return Ok(()) };
        self.step(None, Input::Folder { project, folder }).map(drop)
    }

    fn look_at_project(&mut self, thread: ThreadId) -> Result<(), Failure> {
        let project = self.state.threads.get(&thread).and_then(|it| it.project);
        project.map_or(Ok(()), |it| self.look_at(it))
    }

    /// The folder for a thread's own worktree.
    fn packing(&mut self, thread: ThreadId) -> Result<handover::Packing, Failure> {
        let known = self.state.threads.get(&thread).ok_or(Failure::from(Reason::NoThread))?;
        let root =
            known.project.and_then(|it| self.state.projects.get(&it)).map(|it| PathBuf::from(&it.root));
        let root = root.ok_or(Failure::from(Reason::NoRepository))?;
        let conversation = self.store.conversation(thread).map_err(|error| internal(&error))?;
        Ok(handover::Packing { thread: known.clone(), root, conversation })
    }

    fn tree_of(&self, thread: ThreadId, root: &Path) -> PathBuf {
        let name = root.file_name().unwrap_or_default().to_string_lossy();
        // The end of an id is random, its start is the time.
        let id = thread.to_string();
        let place = self.place_of(&self.state.trees.folder);
        place.unwrap_or_else(|| self.worktrees.clone()).join(format!("{name}-{}", &id[id.len() - 8..]))
    }

    fn place_of(&self, written: &str) -> Option<PathBuf> {
        let written = Some(written).filter(|it| !it.is_empty())?;
        crate::folders::place(written, std::env::home_dir().as_deref())
    }

    /// Everywhere the threads' own worktrees are or were made, this daemon's own folder first.
    fn places(&self) -> Vec<PathBuf> {
        let trees = &self.state.trees;
        let chosen = [&trees.folder].into_iter().chain(&trees.former).filter_map(|it| self.place_of(it));
        [self.worktrees.clone()].into_iter().chain(chosen).collect()
    }

    /// Ends the session of a thread that goes on elsewhere. Nobody may work where its files come from or go.
    fn depart(&mut self, id: ThreadId, branch: Option<String>) -> Result<Departure, Failure> {
        self.look_at_project(id)?;
        let thread = self.state.threads.get(&id).ok_or(Failure::from(Reason::NoThread))?;
        let project = thread.project.and_then(|it| self.state.projects.get(&it));
        let project = project.ok_or(Failure::from(Reason::NoProject))?;
        if !project.trusted {
            return Err(Reason::Untrusted.into());
        }
        if thread.branch.is_some() == branch.is_some() {
            return Err(Failure::new(FailureKind::Conflict, "the thread is already there"));
        }
        let (from, root) = (PathBuf::from(&thread.workdir), PathBuf::from(&project.root));
        let tree = branch.map(|branch| Worktree {
            repository: root.clone(),
            folder: self.tree_of(id, &root),
            branch,
            base: None,
            origin: None,
            setup: project.setup.clone(),
            // It goes on with what is here.
            remote: false,
            submodules: self.state.trees.of(Some(project.id)).1,
            begins: None,
        });
        let to = tree.as_ref().map_or(&root, |it| &it.folder);
        let near = |it: &Path| it == from || it == to;
        let mut users = self.state.threads.values().filter(|it| near(Path::new(&it.workdir)));
        if users.any(|it| self.state.active_turn(it.id).is_some()) {
            return Err(Reason::Working.into());
        }
        let placing = self.placing.clone().try_lock_owned();
        let placing = placing.map_err(|_| Failure::from(Reason::Placing))?;
        let keeping = self.keeping.entry(id).or_default().clone();
        self.close(id);
        Ok(Departure { from, root, tree, placing, keeping })
    }

    /// Lets a thread go on where its new branch is checked out already, if it is anywhere.
    fn join(&mut self, id: ThreadId, branch: &str, home: bool) -> Result<bool, Failure> {
        let thread = self.state.threads.get(&id).ok_or(Failure::from(Reason::NoThread))?;
        let project = thread.project;
        let there = |it: &&crucible_proto::Thread| {
            it.project == project
                && it.branch.as_deref() == Some(branch)
                && it.workdir != thread.workdir
                && it.gone.is_none()
                && Path::new(&it.workdir).exists()
        };
        let (workdir, branch) = if let Some(it) = self.state.threads.values().find(there) {
            (it.workdir.clone(), it.branch.clone())
        } else if let Some(root) = project.and_then(|it| self.state.projects.get(&it)).filter(|_| home) {
            (root.root.clone(), None)
        } else {
            return Ok(false);
        };
        if self.state.active_turn(id).is_some() {
            return Err(Reason::Running.into());
        }
        self.close(id);
        self.step(None, Input::Moved { thread: id, project, workdir, branch }).map(|_| true)
    }

    /// Lets a thread go on in another project. Its files stay, even those of a worktree of its own.
    fn move_to(&mut self, id: ThreadId, project: Option<ProjectId>) -> Result<(), Failure> {
        let thread = self.state.threads.get(&id).ok_or(Failure::from(Reason::NoThread))?;
        // It works for another thread, in the folder of that one.
        if thread.side.is_some() || self.tasks.parent_of(id).is_some() {
            return Err(Failure::new(FailureKind::Conflict, "this thread stays where the other one is"));
        }
        if self.state.active_turn(id).is_some() {
            return Err(Reason::Running.into());
        }
        let (was, workdir) = (thread.project, thread.workdir.clone());
        let there = Path::new(&workdir).is_dir();
        let folder = match project {
            Some(project) => {
                let project = self.state.projects.get(&project);
                project.ok_or(Failure::from(Reason::NoProject))?.root.clone()
            }
            None if was.is_none() && there => workdir.clone(),
            None => self.free_folder(id)?,
        };
        if was == project && folder == workdir && there {
            return Err(Failure::new(FailureKind::Conflict, "the thread is already there"));
        }
        self.close(id);
        self.step(None, Input::Moved { thread: id, project, workdir: folder, branch: None }).map(drop)
    }

    /// All threads that worked in the folder of the project go along.
    fn rehome(&mut self, id: ProjectId, root: PathBuf) -> Result<(), Failure> {
        let project = self.state.projects.get(&id).ok_or(Failure::from(Reason::NoProject))?;
        let there = self.state.threads.values().filter(|it| it.workdir == project.root);
        let threads: Vec<_> = there.filter(|it| it.project == Some(id)).map(|it| it.id).collect();
        if threads.iter().any(|it| self.state.active_turn(*it).is_some()) {
            return Err(Reason::Working.into());
        }
        let root = root.to_string_lossy().into_owned();
        self.step(None, Input::Rooted { project: id, root: root.clone() })?;
        for thread in threads {
            self.close(thread);
            let moved = Input::Moved { thread, project: Some(id), workdir: root.clone(), branch: None };
            // One that went to another computer stays as it was.
            let _ = self.step(None, moved);
        }
        Ok(())
    }

    /// An empty folder for a thread without a project.
    fn free_folder(&self, thread: ThreadId) -> Result<String, Failure> {
        let folder = self.folders.join(thread.to_string());
        std::fs::create_dir_all(&folder).map_err(|error| {
            Failure::new(FailureKind::Internal, format!("could not make a folder: {error}"))
        })?;
        Ok(folder.to_string_lossy().into_owned())
    }

    /// Chooses the folder of a thread that gets its own worktree, which is made once there is work for it, or
    /// of one without a project.
    fn place(&self, mut command: Command) -> Result<Command, Failure> {
        if let Command::CreateThread { beside: Some(beside), workdir, branch, base, .. } = &mut command {
            let theirs = self.state.threads.get(beside).filter(|it| it.branch.is_some() && it.gone.is_none());
            let Some(theirs) = theirs else { return Err(Failure::from(Reason::NoWorktree)) };
            workdir.clone_from(&theirs.workdir);
            (*branch, *base) = (theirs.branch.clone(), theirs.base.clone());
        } else if let Command::CreateThread { id, project, workdir, branch: Some(_), .. } = &mut command {
            let Some(project) = project.and_then(|it| self.state.projects.get(&it)) else {
                return Err(Failure::new(FailureKind::Invalid, "a worktree needs a project"));
            };
            *workdir = self.tree_of(*id, Path::new(&project.root)).to_string_lossy().into_owned();
        } else if let Command::CreateThread { id, project: None, workdir, .. } = &mut command
            && workdir.is_empty()
        {
            *workdir = self.free_folder(*id)?;
        }
        Ok(command)
    }

    fn step(&mut self, command: Option<(CommandId, Command)>, input: Input) -> Result<u64, Failure> {
        let now = now();
        let (steer, reads) = (self.can(&input, |it| it.steer), self.can(&input, |it| it.reads));
        let context = Context { now, steer, reads, goals: self.goals(&input) };
        // What was done before Crucible left nothing to compare with.
        let brought = matches!(input, Input::Brought { .. });
        let decision = self.state.decide(context, input)?;
        let command = command.as_ref().map(|(id, command)| (*id, command));
        if command.is_none() && decision.events.is_empty() && decision.effects.is_empty() {
            return self.store.last_seq().map_err(|error| internal(&error));
        }
        let (seq, effects) = self.store.commit(now, command, &decision).map_err(|error| internal(&error))?;
        let first = seq + 1 - decision.events.len() as u64;
        for (seq, event) in (first..).zip(decision.events) {
            if let Event::Turn(turn) = &event
                && turn.on_its_own
                && !turn.compacts
                && !brought
                && self.state.turns.get(&turn.thread).is_none_or(|it| it.id != turn.id)
            {
                self.keep(turn, "start");
            }
            self.state.apply(&event);
            if let Event::Repos(repos) = &event {
                crate::hosts::choose(&repos.hosts);
            }
            if let Event::Turn(turn) = &event
                && turn.ended.is_some()
                && !brought
            {
                self.keep(turn, "end");
                self.worked = true;
                let open = self.state.threads.get(&turn.thread).map(linking::open).unwrap_or_default();
                if !open.is_empty() {
                    let (engine, thread) = (self.engine(), turn.thread);
                    tokio::spawn(async move { engine.refresh_links(thread, open).await });
                }
                if let Some(what) = self.afterwards.remove(&turn.thread) {
                    // Not in the middle of this step.
                    let (inbox, thread) = (self.inbox.clone(), turn.thread);
                    tokio::spawn(async move { inbox.send(Message::AfterTurn { thread, what }).await });
                }
                if let Some(waiting) = self.advice.remove(&turn.thread) {
                    let said = self.store.conversation(turn.thread).map(|it| crate::own::answer(&it));
                    let _ = waiting
                        .send(said.unwrap_or_else(|error| format!("The advice could not be read: {error}")));
                }
            }
            let _ = self.live.send((seq, event));
        }
        for pending in effects {
            self.carry_out(pending.effect);
            if let Err(error) = self.store.done(pending.id) {
                log::error!("store: {error}");
            }
        }
        Ok(seq)
    }

    /// Where a new thread in the project of another one gets its worktree.
    fn tree_beside(&self, new: ThreadId, thread: ThreadId) -> Result<String, Failure> {
        let project = self.state.threads.get(&thread).and_then(|it| self.state.projects.get(&it.project?));
        let project = project.ok_or_else(|| Failure::from(Reason::NoWorktree))?;
        Ok(self.tree_of(new, Path::new(&project.root)).to_string_lossy().into_owned())
    }

    fn can_fork(&self, thread: ThreadId) -> Result<bool, Failure> {
        let thread = self.state.threads.get(&thread).ok_or_else(|| Failure::from(Reason::NoThread))?;
        Ok(self.providers.get(&thread.account).is_some_and(|it| it.account().capabilities.fork))
    }

    /// Whether the agent that is sent a message can do this.
    fn can(&self, input: &Input, what: fn(&crucible_proto::Capabilities) -> bool) -> bool {
        let Input::Command(Command::Send { thread, .. }) = input else { return false };
        let account = self.state.threads.get(thread).and_then(|thread| self.providers.get(&thread.account));
        account.is_some_and(|provider| what(&provider.account().capabilities))
    }

    fn goals(&self, input: &Input) -> Goals {
        let (Input::Command(Command::Send { thread, .. }) | Input::Provider { thread, .. }) = input else {
            return Goals::default();
        };
        let account = self.state.threads.get(thread).and_then(|it| self.providers.get(&it.account));
        match account.map(|it| it.account().provider).as_deref() {
            Some("codex") => Goals::Always,
            Some("claude") => Goals::Resting,
            _ => Goals::Unknown,
        }
    }

    fn subscribe(&mut self, after: Option<u64>) -> Result<(Reply, Subscription), Failure> {
        let live = self.live.subscribe();
        let seq = self.store.last_seq().map_err(|error| internal(&error))?;
        if let Some(after) = after
            && let Some(backlog) = self.store.events_after(after).map_err(|error| internal(&error))?
        {
            return Ok((Reply::Resumed { seq }, Subscription { backlog, live }));
        }
        let overview = self.state.overview();
        Ok((Reply::Snapshot { seq, overview }, Subscription { backlog: Vec::new(), live }))
    }

    fn status(&self) -> Status {
        Status {
            version: env!("CARGO_PKG_VERSION").into(),
            pid: std::process::id(),
            started: self.started,
            threads: self.state.threads.len() as u32,
            active_turns: self.state.turns.values().filter(|turn| turn.state.is_active()).count() as u32,
            open_requests: self.state.requests.len() as u32,
            terminals: 0,
            agents_paused: self.quiet.paused(),
            tasks_at_once: self.tasks.most() as u32,
            held: self.quiet.held() as u32,
        }
    }

    fn provider(&mut self, thread: ThreadId, instance: u64, event: ProviderEvent) {
        // A session that was replaced or closed has nothing more to say.
        let Some(open) = self.sessions.get_mut(&thread).filter(|open| open.instance == instance) else {
            return;
        };
        open.used = Instant::now();
        if matches!(event, ProviderEvent::Exited { .. } | ProviderEvent::Lost { .. }) {
            self.sessions.remove(&thread);
        }
        if let ProviderEvent::RequestOpened { native, kind: RequestKind::Permission { always, .. }, .. } =
            &event
            && let Some(tool) = always
            && self.leave(thread, tool).is_some_and(|it| self.leaves.has(&it))
            && self.existing(thread, |session| session.answer(native, &Answer::Allow)).is_ok()
        {
            return;
        }
        self.report(thread, event);
    }

    /// What it takes for the agent of `thread` to use this tool without asking.
    fn leave(&self, thread: ThreadId, tool: &str) -> Option<ToolLeave> {
        let thread = self.state.threads.get(&thread)?;
        Some(ToolLeave { project: thread.project?, account: thread.account.clone(), tool: tool.into() })
    }

    fn tool_groups(&self) -> Reply {
        // Nothing can use what is left of a project that is gone.
        let there = |it: &&ToolLeave| self.state.projects.contains_key(&it.project);
        let leaves = self.leaves.all().iter().filter(there).cloned().collect();
        Reply::ToolGroups { off: self.groups.off(), leaves }
    }

    fn report(&mut self, thread: ThreadId, event: ProviderEvent) {
        let Some(generation) = self.state.threads.get(&thread).map(|thread| thread.generation) else {
            return;
        };
        if let ProviderEvent::Item { kind: ItemKind::Tool(tool), .. } = &event {
            let opened = crate::created::addresses(tool);
            if !opened.is_empty() {
                let engine = self.engine();
                tokio::spawn(async move {
                    if let Err(failure) = engine.link_opened(thread, &opened).await {
                        log::warn!("thread {thread}: what it opened was not linked: {failure}");
                    }
                });
            }
        }
        if let Err(failure) = self.step(None, Input::Provider { thread, generation, event }) {
            log::error!("thread {thread}: {failure}");
        }
    }

    fn carry_out(&mut self, effect: Effect) {
        let (thread, result) = match effect {
            Effect::Deliver { thread, turn, text, attachments } => {
                let worktree = self.missing_worktree(thread);
                let Some(folder) = self.state.threads.get(&thread).map(|it| PathBuf::from(&it.workdir))
                else {
                    return;
                };
                if worktree.is_none() && !crucible_git::in_repository(&folder) {
                    return self.deliver(thread, &text, &attachments);
                }
                let last = self.late.get(&thread).cloned().unwrap_or_default();
                let new = worktree.as_ref().is_some_and(|it| !it.made());
                let naming = self.naming(thread, &text, &attachments).filter(|_| new);
                let keeping = self.keeping.entry(thread).or_default().clone();
                let stop = Arc::new(Notify::new());
                self.preparing.insert(thread, (turn, stop.clone()));
                let (inbox, placing) = (self.inbox.clone(), self.placing.clone());
                tokio::spawn(async move {
                    let report = Report { inbox: inbox.clone(), thread, turn };
                    let result = match worktree {
                        Some(worktree) => match naming {
                            Some(naming) => naming.prepare(worktree, &placing, &report, &stop).await,
                            None => worktree.prepare(&placing, &report, &stop).await,
                        },
                        None => Ok(()),
                    };
                    let name = checkpoint(thread, turn, "start");
                    let kept = result.is_err() || keeping::keep_first(folder, name, &keeping, last).await;
                    let placed = Message::Placed { thread, turn, text, attachments, kept, result };
                    let _ = inbox.send(placed).await;
                });
                return;
            }
            Effect::Again { thread, turn } => {
                let said = |it: Item| match it.kind {
                    ItemKind::User { text, attachments } if it.turn == turn => Some((text, attachments)),
                    _ => None,
                };
                let first = self.store.conversation(thread).map(|it| it.items.into_iter().find_map(said));
                let (text, attachments) = match first {
                    Ok(Some(message)) => message,
                    Ok(None) => return self.check(thread, Err(anyhow::anyhow!("the message is gone"))),
                    Err(error) => return self.check(thread, Err(error.into())),
                };
                return self.carry_out(Effect::Deliver { thread, turn, text, attachments });
            }
            Effect::Steer { thread, text, attachments } => {
                let prompt = self.prompt(thread, &text, &attachments);
                (thread, prompt.and_then(|it| self.existing(thread, |session| session.steer(it))))
            }
            // One of Crucible's own questions. Its agent knows it only as a tool that takes its time.
            Effect::Answer { native, answer, .. } if native.starts_with(OWN_REQUEST) => {
                if let Some(waits) = self.confirming.remove(&native) {
                    let _ = waits.send(answer);
                }
                return;
            }
            Effect::Remember { thread, tool } => {
                let given = self.leave(thread, &tool).map(|it| self.leaves.give(it));
                if let Some(Err(failure)) = given {
                    log::warn!("leave for {tool} was not kept: {failure}");
                }
                return;
            }
            Effect::Answer { thread, native, answer } => {
                (thread, self.existing(thread, |session| session.answer(&native, &answer)))
            }
            Effect::Interrupt { thread, turn } => {
                if let Some((_, stop)) = self.preparing.remove(&thread) {
                    stop.notify_one();
                    return self
                        .report(thread, ProviderEvent::TurnEnded { how: Ended::Stopped, usage: None });
                }
                let inbox = self.inbox.clone();
                tokio::spawn(async move {
                    tokio::time::sleep(STOP_TIME).await;
                    let _ = inbox.send(Message::StopTimedOut { thread, turn }).await;
                });
                (thread, self.existing(thread, |session| session.interrupt()))
            }
            Effect::Kill { thread } => {
                log::warn!("thread {thread}: the stop was not confirmed, ending the process");
                (
                    thread,
                    self.existing(thread, |session| {
                        session.kill();
                        Ok(())
                    }),
                )
            }
            Effect::StopBackground { thread, id } => {
                (thread, self.existing(thread, |session| session.stop_background(&id)))
            }
            Effect::Close { thread } => return self.close(thread),
            Effect::Forget { thread, folder } => return self.forget(thread, folder.into()),
        };
        self.check(thread, result);
    }

    /// Keeps how the folder looks at this moment of a turn. The next one waits until that is done.
    fn keep(&mut self, turn: &Turn, moment: &'static str) {
        let (id, thread) = (turn.id, turn.thread);
        let Some(folder) = self.state.threads.get(&thread).map(|it| PathBuf::from(&it.workdir)) else {
            return;
        };
        if !crucible_git::in_repository(&folder) {
            return;
        }
        // One in a worktree of its own stays on the branch of that.
        let known = self.state.threads.get(&thread);
        let inbox = known.filter(|it| it.branch.is_none()).map(|_| self.inbox.clone());
        let keeping = self.keeping.entry(thread).or_default().clone();
        let held = match keeping.clone().try_lock_owned() {
            Ok(held) => Some(held),
            // The turn ended before its agent began.
            Err(_) if moment == "end" => return,
            // The end of the turn before is still being kept.
            Err(_) => None,
        };
        let late = Arc::default();
        self.late.insert(thread, Arc::downgrade(&late));
        tokio::spawn(async move {
            let held = match held {
                Some(held) => held,
                None => keeping.lock_owned().await,
            };
            keeping::keep(&folder, &checkpoint(thread, id, moment), late).await;
            drop(held);
            if let Some(inbox) = inbox
                && let Ok(branch) = crucible_git::branch(&folder).await
            {
                let _ = inbox.send(Message::RanOn { thread, branch }).await;
            }
        });
    }

    /// Everyone who works in the same folder has to know.
    fn restored(&mut self, thread: ThreadId) -> Result<(), Failure> {
        let folder = self.state.threads.get(&thread).map(|it| it.workdir.clone());
        let users = self.state.threads.values().filter(|it| Some(&it.workdir) == folder.as_ref());
        let users: Vec<ThreadId> = users.map(|it| it.id).collect();
        users.into_iter().try_for_each(|thread| self.step(None, Input::Restored { thread }).map(drop))
    }

    fn known_skills(&self, of: &(String, Option<ProjectId>)) -> &[Skill] {
        self.skills.get(of).or_else(|| self.skills_in_folders.get(of)).map_or(&[], Vec::as_slice)
    }

    fn prompt(&self, thread: ThreadId, text: &str, attachments: &[Attachment]) -> anyhow::Result<Prompt> {
        let of = self.state.threads.get(&thread).map(|it| (it.account.clone(), it.project));
        let known = of.map_or(&[][..], |it| self.known_skills(&it));
        let mut prompt = Prompt::new(&told_quotes(text), attachments)?;
        prompt.text.push_str(&crate::documents::told(&self.profile.attachments(), attachments));
        Ok(prompt.call(known))
    }

    fn deliver(&mut self, thread: ThreadId, text: &str, attachments: &[Attachment]) {
        let known = self.state.threads.get(&thread);
        let restored = known.is_some_and(|it| it.restored);
        let moved = known.filter(|it| it.moved).map(|it| it.workdir.clone());
        let ahead = known.is_some_and(|it| it.ahead);
        let came = known.and_then(|it| it.came.as_ref()).and_then(|it| it.story.clone());
        let merged = known.map_or_else(Vec::new, |it| it.merged.clone());
        let place = known.and_then(|it| self.machines.note(it.work_on.as_ref(), it.was_away));
        let dropped = known.filter(|it| !it.dropped.is_empty()).map(|it| dropped(&it.dropped));
        let lost = known.is_some_and(|it| it.lost).then(|| self.store.conversation(thread));
        let lost = lost.and_then(|it| it.inspect_err(|error| log::warn!("thread {thread}: {error:#}")).ok());
        let lost = lost.map(|it| handover::story_before(&it)).filter(|it| !it.is_empty());
        let compacts = text.trim() == COMPACT;
        // At the end, since a message may begin with a command of the provider.
        let prompt = self.prompt(thread, text, attachments).map(|mut it| {
            if compacts {
                return it;
            }
            if restored {
                it.text = format!("{}\n\n{RESTORED}", it.text);
            }
            if ahead {
                it.text = format!("{}\n\n{AHEAD}", it.text);
            }
            if let Some(folder) = moved {
                let [before, after] = MOVED;
                it.text = format!("{}\n\n{before} {folder} {after}", it.text);
            }
            if let Some(place) = place {
                it.text = format!("{}\n\n{place}", it.text);
            }
            if let Some(dropped) = dropped {
                it.text = format!("{}\n\n{dropped}", it.text);
            }
            if let Some(story) = lost {
                let [before, after] = FORGOTTEN;
                it.text = format!("{}\n\n{before}\n\n{story}\n\n{after}", it.text);
            }
            for merged in merged {
                let [before, after] = MERGED;
                it.text = format!("{}\n\n{before}\n\n{}\n\n{after}", it.text, merged.story);
            }
            if let Some(story) = came {
                let [before, after] = CAME;
                it.text = format!("{}\n\n{before}\n\n{story}\n\n{after}", it.text);
            }
            it
        });
        let result = prompt.and_then(|it| self.session(thread)?.send(it));
        self.check(thread, result);
    }

    /// Ends a session on purpose, and with it what it had started.
    fn close(&mut self, thread: ThreadId) {
        if let Some(mut open) = self.sessions.remove(&thread) {
            open.session.kill();
            self.report(thread, ProviderEvent::Background(Vec::new()));
        }
    }

    /// The thread is gone, and nobody goes back to its files any more.
    fn forget(&mut self, thread: ThreadId, folder: PathBuf) {
        self.wanted.forget(thread);
        self.late.remove(&thread);
        let keeping = self.keeping.remove(&thread).unwrap_or_default();
        let placing = self.placing.clone();
        tokio::spawn(async move {
            if !folder.exists() || !crucible_git::in_repository(&folder) {
                return;
            }
            // What was kept last may still be on its way there.
            let (_last, _held) = (keeping.lock().await, placing.lock().await);
            let of = format!("{PREFIX}{thread}/");
            let forgotten = async {
                let found = crucible_git::checkpoints(&folder, &of).await?;
                crucible_git::forget(&folder, &found).await
            };
            if let Err(error) = forgotten.await {
                log::warn!("the checkpoints of a deleted thread stay: {error:#}");
            }
        });
    }

    /// Ends the session and its turn if something could not be handed over.
    fn check(&mut self, thread: ThreadId, result: Result<()>) {
        let Err(error) = result else { return };
        log::error!("thread {thread}: {error:#}");
        if let Some(mut open) = self.sessions.remove(&thread) {
            open.session.kill();
        }
        let said = Some(format!("{error:#}"));
        self.report(
            thread,
            match error.is::<crucible_agent::process::Lost>() {
                true => ProviderEvent::Lost { error: said },
                false => ProviderEvent::Exited { error: said },
            },
        );
    }

    fn worktree(&self, thread: ThreadId) -> Option<Worktree> {
        // A task goes on with what whoever gave it has, which may not be on the server.
        let given = self.tasks.parent_of(thread).is_some();
        let id = thread;
        let thread = self.state.threads.get(&thread)?;
        let project = self.state.projects.get(&thread.project?)?;
        let (remote, submodules, _) = self.state.trees.of(Some(project.id));
        Some(Worktree {
            remote: thread.remote.unwrap_or(remote) && !given,
            submodules,
            begins: Some(Begins {
                thread: id,
                actions: self
                    .state
                    .defaults
                    .actions_of(project)
                    .iter()
                    .filter(|it| it.on_worktree)
                    .cloned()
                    .collect(),
                terminals: self.terminals.clone(),
            }),
            repository: PathBuf::from(&project.root),
            setup: project.setup.clone(),
            folder: PathBuf::from(&thread.workdir),
            branch: thread.branch.clone()?,
            base: thread.base.clone(),
            origin: thread.origin.map(|it| checkpoint(it.thread, it.turn, "start")),
        })
    }

    /// The thread's own worktree, if it has to be made, or made again after it was removed.
    fn missing_worktree(&self, thread: ThreadId) -> Option<Worktree> {
        // While one is being made or removed, nobody can say what will be there.
        self.worktree(thread)
            .filter(|it| !it.made() || setup::is_pending(&it.folder) || self.placing.try_lock().is_err())
    }

    /// The thread's worktree, if it is one that Crucible made.
    fn own_worktree(&self, thread: ThreadId) -> Option<Worktree> {
        let places = self.places();
        self.worktree(thread).filter(|it| places.iter().any(|place| it.folder.starts_with(place)))
    }

    /// Ends the idle sessions in a thread's worktree, so that nobody changes anything in it.
    fn release(&mut self, thread: ThreadId) -> Result<Released, Failure> {
        let worktree = self.own_worktree(thread);
        let worktree = worktree.ok_or_else(|| Failure::from(Reason::NoWorktree))?;
        let users = self.state.threads.values().filter(|it| Path::new(&it.workdir) == worktree.folder);
        let users: Vec<ThreadId> = users.map(|it| it.id).collect();
        if users.iter().any(|it| self.state.active_turn(*it).is_some()) {
            return Err(Failure::from(Reason::Running));
        }
        let held = self.placing.clone().try_lock_owned();
        let held = held.map_err(|_| Failure::from(Reason::Placing))?;
        for user in &users {
            self.close(*user);
        }
        let keeping = users.iter().filter_map(|it| self.keeping.get(it).cloned()).collect();
        Ok((worktree, held, keeping))
    }

    fn existing(
        &mut self,
        thread: ThreadId,
        call: impl FnOnce(&mut dyn Session) -> Result<()>,
    ) -> Result<()> {
        let open = self.sessions.get_mut(&thread).context("the agent's session has ended")?;
        call(open.session.as_mut())
    }

    /// A new thread like `from`, in its folder, with the task as its first message.
    /// With `worktree`, the subagent gets a folder and a branch of its own, which start at the parent's.
    fn start_task(
        &mut self,
        from: ThreadId,
        wish: &crate::own::TaskWish,
    ) -> Result<(ThreadId, String), Failure> {
        let Runs { other, classed, model: runs, mode: wanted } = self.wished(from, wish)?;
        let crate::own::TaskWish { title, task, worktree, effort, apart, .. } = wish;
        let (worktree, apart) = (*worktree, *apart);
        let parent = self.state.threads.get(&from).ok_or(Failure::from(Reason::NoThread))?.clone();
        let child = ThreadId::new();
        // Refused before there is a thread that nobody writes to.
        crate::own::hop(&mut self.hops, from, child)?;
        let create = Command::CreateThread {
            id: child,
            project: parent.project,
            account: other.clone().unwrap_or_else(|| parent.account.clone()),
            workdir: parent.workdir.clone(),
            branch: worktree.then(|| crate::own::task_branch(title, child)),
            // Where the parent's own branch is, or else what the project is on.
            base: if worktree { parent.branch.clone().or(parent.base.clone()) } else { None },
            origin: None,
            beside: None,
            remote: None,
            effort: if effort.is_some() {
                effort.clone()
            } else if runs != parent.model || other.is_some() {
                None
            } else {
                parent.effort.clone()
            },
            model: runs,
            mode: wanted,
        };
        self.run(CommandId::new(), create)?;
        if other.is_none() && classed.is_none() && !parent.extras.is_empty() {
            self.run(CommandId::new(), Command::SetExtras { thread: child, extras: parent.extras.clone() })?;
        }
        if let Some(on) = parent.work_on.clone() {
            self.run(CommandId::new(), Command::WorkOn { thread: child, on: Some(on) })?;
        }
        if !apart {
            self.tasks.add(from, child)?;
        }
        self.run(CommandId::new(), Command::Rename { thread: child, title: title.to_owned() })?;
        let parent_title = if parent.title.is_empty() { "(no title)" } else { &parent.title };
        let text = if apart { task.clone() } else { crucible_proto::task_from(parent_title, from, task) };
        let send = Command::Send {
            thread: child,
            text,
            attachments: Vec::new(),
            delivery: crucible_proto::Delivery::Queue,
        };
        self.run(CommandId::new(), send)?;
        let place = match self.state.threads.get(&child).and_then(|it| it.branch.as_ref()) {
            Some(branch) => format!(" on the branch {branch}"),
            None => String::new(),
        };
        let with = match &classed {
            Some((account, model)) => format!(" with {model} of {account}"),
            None => String::new(),
        };
        let said = if apart {
            format!("The thread {child} works{place}{with}.")
        } else {
            format!("The task runs in the thread {child}{place}{with}. Its result comes as a message.")
        };
        Ok((child, said))
    }

    /// What a new thread of an agent would run with, or why it may not start one like this.
    fn wished(&self, from: ThreadId, wish: &crate::own::TaskWish) -> Result<Runs, Failure> {
        self.only_reads(from)?;
        let crate::own::TaskWish { worktree, account, model, kind, mode, effort, apart, .. } = wish;
        let parent = self.state.threads.get(&from).ok_or(Failure::from(Reason::NoThread))?;
        if *worktree && parent.project.is_none() {
            return Err(Failure::new(FailureKind::Invalid, "a worktree needs a thread in a project"));
        }
        let wanted = mode.unwrap_or(parent.mode);
        if crate::own::reading::wider(wanted, parent.mode) {
            let said = "it may not do more without asking than the thread that starts it";
            return Err(Failure::new(FailureKind::NotAllowed, said));
        }
        // Another account brings its own models: the parent's would mean nothing there.
        let other = match account {
            Some(id) if *id != parent.account => {
                let found = self.providers.get(id).map(|it| self.tuning.dress(it.account()));
                let found = found.map(|it| it.within(parent.project));
                match found {
                    Some(it) if crate::own::usable(&it) => Some(it.id),
                    _ => {
                        return Err(Failure::new(
                            FailureKind::Invalid,
                            format!("there is no usable account {id}"),
                        ));
                    }
                }
            }
            _ => None,
        };
        // A kind of task without an account takes the first model of its class that may work as the parent may.
        let classed = match (kind, account.as_ref().or(model.as_ref())) {
            (Some(kind), None) => {
                let accounts = self.accounts_in(parent.project);
                let mode = wanted;
                let team = self.tasks.teams().get(&from).copied();
                // A template of the user's own names a class first; the base's come after it.
                let at = crate::own::KINDS.iter().position(|it| it == kind);
                let own = self.templated(from).zip(at).map(|(it, at)| it.workers[at]);
                own.into_iter().chain(crate::own::classes_for(kind, team).iter().copied()).find_map(|class| {
                    self.classes.pick(&accounts, class, |it| it.capabilities.modes.contains(&mode))
                })
            }
            _ => None,
        };
        let other = match &classed {
            Some((account, _)) if *account != parent.account => Some(account.clone()),
            _ => other,
        };
        let busy =
            |it: ThreadId| self.state.turns.values().any(|turn| turn.thread == it && turn.state.is_active());
        // One that goes on apart from this thread is no subagent, and the user agreed to it.
        if !apart {
            self.tasks.may_start(from, busy)?;
        }
        let threads = &self.state.threads;
        let account_of = |it: ThreadId| threads.get(&it).map(|it| it.account.clone());
        let chosen = other.as_deref().unwrap_or(&parent.account);
        if !apart {
            self.tasks.account_allows(chosen, busy, account_of)?;
        }
        if let Some(model) = model {
            let account = self.providers.get(chosen).map(|it| self.tuning.dress(it.account()));
            if !account.is_some_and(|it| it.models.iter().any(|it| it.id == *model)) {
                let said = format!("the account {chosen} has no model {model}");
                return Err(Failure::new(FailureKind::Invalid, said));
            }
        }
        let runs = match &classed {
            Some((_, model)) => Some(model.clone()),
            None if model.is_some() => model.clone(),
            None if other.is_some() => None,
            None => parent.model.clone(),
        };
        if mode.is_some() || effort.is_some() {
            let account = self.providers.get(chosen).map(|it| self.tuning.dress(it.account()));
            let account = account.ok_or_else(|| {
                Failure::new(FailureKind::Invalid, format!("there is no usable account {chosen}"))
            })?;
            if mode.is_some() && !account.capabilities.modes.contains(&wanted) {
                let said = format!("the account {chosen} does not know this mode, see list_accounts");
                return Err(Failure::new(FailureKind::Invalid, said));
            }
            if let Some(effort) = effort {
                crate::own::effort_fits(&account, runs.as_deref(), effort)?;
            }
        }
        Ok(Runs { other, classed, model: runs, mode: wanted })
    }

    fn task_links(&self) -> Reply {
        let tasks = self.tasks.links().into_iter();
        let tasks = tasks.map(|(child, parent)| crucible_proto::TaskLink { child, parent }).collect();
        let teams = self.tasks.teams().iter().map(|(thread, team)| (*thread, *team)).collect();
        let templated =
            self.templates.threads().iter().map(|(thread, name)| (*thread, name.clone())).collect();
        Reply::Tasks { tasks, advised: self.tasks.advised().iter().copied().collect(), teams, templated }
    }

    /// The user's own template the thread works with, if it works with one that is still there.
    fn templated(&self, thread: ThreadId) -> Option<crucible_proto::TeamTemplate> {
        let name = self.templates.threads().get(&thread)?;
        let project = self.state.threads.get(&thread).and_then(|it| it.project);
        self.templates.find(name, project).cloned()
    }

    /// An advisor only reads: it passes nothing on and gives no tasks.
    fn only_reads(&self, thread: ThreadId) -> Result<(), Failure> {
        if self.advisors.values().any(|(advisor, _)| *advisor == thread) {
            return Err(Failure::new(FailureKind::NotAllowed, "an advisor only reads and advises"));
        }
        Ok(())
    }

    /// Asks the user in the thread on behalf of a tool of Crucible. `answer` hears what they say, and
    /// nothing if the turn ends before.
    fn confirm(
        &mut self,
        thread: ThreadId,
        kind: RequestKind,
        answer: oneshot::Sender<Answer>,
    ) -> Result<RequestId, Failure> {
        // Those whose turn ended meanwhile.
        self.confirming.retain(|_, it| !it.is_closed());
        let works = self.state.turns.get(&thread).is_some_and(|it| it.state.is_active());
        if !works {
            return Err(Failure::new(FailureKind::Conflict, "only a running turn can ask the user"));
        }
        let id = RequestId::new();
        let native = format!("{OWN_REQUEST}{id}");
        self.confirming.insert(native.clone(), answer);
        self.report(thread, ProviderEvent::RequestOpened { id, native, kind });
        Ok(id)
    }

    /// Asks the advisor of `from`, which is made with the first question: a thread that may change nothing.
    fn advise(
        &mut self,
        from: ThreadId,
        question: &str,
        account: Option<&str>,
    ) -> Result<oneshot::Receiver<String>, Failure> {
        self.only_reads(from)?;
        let asker = self.state.threads.get(&from).ok_or(Failure::from(Reason::NoThread))?.clone();
        let known = self.advisors.get(&from).copied().filter(|(it, _)| self.state.threads.contains_key(it));
        if let Some((_, asked)) = known
            && asked >= crate::own::MOST_ADVICE
        {
            let said = format!(
                "the advisor was asked {asked} times since the user wrote: decide yourself or ask the user"
            );
            return Err(Failure::new(FailureKind::NotAllowed, said));
        }
        let (advisor, asked) = match known {
            Some(known) => known,
            None => {
                // Unless the agent names an account, the first strong model that can be held to reading.
                let accounts = self.accounts_in(asker.project);
                let reads = |it: &Account| it.capabilities.modes.contains(&crucible_proto::Mode::ReadOnly);
                let named = account.filter(|it| !it.is_empty());
                // A thorough team asks another provider first, for a view of its own.
                let thorough = self.tasks.teams().get(&from) == Some(&crucible_proto::Team::Thorough)
                    || self.templated(from).is_some_and(|it| it.advisor_elsewhere);
                let provider = self.providers.get(&asker.account).map(|it| it.account().provider);
                let elsewhere = |it: &Account| reads(it) && Some(&it.provider) != provider.as_ref();
                let strong = match named {
                    Some(_) => None,
                    None => thorough
                        .then(|| self.classes.pick(&accounts, crucible_proto::ModelClass::Strong, elsewhere))
                        .flatten()
                        .or_else(|| self.classes.pick(&accounts, crucible_proto::ModelClass::Strong, reads)),
                };
                let chosen = match &strong {
                    Some((account, _)) => account.clone(),
                    None => named.unwrap_or(&asker.account).to_owned(),
                };
                let found = self.providers.get(&chosen).map(|it| self.tuning.dress(it.account()));
                let found = found.map(|it| it.within(asker.project));
                let Some(found) = found.filter(crate::own::usable) else {
                    return Err(Failure::new(
                        FailureKind::Invalid,
                        format!("there is no usable account {chosen}"),
                    ));
                };
                if !found.capabilities.modes.contains(&crucible_proto::Mode::ReadOnly) {
                    let said =
                        format!("the account {chosen} cannot be held to reading only, so it cannot advise");
                    return Err(Failure::new(FailureKind::Invalid, said));
                }
                let model = match strong {
                    Some((_, model)) => Some(model),
                    None if chosen == asker.account => asker.model.clone(),
                    None => None,
                };
                // The effort of another model may mean nothing to this one.
                let same = chosen == asker.account && model == asker.model;
                let advisor = ThreadId::new();
                let create = Command::CreateThread {
                    id: advisor,
                    project: asker.project,
                    account: chosen,
                    workdir: asker.workdir.clone(),
                    branch: None,
                    base: None,
                    origin: None,
                    beside: None,
                    remote: None,
                    model,
                    effort: if same { asker.effort.clone() } else { None },
                    mode: crucible_proto::Mode::ReadOnly,
                };
                self.run(CommandId::new(), create)?;
                if same && !asker.extras.is_empty() {
                    let extras = asker.extras.clone();
                    self.run(CommandId::new(), Command::SetExtras { thread: advisor, extras })?;
                }
                self.tasks.add(from, advisor)?;
                let title = if asker.title.is_empty() {
                    "Advisor".to_owned()
                } else {
                    format!("Advisor: {}", asker.title)
                };
                self.run(CommandId::new(), Command::Rename { thread: advisor, title })?;
                (advisor, 0)
            }
        };
        if self.advice.contains_key(&advisor) {
            return Err(Failure::new(FailureKind::Conflict, "the advisor still answers the last question"));
        }
        let conversation = self.store.conversation(from).map_err(|error| internal(&error))?;
        let title = if asker.title.is_empty() { "(no title)" } else { &asker.title };
        let text = crate::own::advice(title, from, &crate::own::recent(&conversation), question, asked == 0);
        let send = Command::Send {
            thread: advisor,
            text,
            attachments: Vec::new(),
            delivery: crucible_proto::Delivery::Queue,
        };
        // If it does not start, its turn is over within this call.
        let (answer, waiting) = oneshot::channel();
        self.advice.insert(advisor, answer);
        if let Err(failure) = self.run(CommandId::new(), send) {
            self.advice.remove(&advisor);
            return Err(failure);
        }
        self.advisors.insert(from, (advisor, asked + 1));
        Ok(waiting)
    }

    /// Stops the thread and every task below it, the lowest first.
    fn stop_with_tasks(&mut self, thread: ThreadId) {
        for it in self.tasks.descendants(thread).into_iter().rev().chain([thread]) {
            let _ = self.run(CommandId::new(), Command::Stop { thread: it });
        }
    }

    /// An urgent message goes into the running turn, where the provider allows that.
    fn relay(
        &mut self,
        (from, to): (ThreadId, ThreadId),
        text: &str,
        urgent: bool,
        files: Vec<Attachment>,
    ) -> Result<String, Failure> {
        let title = crate::own::peer(&self.state, from, to)?;
        let hops = crate::own::hop(&mut self.hops, from, to)?;
        let text = crucible_proto::from_agent(&title, from, text);
        if self.quiet.paused() {
            self.quiet.hold(crate::quiet::Held { from, to, text, files })?;
            return Ok(
                "Held: the user paused the messages between agents. It goes out once they let them go on."
                    .to_owned(),
            );
        }
        let delivery = if urgent { crucible_proto::Delivery::Steer } else { crucible_proto::Delivery::Queue };
        self.pass_on(to, text, files, delivery)?;
        Ok(format!("Sent. This chain was passed on {hops} of at most {} times.", crate::own::MOST_HOPS))
    }

    fn pass_on(
        &mut self,
        to: ThreadId,
        text: String,
        attachments: Vec<Attachment>,
        delivery: crucible_proto::Delivery,
    ) -> Result<(), Failure> {
        let send = Command::Send { thread: to, text, attachments, delivery };
        self.run(CommandId::new(), send).map(|_| ())
    }

    /// Crucible's own tools for the thread, where the program for them is there. The token stays while the
    /// daemon runs, so that a session that has it can go on.
    fn crucible(&mut self, thread: ThreadId) -> Option<Crucible> {
        let program = self.own_tools.clone()?;
        // Two of them, for more random bits than one has.
        let token =
            self.tokens.entry(thread).or_insert_with(|| format!("{}{}", ThreadId::new(), ThreadId::new()));
        Some(Crucible { program, data: self.profile.data().to_owned(), token: token.clone() })
    }

    /// Puts threads away that nobody needed for a long time.
    fn settle(&mut self) {
        for thread in self.state.stale(now()) {
            // The agent may have started something that goes on without a turn.
            if self.sessions.get(&thread).is_some_and(|it| it.session.busy()) || self.has_pull(thread) {
                continue;
            }
            let settle = Command::SetState { thread, state: ThreadState::Settled };
            match self.step(None, Input::Command(settle)) {
                Ok(_) => log::info!("thread {thread}: settled after a long rest"),
                Err(failure) => log::warn!("thread {thread}: {failure}"),
            }
        }
    }

    /// Whether a pull request keeps the thread from settling. As long as nobody knows, it might.
    fn has_pull(&self, thread: ThreadId) -> bool {
        self.state.terms.keep_pulls
            && self.state.threads.get(&thread).is_some_and(|it| it.branch.is_some())
            && self.open_pulls.get(&thread).copied().unwrap_or(true)
    }

    /// Puts off the threads that a limit stopped, and goes on with them once it starts over.
    fn after_limits(&mut self) {
        for command in self.state.after_limits(now()) {
            log::info!("after a limit: {command:?}");
            if let Err(failure) = self.step(None, Input::Command(command)) {
                log::warn!("after a limit: {failure}");
            }
        }
    }

    /// Sums up conversations before their providers forget them, if the user wants that.
    fn compact(&mut self) {
        for command in self.state.to_compact(now(), |it| self.tuning.idle(it)) {
            log::info!("before it is forgotten: {command:?}");
            if let Err(failure) = self.step(None, Input::Command(command)) {
                log::warn!("before it is forgotten: {failure}");
            }
        }
    }

    /// Goes on with the turns that ended with the last daemon.
    fn go_on(&mut self, cut: &[CutShort]) {
        for input in self.state.go_on(cut, now()) {
            let (Input::Command(Command::Send { thread, .. }) | Input::Again { thread, .. }) = input else {
                continue;
            };
            log::info!("thread {thread}: goes on after the daemon was away");
            self.carry.went_on(thread, now());
            if let Err(failure) = self.step(None, input) {
                log::warn!("thread {thread}: {failure}");
            }
        }
    }

    fn stay_awake(&self) {
        // One that waits for the user does nothing until somebody is there.
        let works = |it: &Turn| it.state.is_active() && it.state != TurnState::Waiting;
        self.awake.want(self.state.terms.awake && self.state.turns.values().any(works));
    }

    /// Asks the servers of projects that want to keep up with them, now and then, and takes what is new.
    fn keep_up(&mut self) {
        let every = Duration::from_secs(self.state.terms.chores.fetch.into());
        if every.is_zero() {
            return;
        }
        let due = |seen: Option<&Instant>| seen.is_none_or(|it| it.elapsed() >= every.max(NEWS));
        let wants = self.state.projects.keys().filter(|it| self.state.repos.of(Some(**it)).0);
        let asked: Vec<_> = wants.copied().filter(|it| due(self.news.get(it))).collect();
        self.news.retain(|it, _| self.state.projects.contains_key(it));
        if asked.is_empty() {
            return;
        }
        self.news.extend(asked.iter().map(|it| (*it, Instant::now())));
        let engine = self.engine();
        tokio::spawn(async move {
            for project in asked {
                let _ = engine.tracking(project, true).await;
            }
        });
    }

    /// Asks the forge, now and then, whether the pull request of a resting thread's own branch is merged or closed.
    fn watch_pulls(&mut self) {
        let due = |seen: Option<&Instant>| seen.is_none_or(|it| it.elapsed() >= PULLS);
        let asked = self.state.may_settle_by_pull().into_iter().filter(|it| due(self.pulls.get(&it.id)));
        let asked: Vec<_> = asked.map(|it| (it.id, PathBuf::from(&it.workdir))).collect();
        if asked.is_empty() {
            return;
        }
        for (thread, _) in &asked {
            self.pulls.insert(*thread, Instant::now());
        }
        let known: std::collections::HashSet<_> = self.state.threads.keys().copied().collect();
        self.pulls.retain(|it, _| known.contains(it));
        self.open_pulls.retain(|it, _| known.contains(it));
        let merged = self.state.terms.merged;
        let inbox = self.inbox.clone();
        tokio::spawn(async move {
            for (thread, folder) in asked {
                if !folder.exists() {
                    continue;
                }
                let pull = match crate::forge::pull(&folder).await {
                    crate::forge::Seen::Pull(pull) => Some(pull),
                    crate::forge::Seen::Missing => None,
                    crate::forge::Seen::Unknown => continue,
                };
                let state = pull.as_ref().map(|it| it.state);
                let open = matches!(state, Some(PullState::Open | PullState::Draft));
                let _ = inbox.send(Message::PullSeen { thread, open }).await;
                if state == Some(PullState::Closed) || merged && state == Some(PullState::Merged) {
                    let ended = pull.and_then(|it| it.ended);
                    let _ = inbox.send(Message::PullEnded { thread, ended }).await;
                }
            }
        });
    }

    /// Asks the forge, now and then, about the pull requests that are watched for their agents.
    fn look_at_watched(&mut self) {
        let watched = self.state.threads.values().filter(|it| it.state == ThreadState::Active);
        let mut asked: Vec<_> = watched
            .filter_map(|it| Some((it.id, PathBuf::from(&it.workdir), it.watching.clone()?)))
            .collect();
        let mut due = self.watched.due(asked.iter().map(|it| it.0).collect(), Instant::now());
        asked.retain(|it| due.contains_key(&it.0));
        if asked.is_empty() {
            return;
        }
        let inbox = self.inbox.clone();
        tokio::spawn(async move {
            for (thread, folder, watching) in asked {
                if !folder.exists() {
                    continue;
                }
                let before = due.remove(&thread).flatten();
                let looked = Box::new(crate::watch::look(&folder, &watching, before).await);
                let _ = inbox.send(Message::Watched { thread, looked }).await;
            }
        });
    }

    /// Notes what is told first, so that it is told once even if sending fails.
    fn tell_watched(&mut self, thread: ThreadId, found: crate::watch::Found) {
        let told = Command::Told { thread, told: found.told, since: found.since };
        if let Err(failure) = self.step(None, Input::Command(told)) {
            // It is watched no more, or gone.
            log::info!("thread {thread}: {failure}");
            return;
        }
        for text in found.said {
            let send = Command::Send {
                thread,
                text: crucible_proto::from_crucible(&text),
                attachments: Vec::new(),
                delivery: crucible_proto::Delivery::Queue,
            };
            if let Err(failure) = self.step(None, Input::Command(send)) {
                log::warn!("thread {thread}: could not tell its agent about its pull request: {failure}");
            }
        }
    }

    /// Settles a thread whose pull request ended, unless the user brought it back after that, or it works again.
    fn settle_merged(&mut self, thread: ThreadId, ended: Option<Time>) {
        let rests = self.state.may_settle_by_pull().iter().any(|it| it.id == thread);
        let revived = self.state.threads.get(&thread).and_then(|it| it.revived);
        if !rests
            || !ended_since(ended, revived)
            || self.sessions.get(&thread).is_some_and(|it| it.session.busy())
        {
            return;
        }
        let settle = Command::SetState { thread, state: ThreadState::Settled };
        match self.step(None, Input::Command(settle)) {
            Ok(_) => log::info!("thread {thread}: settled, its pull request ended"),
            Err(failure) => log::warn!("thread {thread}: {failure}"),
        }
    }

    /// Removes old checkpoints and build folders once a day, and measures what is left, in the background.
    fn tidy(&mut self) {
        if self.tidied.is_some_and(|it| it.elapsed() < TIDY) {
            return;
        }
        self.tidied = Some(Instant::now());
        let tidying = Tidying::new(&self.state).run(now() / 1000, self.placing.clone());
        let engine = self.engine();
        let used = self.store.attachments().map_err(anyhow::Error::from);
        let attachments = used.and_then(|it| self.attachments.tidy(&it));
        match attachments {
            Ok(0) => {}
            Ok(count) => log::info!("removed {count} old images"),
            Err(error) => log::warn!("old images stay: {error:#}"),
        }
        let profile = self.profile.clone();
        tokio::spawn(async move {
            let _ = tokio::task::spawn_blocking(move || backups::daily(&profile, now())).await;
            tidying.await;
            engine.clean_unused().await;
            let _ = engine.storage().await;
        });
    }

    /// Looks again at what the builds take, so that a drive that fills up is noticed the same day. Never while an
    /// agent works, whose builds would only be slower.
    fn measure(&mut self) {
        let old = self.measured.at.is_some_and(|it| now().saturating_sub(it) >= MEASURE);
        if !(self.worked && old) || self.state.turns.values().any(|it| it.state.is_active()) {
            return;
        }
        self.worked = false;
        let engine = self.engine();
        tokio::spawn(async move { engine.storage().await });
    }

    fn engine(&self) -> Engine {
        let (inbox, terminals) = (self.inbox.clone(), self.terminals.clone());
        let browsers = self.browsers.clone();
        Engine {
            inbox,
            terminals,
            profile: self.profile.clone(),
            elsewhere: self.elsewhere.clone(),
            quotas: self.quotas.clone(),
            listed: self.listed.clone(),
            browsers,
            machines: self.machines.clone(),
            found: self.found.clone(),
            ways: self.ways.clone(),
            secrets: self.secrets.clone(),
            key_files: crate::secrets::files::KeyFiles::new(&self.profile),
            signing: self.signing.clone(),
            guides: self.guides.clone(),
            queues: self.queues.clone(),
            within: None,
            registry: self.registry.clone(),
            clones: self.clones.clone(),
        }
    }

    /// Ends sessions that only take up memory.
    fn rest(&mut self) {
        let resting: Vec<_> = self.sessions.keys().copied().filter(|it| self.rests(*it)).collect();
        if resting.is_empty() {
            return;
        }
        let inbox = self.inbox.clone();
        tokio::task::spawn_blocking(move || {
            for thread in resting {
                // What the agent started ends with it, also a server that nobody waits for.
                let found = crucible_running::listening((MARK, &thread.to_string()), &AGENTS);
                let serves = found.is_ok_and(|it| !it.is_empty());
                let _ = inbox.blocking_send(Message::Resting { thread, serves });
            }
        });
    }

    /// Whether nobody needs the thread's session at the moment, and it can be continued later.
    fn rests(&self, id: ThreadId) -> bool {
        let (Some(open), Some(thread)) = (self.sessions.get(&id), self.state.threads.get(&id)) else {
            return false;
        };
        let account = self.providers.get(&thread.account);
        let resumes = account.is_some_and(|it| it.account().capabilities.resume);
        let needed = self.state.active_turn(id).is_some()
            || self.state.requests_of(id).next().is_some()
            || open.session.busy()
            || open.used.elapsed() < REST;
        // Without the provider's id, the conversation could not go on.
        !needed && resumes && thread.native.is_some()
    }

    fn end_resting(&mut self, thread: ThreadId, serves: bool) {
        // Somebody may have written meanwhile.
        if !self.rests(thread) {
            return;
        }
        if serves {
            // Looked at again after as long a rest.
            if let Some(open) = self.sessions.get_mut(&thread) {
                open.used = Instant::now();
            }
        } else if let Some(mut open) = self.sessions.remove(&thread) {
            log::info!("thread {thread}: ending the resting session");
            open.session.kill();
        }
    }

    /// The groups of tools that agents in the project do not have.
    fn groups_off(&self, project: Option<ProjectId>) -> Vec<String> {
        let own = project.and_then(|it| self.state.defaults.projects.get(&it));
        crate::own::off_in(self.groups.off(), own.and_then(|it| it.browser))
    }

    /// Ends sessions that wanted to ask their provider again and then said nothing any more.
    fn end_stalled(&mut self) {
        let silent = |it: &Item| {
            let ItemKind::Retry(retry) = &it.kind else { return None };
            let wait = Duration::from_millis(retry.wait.unwrap_or(0));
            let open = self.sessions.get(&it.thread)?;
            (open.used.elapsed() >= wait + STALLED).then(|| (it.thread, retry.why.clone()))
        };
        let stalled: Vec<_> = self.state.open_items.values().filter_map(silent).collect();
        for (thread, why) in stalled {
            self.check(thread, Err(anyhow::anyhow!("{why}")));
        }
    }

    /// The thread's session, opened or continued if necessary.
    fn session(&mut self, id: ThreadId) -> Result<&mut dyn Session> {
        let crucible = self.crucible(id);
        let thread = self.state.threads.get(&id).context("this thread does not exist")?;
        // Nobody is told to use tools that are not there.
        let off = match &crucible {
            Some(_) => self.groups_off(thread.project),
            None => crate::own::GROUPS.map(str::to_owned).to_vec(),
        };
        let own = thread.branch.is_some();
        let port = own.then(|| crucible_agent::port::of(Path::new(&thread.workdir)));
        let mut spec = SessionSpec {
            thread: id.to_string(),
            workdir: PathBuf::from(&thread.workdir),
            native: thread.native.clone().filter(|_| !thread.lost),
            from: thread.from.clone().filter(|_| !thread.lost),
            model: thread.model.clone(),
            effort: thread.effort.clone(),
            extras: thread.extras.clone(),
            mode: thread.mode,
            off: self.servers_off(&thread.account, thread.project, Path::new(&thread.workdir)),
            crucible,
            servers: self.signing.fill(self.setups.ready(thread.project)),
            asks_to_compact: self.tuning.idle(&thread.account).unwrap_or(self.state.terms.idle)
                != crucible_proto::Idle::Never,
            goal: thread.goal.clone(),
            unsigned: self.state.repos.of(thread.project).1,
            note: crate::own::note(&off, self.state.repos.of(thread.project).1, port),
        };
        // A token was made new meanwhile, or a setting changed. That is no reason to stop what runs.
        let works = self.state.active_turn(id).is_some_and(|it| it.state != TurnState::Starting);
        if let Some(open) = self.sessions.get(&id).filter(|_| works) {
            spec.servers = open.spec.servers.clone();
            spec.unsigned = open.spec.unsigned;
        }
        let provider: Option<Arc<dyn Provider>> = self.providers.get(&thread.account).cloned();
        let off = self.tuning.off(&thread.account, thread.project);
        let lacks = self.tuning.lacks(&thread.account);
        if self.sessions.get(&id).is_some_and(|open| !open.spec.serves(&spec)) {
            self.close(id);
        }
        if !self.sessions.contains_key(&id) {
            let provider = provider.context("this account is not available")?;
            anyhow::ensure!(!off, "this account is switched off in the settings");
            if let Some(why) = lacks {
                anyhow::bail!(why);
            }
            anyhow::ensure!(!self.held.contains(&provider.account().provider), "this agent is being updated");
            self.instances += 1;
            let instance = self.instances;
            let (events, reports) = mpsc::channel(256);
            let session = provider.open(&spec, events)?;
            if let Some(pid) = session.pid() {
                self.leftovers.add(id, pid);
            }
            tokio::spawn(collect(id, instance, reports, self.inbox.clone(), self.attachments.clone()));
            self.sessions.insert(id, Open { instance, spec, session, used: Instant::now() });
        }
        let open = self.sessions.get_mut(&id).context("the session did not open")?;
        open.used = Instant::now();
        Ok(open.session.as_mut())
    }
}

/// Agents that listen themselves, for their own windows.
const AGENTS: [&str; 9] = ["agy", "claude", "codex", "fx", "grok", "kiro-cli", "muse", "opencode", "pi"];

pub async fn listening(thread: ThreadId) -> Answered {
    let look = move || crucible_running::listening((MARK, &thread.to_string()), &AGENTS);
    let found = tokio::task::spawn_blocking(look).await.map_err(anyhow::Error::from).flatten();
    let found = found.map_err(|error| Failure::new(FailureKind::Internal, format!("{error:#}")))?;
    let programs = found.into_iter().map(|it| Listening {
        pid: it.pid,
        name: it.name,
        ports: it.ports,
        since: it.since * 1000,
    });
    Ok(Reply::Listening { programs: programs.collect() })
}

pub async fn end_program(thread: ThreadId, pid: u32, since: Time) -> Answered {
    let end = move || crucible_running::end((MARK, &thread.to_string()), pid, since / 1000);
    let ended = tokio::task::spawn_blocking(end).await.map_err(anyhow::Error::from).flatten();
    match ended {
        Ok(true) => Ok(Reply::Done),
        Ok(false) => Err(Failure::from(Reason::NothingRuns)),
        Err(error) => Err(Failure::new(FailureKind::Internal, format!("{error:#}"))),
    }
}

/// A name for how the files are now. Every state has its own, so that none is lost if this is done more than once.
async fn unused(folder: &Path, thread: ThreadId) -> Result<Kept> {
    let mut at = now();
    while crucible_git::known(folder, &kept(thread, Kept::Restored { at })).await? {
        at += 1;
    }
    Ok(Kept::Restored { at })
}

/// Where a thread works, and the turn that is asked for.
struct Place {
    folder: PathBuf,
    /// What its own worktree branched off from.
    repository: Option<PathBuf>,
    base: Option<String>,
    turn: Option<AskedTurn>,
    /// A thread works in the folder right now.
    busy: bool,
    trusted: bool,
    /// Held while something in the folder changes or is kept, so that the next turn in there waits for it.
    keeping: Vec<Arc<Mutex<()>>>,
    /// Folders the user added to the project.
    tracked: Vec<TrackedFolder>,
}

struct Checkout {
    root: PathBuf,
    /// A thread works in there right now.
    busy: bool,
    keeping: Vec<Arc<Mutex<()>>>,
}

/// Where the pages of a repository are, and what another computer can clone it from.
async fn address(folder: &Path) -> (Option<String>, Option<String>) {
    let address = crucible_git::origin(folder).await.ok().flatten();
    let home = address.as_deref().and_then(crucible_forge::Remote::read);
    // A folder of this computer is nothing to another one, and the address may hold a password.
    let address = address.filter(|_| home.is_some()).map(|it| crucible_forge::without_login(&it));
    (home.map(|it| format!("{}/{}", it.host, it.path)), address)
}

async fn seen(place: &Place) -> Reply {
    use crate::forge::Seen;
    let seen = if place.folder.exists() { crate::forge::pull(&place.folder).await } else { Seen::Unknown };
    match seen {
        Seen::Pull(pull) => Reply::Pull { pull: Some(pull), missing: false },
        Seen::Missing => Reply::Pull { pull: None, missing: true },
        Seen::Unknown => Reply::Pull { pull: None, missing: false },
    }
}

struct AskedTurn {
    start: String,
    end: String,
    running: bool,
}

/// Stays the same while a folder is renamed or changed, but not if another one takes its place.
fn identity(folder: &Path) -> Option<String> {
    let found = std::fs::metadata(folder).ok()?;
    #[cfg(unix)]
    let number = std::os::unix::fs::MetadataExt::ino(&found);
    #[cfg(not(unix))]
    let number = 0;
    // Numbers are used again, and not every drive knows the time.
    let made = found.created().ok().and_then(|it| it.duration_since(UNIX_EPOCH).ok());
    Some(format!("{number}-{}", made.unwrap_or_default().as_nanos()))
}

impl Place {
    /// Another repository of the project, if it has this one.
    async fn within(self, path: String) -> Result<Self, Failure> {
        // No state of the others is kept with a turn, and a worktree has only the files of its own repository.
        if self.turn.is_some() || self.repository.is_some() {
            return Err(Reason::NotOffered.into());
        }
        let look = move || {
            let is_one = crate::tracked::has(&self.folder, &self.tracked, &path);
            is_one.then(|| Self { folder: path.into(), base: None, ..self })
        };
        let looked = tokio::task::spawn_blocking(look).await;
        let looked = looked.map_err(|error| Failure::new(FailureKind::Internal, error.to_string()))?;
        looked.ok_or_else(|| Reason::NoFolder.into())
    }

    /// What the next turn waits for, if Git may run the project's hooks.
    fn allowed(&self) -> Result<Vec<Arc<Mutex<()>>>, Failure> {
        if !self.trusted {
            return Err(Failure::from(Reason::Untrusted));
        }
        if !self.folder.exists() {
            return Err(Failure::from(Reason::NoFolder));
        }
        Ok(self.keeping.clone())
    }

    async fn outgoing(&self) -> Result<Option<Outgoing>> {
        if !self.folder.exists() {
            return Ok(None);
        }
        let Some(found) = crucible_git::leaving(&self.folder, self.base.as_deref()).await? else {
            return Ok(None);
        };
        let crucible_git::Leaving { branch, outgoing: found, beyond, origin } = found;
        let commit =
            |it: crucible_git::Commit| Commit { id: it.id, title: it.title, credits_agent: it.credits_agent };
        let (onto, beyond) = beyond.map_or((None, Vec::new()), |(onto, commits)| (Some(onto), commits));
        Ok(Some(Outgoing {
            branch,
            fresh: found.fresh,
            uncommitted: found.uncommitted,
            commits: found.commits.into_iter().map(commit).collect(),
            remote: found.remote,
            upstream: found.upstream,
            behind: found.behind,
            onto,
            beyond: beyond.into_iter().map(commit).collect(),
            large: found.large.into_iter().map(|(path, bytes)| LargeFile { path, bytes }).collect(),
            pushed_large: found
                .pushed_large
                .into_iter()
                .map(|(path, bytes)| LargeFile { path, bytes })
                .collect(),
            guarded: None,
            github: origin.is_some_and(|it| crucible_forge::is_github(&it)),
        }))
    }

    async fn changes_since(&self, name: &str) -> Result<Option<crucible_git::Changes>> {
        let folder = &self.folder;
        if !folder.exists() || !crucible_git::known(folder, name).await? {
            return Ok(None);
        }
        crucible_git::changes(folder, name, LONGEST_PATCH, false).await.map(Some)
    }

    async fn changes(
        &self,
        span: &Span,
        ignore_space: bool,
        against: Option<&str>,
    ) -> Result<Option<crucible_git::Changes>> {
        let folder = &self.folder;
        if !folder.exists() {
            return Ok(None);
        }
        if let Some(AskedTurn { start, end, running }) = &self.turn {
            // Whoever hears that it is over may ask before its end is kept.
            for it in self.keeping.iter().filter(|_| !running) {
                drop(it.lock().await);
            }
            return if !crucible_git::known(folder, start).await? {
                Ok(None)
            } else {
                let end = crucible_git::known(folder, end).await?.then_some(end.as_str());
                if end.is_none() && !running {
                    return Ok(None);
                }
                crucible_git::changes_of_turn(folder, start, end, LONGEST_PATCH, ignore_space).await.map(Some)
            };
        }
        // What follows needs a commit.
        if !crucible_git::has_commit(folder).await? {
            return Ok(None);
        }
        if let Span::Commit { id } = span {
            return crucible_git::changes_of(folder, id, None, LONGEST_PATCH, ignore_space).await;
        }
        let since = if *span == Span::Uncommitted { "HEAD".into() } else { self.base(against).await?.commit };
        crucible_git::changes(folder, &since, LONGEST_PATCH, ignore_space).await.map(Some)
    }

    /// Where the thread's changes are counted from.
    async fn base(&self, against: Option<&str>) -> Result<crucible_git::Base> {
        let start = self.base.as_deref();
        crucible_git::base(&self.folder, self.repository.as_deref(), start, against).await
    }
}

/// The reference for a state that was kept.
fn kept(thread: ThreadId, state: Kept) -> String {
    match state {
        Kept::Before { turn } => checkpoint(thread, turn, "start"),
        Kept::Restored { at } => format!("{PREFIX}{thread}/restored/{at}"),
        Kept::Committed => "HEAD".into(),
    }
}

/// How a thread's folder looked when a turn began or ended.
fn checkpoint(thread: ThreadId, turn: TurnId, moment: &str) -> String {
    format!("{PREFIX}{thread}/{turn}/{moment}")
}

/// Tells the turn what happens while its worktree is made ready.
pub struct Report {
    inbox: mpsc::Sender<Message>,
    thread: ThreadId,
    turn: TurnId,
}

impl Report {
    pub async fn say(&self, event: ProviderEvent) {
        let Self { inbox, thread, turn } = self;
        let _ = inbox.send(Message::Preparing { thread: *thread, turn: *turn, event }).await;
    }
}

struct Worktree {
    repository: PathBuf,
    folder: PathBuf,
    branch: String,
    base: Option<String>,
    /// The checkpoint it starts with instead.
    origin: Option<String>,
    /// What the user agreed to.
    setup: Option<WorktreeSetup>,
    /// A new one starts at what the server has.
    remote: bool,
    submodules: Submodules,
    /// What runs in a new one besides, if a thread works there.
    begins: Option<Begins>,
}

/// What may be lost with a worktree.
#[derive(Clone, Copy, Debug)]
enum Lose {
    Nothing,
    /// All but what matters to the user.
    Unless(Keeping),
    Anything,
}

fn keeping(keep: Keep) -> Keeping {
    match keep {
        Keep::Any => Keeping::Any,
        Keep::Changes => Keeping::Changes,
        Keep::Tracked => Keeping::Tracked,
    }
}

async fn size_of(folder: &Path) -> Result<u64, Failure> {
    let folder = folder.to_owned();
    let size = tokio::task::spawn_blocking(move || crucible_disk::size(&folder)).await;
    Ok(size.map_err(|error| Failure::new(FailureKind::Internal, error.to_string()))?.bytes)
}

impl Worktree {
    fn made(&self) -> bool {
        self.folder.exists() && !crucible_git::half_made(&self.folder)
    }

    /// Makes it, and makes it ready. What failed or was stopped there begins again the next time.
    async fn prepare(&self, placing: &Mutex<()>, report: &Report, stop: &Notify) -> Result<()> {
        let start = if self.made() { None } else { self.start().await };
        {
            let _held = placing.lock().await;
            if !self.made() {
                self.make(start.as_deref()).await?;
                setup::begin(&self.folder)?;
            }
        }
        if setup::is_pending(&self.folder) {
            setup::submodules(&self.folder, self.submodules, report, stop).await?;
            setup::run(&self.repository, &self.folder, self.setup.as_ref(), report, stop).await?;
            if let Some(begins) = &self.begins {
                begins.first(&self.repository, &self.folder, report, stop).await?;
            }
            setup::finish(&self.folder);
            if let Some(begins) = &self.begins {
                begins.beside(&self.repository, &self.folder);
            }
        }
        Ok(())
    }

    /// Gets ready for a thread that comes from another folder, with what is not committed there if it is given.
    /// Says what it is on, because one that was there before may be on another branch by now. Without changes, a
    /// new one is only made once there is work for it.
    async fn receive(&self, from: Option<&Path>) -> Result<String> {
        let new = !self.made();
        if let Some(from) = from {
            if new {
                self.make(None).await?;
                setup::begin(&self.folder)?;
            }
            if let Err(error) = crucible_git::carry(from, &self.folder).await {
                // Nobody has worked in there.
                if new
                    && let Err(error) =
                        crucible_git::remove_worktree(&self.repository, &self.folder, false).await
                {
                    log::warn!("a worktree that nobody needs stays: {error:#}");
                }
                return Err(error);
            }
        }
        let found = if new { None } else { crucible_git::repository(&self.folder).await? };
        Ok(found.and_then(|it| it.branch).unwrap_or_else(|| self.branch.clone()))
    }

    /// Removes it, or says what would be lost.
    async fn remove(&self, lose: Lose) -> Result<Vec<String>> {
        let Self { repository, folder, setup, .. } = self;
        // The cleanup takes a moment, and may leave something itself.
        for cleaned in [false, true] {
            let keeping = match lose {
                Lose::Nothing => Some(None),
                Lose::Unless(keeping) => Some(Some(keeping)),
                Lose::Anything => None,
            };
            if let Some(keeping) = keeping {
                let unsaved = setup::unsaved(repository, folder, setup.as_ref(), keeping).await?;
                if !unsaved.is_empty() {
                    return Ok(unsaved);
                }
            }
            if !cleaned {
                setup::clean_up(repository, folder, setup.as_ref()).await;
            }
        }
        setup::remove_copies(repository, folder, setup.as_ref());
        crucible_git::remove_worktree(repository, folder, !matches!(lose, Lose::Nothing)).await
    }

    /// The commit a new one starts at, if the server has it. Asking takes a moment.
    async fn start(&self) -> Option<String> {
        let known = crucible_git::has_branch(&self.repository, &self.branch).await.unwrap_or(true);
        if !self.remote || self.origin.is_some() || known || self.pushed().await.is_some() {
            return None;
        }
        let tip = crucible_git::server_tip(&self.repository, self.base.as_deref()).await;
        tip.inspect_err(|error| log::info!("a worktree starts at what is here: {error:#}")).ok().flatten()
    }

    /// Where its branch was last seen on a server. New ones get a name that none there has, so it is this one.
    async fn pushed(&self) -> Option<String> {
        crucible_git::pushed(&self.repository, &self.branch).await.ok().flatten()
    }

    async fn make(&self, start: Option<&str>) -> Result<()> {
        if self.made() {
            return Ok(());
        }
        let Self { repository, folder, branch, base, origin, .. } = self;
        let known = crucible_git::has_branch(repository, branch).await?;
        // Someone may have deleted the branch here, but not the work on it.
        let pushed = if known { None } else { self.pushed().await };
        match (&pushed, origin) {
            (None, Some(origin)) => crucible_git::add_worktree_from(repository, folder, branch, origin).await,
            _ => {
                let start = pushed.as_deref().or(start).or(base.as_deref());
                crucible_git::add_worktree(repository, folder, branch, start).await
            }
        }
    }
}

/// Passes a session's events on and joins text that arrives in quick succession.
async fn collect(
    thread: ThreadId,
    instance: u64,
    mut reports: mpsc::Receiver<ProviderEvent>,
    inbox: mpsc::Sender<Message>,
    attachments: Attachments,
) {
    let mut held: Option<(ItemId, String)> = None;
    // What each tool call gave back, as it may be told of again.
    let mut images: HashMap<String, Vec<Attachment>> = HashMap::new();
    let mut since = Instant::now();
    loop {
        let next = match &held {
            Some(_) => tokio::time::timeout_at(since + COLLECT, reports.recv()).await,
            None => Ok(reports.recv().await),
        };
        if let (Some((id, text)), Ok(Some(ProviderEvent::Append { id: more, text: added }))) =
            (&mut held, &next)
            && id == more
        {
            text.push_str(added);
            continue;
        }
        if let Some((id, text)) = held.take() {
            let event = ProviderEvent::Append { id, text };
            if inbox.send(Message::Provider { thread, instance, event }).await.is_err() {
                return;
            }
        }
        match next {
            Ok(Some(ProviderEvent::Append { id, text })) => {
                held = Some((id, text));
                since = Instant::now();
            }
            Ok(Some(ProviderEvent::Pictures { call, all })) => {
                let mut kept = Vec::new();
                for (at, picture) in all.into_iter().enumerate() {
                    let name = format!("image-{}", at + 1);
                    if let Ok(Reply::Attached { attachment }) =
                        attachments.keep(name, picture.0, false, false).await
                    {
                        kept.push(attachment);
                    }
                }
                images.insert(call, kept);
            }
            Ok(Some(mut event)) => {
                if let ProviderEvent::Item { kind: ItemKind::Tool(tool), .. } = &mut event
                    && let Some(kept) = images.get(&tool.call)
                {
                    tool.images.clone_from(kept);
                }
                if inbox.send(Message::Provider { thread, instance, event }).await.is_err() {
                    return;
                }
            }
            Ok(None) => return,
            Err(_) => {}
        }
    }
}

fn tracked(it: crucible_git::Tracking) -> crucible_proto::Tracking {
    crucible_proto::Tracking { branch: it.branch, upstream: it.upstream, ahead: it.ahead, behind: it.behind }
}

mod agents;
mod commit;
mod comparing;
mod forging;
mod publish;
mod scripts;
mod secrets;
mod threads;
mod troubles;
mod underway;
mod wanted;
mod wishes;
pub use commit::Part;
mod guides;
mod handover;
mod keeping;
mod linking;
mod past;
mod projects;
#[cfg(test)]
mod tests;
mod writing;

/// What is changed of the MCP servers set up in Crucible.
pub enum McpChange {
    Set(Box<crucible_proto::McpSetup>),
    Remove(String, Option<ProjectId>),
}

pub enum TemplateChange {
    Set(Box<crucible_proto::TeamTemplate>),
    Remove(String, Option<ProjectId>),
}
