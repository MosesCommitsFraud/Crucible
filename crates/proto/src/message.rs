//! Control messages after the handshake.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::Time;
use crate::acp::{AcpListed, AcpSource};
use crate::action::ProjectAction;
use crate::blob::Blob;
use crate::generators::Generator;
use crate::guides::GuideNow;
use crate::hosts::HostSeen;
use crate::ids::{CommandId, HandoverId, ItemId, ProjectId, RequestId, TerminalId, ThreadId};
use crate::issues::IssueQuery;
use crate::machine::{Desktop, Machine, MachineAct, MachineNow, MachineSeen, WayIn};
use crate::model::{
    Account, AccountSetup, AgentSession, AgentSessions, Attachment, Blamed, Branched, Broken, Changes,
    ClassModel, Cloning, Command, Compared, Content, Conversation, Discussing, Elsewhere, Event, Files,
    Folder, Found, FoundSetup, HostKey, Install, Issue, IssueAct, IssueDetail, IssueTemplate, Kept,
    KnownProject, LimitReset, LineRemark, Listening, Load, Local, Logged, McpFound, McpSetup, McpState,
    McpTrouble, Measured, MergeAct, Merging, ModelAct, ModelClass, Named, Notice, NoticeAct, Outgoing,
    Overview, Parcel, Plugin, Prices, Program, ProjectFolder, Pull, PullAct, PullArtifacts, PullDetail,
    PullEdit, PullOptions, QuotaSource, Release, ReleaseDetail, ReleaseDraft, Repository, Run, RunAct,
    RunDetail, Said, Section, Server, SignedIn, Skill, Span, Spent, Step, Strictly, Suggest, Suggested,
    TaskLink, Team, TeamTemplate, Terminal, TerminalPlace, ToolLeave, Touched, TrackedFolder, Tracking,
    Underway, Upkeep, Verdict, VmAct, Vms, WorktreeSetup,
};
use crate::model::{BrowserAct, BrowserTab};
use crate::model::{FilePart, IgnoredFile};
use crate::model::{ForgeHost, GithubYear, Publish, Published};
use crate::profiles::Cookies;
use crate::pulls::PullQuery;
use crate::secrets::{SecretReference, SecretStore, SecretStoreChange};
use crate::writing::{Writing, WritingNow};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ClientMessage {
    /// Repeated in the response.
    pub id: u64,
    #[serde(flatten)]
    pub call: Call,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "call", rename_all = "snake_case")]
pub enum Call {
    /// Changes something. Safe to repeat with the same id and content.
    Run {
        command: CommandId,
        body: Command,
    },
    /// Starts the event stream: with a snapshot, or with the events after `after` if the daemon still has
    /// them.
    Subscribe {
        #[serde(default)]
        after: Option<u64>,
    },
    Conversation {
        thread: ThreadId,
        /// Leaves out what makes it long, see [`Conversation::left_out`]. An older daemon sends all of it.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        short: bool,
        /// Only as much as fills one part: its end, or what is before this place, see [`Conversation::earlier`]. An
        /// older daemon sends all of it.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        parts: bool,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        before: Option<u64>,
    },
    /// All that a tool gave back. Answered with [`Reply::Output`].
    Output {
        thread: ThreadId,
        item: ItemId,
    },
    Accounts,
    /// Looks again for versions, logins and models, then answers like [`Call::Accounts`].
    CheckAccounts,
    /// Asks the agents that can say so how much of their limits is left, then answers like [`Call::Accounts`].
    CheckLimits,
    /// Uses up one of the [`ResetCredits`](crate::ResetCredits) of an account, which nobody can undo. Answered with
    /// [`Reply::LimitsReset`].
    ResetLimits {
        account: String,
    },
    /// Another account of the same provider. It still has to be signed in. Without a name it gets a number.
    AddAccount {
        provider: String,
        #[serde(default)]
        name: String,
        /// Its id from now on. It gets one if this is empty.
        #[serde(default, skip_serializing_if = "String::is_empty")]
        account: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        setup: Option<Box<AccountSetup>>,
        /// Where the agent is from, with [`ACP`](crate::ACP) as the provider.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        acp: Option<AcpSource>,
    },
    /// Agents that can be added from the registry of those that speak the Agent Client Protocol, the best match first.
    /// Answered with [`Reply::AcpAgents`].
    AcpAgents {
        #[serde(default)]
        query: String,
    },
    /// Fetches one of them, so that it can start. Answered with [`Reply::AcpAgents`], which has only that one.
    FetchAcp {
        agent: String,
    },
    /// An empty name gives the agent's own login its usual one back. Answers like [`Call::CheckAccounts`].
    RenameAccount {
        account: String,
        name: String,
    },
    /// Looks at the account again with this, then answers like [`Call::Accounts`].
    SetUpAccount {
        account: String,
        setup: AccountSetup,
    },
    /// How the programs of the agents are looked after. Answered with [`Reply::Upkeep`].
    Upkeep,
    /// Changes that. Answered with [`Reply::Upkeep`].
    SetUpkeep {
        upkeep: Upkeep,
    },
    /// What the user says models cost. Answered with [`Reply::Prices`].
    Prices,
    /// Changes that, for what was used before as well. Answered with [`Reply::Prices`].
    SetPrices {
        prices: Prices,
    },
    /// The servers that say what is left of quotas. With `read` all of them are asked first. Answered with
    /// [`Reply::Quotas`], as all calls about them.
    Quotas {
        #[serde(default)]
        read: bool,
    },
    /// Takes the place of the one with the same address, and asks it.
    AddQuota {
        #[serde(default)]
        label: String,
        url: String,
        /// May be empty.
        #[serde(default)]
        token: String,
        /// Where the token is read from instead.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        token_from: Option<SecretReference>,
    },
    RemoveQuota {
        source: String,
    },
    /// Ends what works with the account and has its program forget the login. Answers like
    /// [`Call::CheckAccounts`].
    SignOutAccount {
        account: String,
    },
    /// With its login and what the provider's program remembers. Refused while threads need it.
    RemoveAccount {
        account: String,
    },
    /// Whether the project is in a Git repository, and on which branch.
    Repository {
        project: ProjectId,
    },
    /// The repositories that belong to the project besides its own folder. Answered with [`Reply::ProjectFolders`].
    ProjectFolders {
        project: ProjectId,
        /// Also what each can be cloned from.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        addresses: bool,
    },
    /// Asks the same about another repository of the thread's project: what changed, and to commit, push and open
    /// pull requests there. `repository` is the path of one of [`Reply::ProjectFolders`].
    Within {
        repository: String,
        ask: Box<Call>,
    },
    /// Makes a repository of the project's folder. Answered with [`Reply::Repository`].
    InitRepository {
        project: ProjectId,
    },
    /// Checks out one of the [`Repository::branches`] in the project's folder, or makes a new one there with
    /// `create`. Answered with [`Reply::Repository`].
    Switch {
        project: ProjectId,
        branch: String,
        #[serde(default)]
        create: bool,
    },
    /// What a thread changed, committed or not: in its own worktree since it branched off, in the project's folder
    /// beyond the usual branch of its server, or without one since the last commit. Others who work in the same
    /// folder are in there too. With `span`, only a part of it.
    Changes {
        thread: ThreadId,
        #[serde(default)]
        span: Span,
        /// Lines that differ only in spaces count as the same.
        #[serde(default)]
        ignore_space: bool,
        /// Everything is counted from what the thread has in common with this one of the
        /// [`Repository::branches`] instead.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        against: Option<String>,
    },
    /// What [`Call::Changes`] compares, and which turns and commits can be looked at by themselves. Answered with
    /// [`Reply::Compared`].
    Compared {
        thread: ThreadId,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        against: Option<String>,
    },
    /// How the files of a thread differ now from a state that was kept. Going back to it undoes this.
    ChangesSince {
        thread: ThreadId,
        since: Kept,
    },
    /// Brings the files in the thread's own worktree back to a state that was kept. Its commits and the
    /// conversation stay as they are, and so do ignored files. Refused while a thread works in there.
    Restore {
        thread: ThreadId,
        to: Kept,
    },
    /// Brings only these files in the thread's folder back to how they were since then, or without `since`, to
    /// where [`Call::Changes`] starts. The paths are those in the patch. Answered like [`Call::Restore`], and the
    /// same call with that state brings them back again. Refused while a thread works in there.
    ///
    /// With `section`, only that part of the one file goes back. Refused if it is not there any more.
    Discard {
        thread: ThreadId,
        #[serde(default)]
        since: Option<Kept>,
        paths: Vec<String>,
        #[serde(default)]
        section: Option<Section>,
        /// As in [`Call::Changes`].
        #[serde(default, skip_serializing_if = "Option::is_none")]
        against: Option<String>,
    },
    /// What of a thread's folder is not committed or not on the server yet.
    Outgoing {
        thread: ThreadId,
        /// Asks the server first what is new there. One that does not answer is no failure.
        #[serde(default)]
        fetch: bool,
    },
    /// Takes what the server has for the thread's branch, if nothing here is in its way. Answered with
    /// [`Reply::CaughtUp`].
    CatchUp {
        thread: ThreadId,
    },
    /// The servers a repository can be put on. Answered with [`Reply::ForgeHosts`].
    ForgeHosts,
    /// What whoever is signed in did on GitHub during the last year. Answered with [`Reply::GithubYear`].
    GithubYear,
    /// Makes a repository on a server and puts the thread's branch there. Answered with [`Reply::Published`].
    Publish {
        thread: ThreadId,
        publish: Publish,
    },
    /// The same with the folder of a project. Without a commit there is nothing to put there yet, and the repository
    /// only learns its server.
    PublishProject {
        project: ProjectId,
        publish: Publish,
    },
    /// The pull request of the branch the thread's folder is on. Asks the forge through its own program.
    Pull {
        thread: ThreadId,
    },
    /// The pull requests of a project's repository that wait, or with `ended` those that do not any more, what
    /// changed last first.
    Pulls {
        project: ProjectId,
        #[serde(default)]
        ended: bool,
        /// Those that fit this instead, whether they wait or not.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        search: Option<Box<PullQuery>>,
        /// How many at most.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        most: Option<u16>,
    },
    PullDetail {
        project: ProjectId,
        number: u64,
    },
    /// How the project's branch stands to the server's, after asking the server what is new with `fetch`.
    Tracking {
        project: ProjectId,
        #[serde(default)]
        fetch: bool,
    },
    /// Takes what the server has and gives it what it lacks, only ever forward. Answered with
    /// [`Reply::Tracking`].
    Sync {
        project: ProjectId,
    },
    /// The notifications of the forge for the user, the newest first. Without `all` only the unread ones.
    Inbox {
        #[serde(default)]
        all: bool,
        /// Only those about what the user takes part in.
        #[serde(default)]
        participating: bool,
    },
    /// Answered with [`Reply::Done`].
    ActOnNotice {
        /// [`Notice::id`](crate::Notice::id).
        notice: String,
        act: NoticeAct,
    },
    /// Issues of the project on its forge. `query` says which, or else `closed` and `search`, which is in the forge's
    /// own words.
    Issues {
        project: ProjectId,
        #[serde(default)]
        closed: bool,
        #[serde(default)]
        search: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        query: Option<Box<IssueQuery>>,
        /// How many at most.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        most: Option<u16>,
    },
    IssueDetail {
        project: ProjectId,
        number: u64,
    },
    /// Read from the project's folder.
    IssueTemplates {
        project: ProjectId,
    },
    /// Answered with [`Reply::Issue`].
    CreateIssue {
        project: ProjectId,
        title: String,
        #[serde(default)]
        body: String,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        labels: Vec<String>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        assignees: Vec<String>,
    },
    /// Answered with [`Reply::Done`].
    ActOnIssue {
        project: ProjectId,
        number: u64,
        act: IssueAct,
    },
    /// The releases of the project on its forge, the newest first.
    Releases {
        project: ProjectId,
    },
    /// The last runs of the workflows of the project's repository, the newest first.
    Runs {
        project: ProjectId,
    },
    RunDetail {
        project: ProjectId,
        run: u64,
    },
    /// Answered with [`Reply::Done`].
    ActOnRun {
        project: ProjectId,
        run: u64,
        act: RunAct,
    },
    ReleaseDetail {
        project: ProjectId,
        tag: String,
    },
    /// Makes a release, or with `was` changes the one of that tag. Answered with [`Reply::Done`].
    SaveRelease {
        project: ProjectId,
        #[serde(default)]
        was: Option<String>,
        release: ReleaseDraft,
    },
    /// Deletes the release, and keeps its tag. Answered with [`Reply::Done`].
    DeleteRelease {
        project: ProjectId,
        tag: String,
    },
    /// What the forge would write about a release of `tag`: the pull requests since the one before.
    ReleaseNotes {
        project: ProjectId,
        tag: String,
        #[serde(default)]
        target: String,
    },
    /// The branches and tags of the project.
    Names {
        project: ProjectId,
    },
    /// The files of the project as a branch, tag or commit has them, read without checking anything out.
    FilesAt {
        project: ProjectId,
        at: String,
    },
    /// What one of [`Call::FilesAt`] holds, in the commit that it named.
    FileAt {
        project: ProjectId,
        commit: String,
        path: String,
        /// The pull request that the commit is of. It is fetched if it is not here.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pull: Option<u64>,
    },
    /// What a pull request changes. Answered with [`Reply::Changes`].
    PullDiff {
        project: ProjectId,
        number: u64,
        /// Only what this commit of it changes.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        commit: Option<String>,
    },
    /// Answered with [`Reply::Done`].
    ActOnPull {
        project: ProjectId,
        number: u64,
        act: PullAct,
    },
    /// Brings the branch of a pull request here to be worked on, and with `switch` checks it out in the project's
    /// folder. Answered with [`Reply::PullBranch`].
    TakePull {
        project: ProjectId,
        number: u64,
        #[serde(default)]
        switch: bool,
    },
    /// The newest commits of what is checked out in the project's folder. Answered with [`Reply::History`].
    History {
        project: ProjectId,
        /// Only those that changed this file, under any of its names.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        file: Option<String>,
    },
    /// The newest commits of all branches of the project's repository, and how each branch stands to the usual one.
    /// Answered with [`Reply::Graph`].
    Graph {
        project: ProjectId,
        /// How many commits. The daemon knows how many are usual, and how many there are at most.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        most: Option<u16>,
        /// Also counts the lines that each branch changes, which takes longer.
        #[serde(default)]
        lines: bool,
    },
    /// Which commit last changed each line of a file in the project's folder. Answered with [`Reply::Blame`].
    Blame {
        project: ProjectId,
        file: String,
    },
    /// The newest steps of the branch in the project's folder. Answered with [`Reply::Steps`].
    Steps {
        project: ProjectId,
    },
    /// Moves that branch back to a commit it was at, keeping what is not committed.
    GoBack {
        project: ProjectId,
        to: String,
    },
    /// What one commit in the project's folder changed. Answered with [`Reply::Changes`].
    CommitDiff {
        project: ProjectId,
        commit: String,
        /// Compared to this commit, instead of the one before it.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        since: Option<String>,
    },
    /// Sends a review of the pull request as of its commit `head`. Answered with [`Reply::Done`].
    ReviewPull {
        project: ProjectId,
        number: u64,
        head: String,
        verdict: Verdict,
        #[serde(default)]
        body: String,
        #[serde(default)]
        remarks: Vec<LineRemark>,
    },
    /// Who and what a pull request of the project's repository can be given.
    PullOptions {
        project: ProjectId,
    },
    /// Looks on the forge for what the user is writing about. Answered with [`Reply::Suggested`].
    Suggest {
        project: ProjectId,
        what: Suggest,
        /// The first ones without any.
        words: String,
    },
    /// Answered with [`Reply::Done`].
    EditPull {
        project: ProjectId,
        number: u64,
        edit: PullEdit,
    },
    /// Merges a pull request of the project if `head` is still its last commit, or lets it be merged by itself, or
    /// brings its branch up to date. Answered with [`Reply::Done`].
    MergeOnPage {
        project: ProjectId,
        number: u64,
        head: String,
        act: MergeAct,
    },
    /// The pull requests of the project that are merged one after another. Answered with [`Reply::MergeQueue`].
    MergeQueue {
        project: ProjectId,
    },
    /// Changes that. Answered with [`Reply::MergeQueue`], as it is then.
    ActOnQueue {
        project: ProjectId,
        act: crate::queue::QueueAct,
    },
    /// Answers a discussion on lines of a pull request, or settles or reopens it. Answered with [`Reply::Done`].
    Discuss {
        project: ProjectId,
        discussion: String,
        act: Discussing,
    },
    /// What a check of GitHub Actions wrote, by the address of its job. Of a failed one only its failed steps.
    CheckLog {
        project: ProjectId,
        url: String,
    },
    /// What was put beside a pull request for its commit `head`, a few at a time. The first page is 1.
    PullArtifacts {
        project: ProjectId,
        number: u64,
        head: String,
        page: u32,
    },
    /// Pushes the branch of the thread's folder and opens a pull request for it.
    OpenPull {
        thread: ThreadId,
        title: String,
        #[serde(default)]
        body: String,
        #[serde(default)]
        draft: bool,
        /// A title or a description that is empty is written from what the branch changes.
        #[serde(default)]
        write: bool,
    },
    /// A draft is ready for others to look at.
    ReadyPull {
        thread: ThreadId,
        number: u64,
    },
    /// Merges the pull request if `head` is still its last commit.
    MergePull {
        thread: ThreadId,
        number: u64,
        head: String,
        how: Merging,
    },
    /// Commits everything in the thread's folder that is not ignored, with the user as the only author. Refused
    /// while a thread works in there.
    Commit {
        thread: ThreadId,
        message: String,
        /// An empty message is written from what changed.
        #[serde(default)]
        write: bool,
    },
    /// The files of the thread's folder that a commit would take.
    Uncommitted {
        thread: ThreadId,
    },
    /// What the commit or push of a thread that is under way is at. Answered with [`Reply::Underway`].
    Underway {
        thread: ThreadId,
    },
    /// Like [`Call::Commit`], but only these files, or on a branch of its own.
    CommitPart {
        thread: ThreadId,
        message: String,
        #[serde(default)]
        write: bool,
        /// `None` takes all of them.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        paths: Option<Vec<String>>,
        /// First makes a branch that is named after the message and goes there.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        apart: bool,
    },
    /// Pushes the branch of the thread's folder, never by force. Refused if a commit names an agent as an author.
    Push {
        thread: ThreadId,
    },
    /// Removes the thread's own worktree and keeps its branch. The next message makes it again.
    RemoveWorktree {
        thread: ThreadId,
        /// Also if something in it is not saved. Only after the user saw what that is.
        #[serde(default)]
        discard: bool,
    },
    /// Draws a page of a conversation as wide as it is shown. `path` is that of its [`crate::HtmlPage`], and
    /// `colors` are values of CSS by the names that pages know them by.
    DrawPage {
        path: String,
        width: u32,
        #[serde(default)]
        colors: BTreeMap<String, String>,
        #[serde(default)]
        dark: bool,
        /// It is a file of the user, with its full path, and drawn like any browser shows it.
        #[serde(default)]
        file: bool,
    },
    /// How the project's file says that new worktrees are made ready.
    WorktreeSetup {
        project: ProjectId,
    },
    /// The actions that the project offers in a file of its own. None of them does anything until the user has taken
    /// it over. Answered with [`Reply::DeclaredActions`].
    DeclaredActions {
        project: ProjectId,
    },
    /// Writes that file, and lets it run. Refused if the project is not trusted.
    SaveWorktreeSetup {
        project: ProjectId,
        setup: WorktreeSetup,
    },
    /// The programs of a thread that listen for connections right now.
    Listening {
        thread: ThreadId,
    },
    /// The end of what a command in the background wrote to its file.
    Written {
        thread: ThreadId,
        task: String,
    },
    /// Ends one of them. Refused if it is another one by now.
    EndProgram {
        thread: ThreadId,
        pid: u32,
        since: Time,
    },
    /// Folders the installed agents have worked in. Only the beginning of each conversation is read for it.
    KnownProjects,
    /// Makes settled threads of the conversations that the agents had in this project lately.
    BringThreads {
        project: ProjectId,
    },
    /// The sessions that this account's agent keeps for the project's folder. `after` is where the last answer
    /// ended. Answered with [`Reply::AgentSessions`].
    AgentSessions {
        account: String,
        project: ProjectId,
        #[serde(default)]
        after: Option<String>,
    },
    /// Makes a thread of one of them. Answered with [`Reply::Brought`], without a thread if there was one already.
    BringSession {
        account: String,
        project: ProjectId,
        session: AgentSession,
    },
    /// Has the agent delete one of them for good. Refused where a thread goes on with it.
    ForgetSession {
        account: String,
        project: ProjectId,
        session: String,
    },
    /// Whether the repository at this address could be cloned. Its server is asked, with the user's own login.
    ReachRepository {
        address: String,
    },
    /// The folders in this one, or in the home folder if it is empty. For whoever sits at another computer.
    Folder {
        path: String,
    },
    /// The skills this account's agent last reported for the project, or for threads without one.
    Skills {
        account: String,
        #[serde(default)]
        project: Option<ProjectId>,
    },
    /// Switches an MCP server of an account on or off for the sessions that start from now on. Answered with
    /// [`Reply::Done`].
    SwitchServer {
        account: String,
        name: String,
        on: bool,
    },
    /// The groups of Crucible's own tools that are switched off. Answered with [`Reply::ToolGroups`].
    ToolGroups,
    /// Lets the agents ask again before they use these tools. Answered with [`Reply::ToolGroups`].
    RevokeTools {
        leaves: Vec<ToolLeave>,
    },
    /// Hides a group of Crucible's own tools from the agents and refuses it, or gives it back.
    SwitchToolGroup {
        group: String,
        on: bool,
    },
    /// Which thread gave a task to which. Answered with [`Reply::Tasks`].
    Tasks,
    /// Whether the agent of the thread may ask an advisor. Answered with [`Reply::Tasks`].
    Advised {
        thread: ThreadId,
        on: bool,
    },
    /// The accounts whose subagents are limited. Answered with [`Reply::AccountTasks`].
    AccountTasks,
    /// Which models are in which class. Answered with [`Reply::ModelClasses`].
    ModelClasses,
    /// How short texts are written. Answered with [`Reply::Writing`].
    Writing,
    /// Changes that, for all of it. Answered with [`Reply::Writing`].
    SetWriting {
        writing: Writing,
    },
    /// Asks the service for its models, and keeps it if it answers. Answered with [`Reply::Writing`].
    KeepGenerator {
        generator: Generator,
    },
    /// Asks it for its models again. Answered with [`Reply::Writing`].
    LookAtGenerator {
        generator: String,
    },
    /// Answered with [`Reply::Writing`].
    SwitchGenerator {
        generator: String,
        on: bool,
    },
    /// Forgets it with its key. Answered with [`Reply::Writing`].
    RemoveGenerator {
        generator: String,
    },
    /// Has the model say something short, since some services name their models to everyone. Answered with
    /// [`Reply::Done`].
    TryGenerator {
        generator: String,
        model: String,
    },
    /// Writes the title of a thread anew. Answered with [`Reply::Done`] once it is there.
    WriteTitle {
        thread: ThreadId,
    },
    /// The guide through the changes of the pull request at this address. Answered with [`Reply::Guide`].
    Guide {
        url: String,
    },
    /// Has an agent write one for a pull request of the project, which takes minutes. Answered with
    /// [`Reply::Guide`] once it began.
    WriteGuide {
        project: ProjectId,
        number: u64,
    },
    /// The MCP servers set up in Crucible. Answered with [`Reply::McpSetups`], as all calls about them.
    McpSetups,
    /// How the user stands with the MCP servers over HTTP. With `fresh`, all of them are asked again. Answered with
    /// [`Reply::McpStates`], as signing in and out.
    McpStates {
        fresh: bool,
    },
    /// Answered with [`Reply::McpPage`], the page where the user says yes.
    McpSignIn {
        name: String,
        project: Option<ProjectId>,
    },
    /// With the address the browser ended at.
    McpSignedIn {
        name: String,
        project: Option<ProjectId>,
        address: String,
    },
    McpSignOut {
        name: String,
        project: Option<ProjectId>,
    },
    /// The MCP servers that the agents have in their own settings. Answered with [`Reply::McpFound`].
    McpFound,
    /// The MCP servers that do not work for an agent. Answered with [`Reply::McpTroubles`].
    McpTroubles,
    /// Keeps a server of the agents' own settings from every session that starts from now on, or lets it in again.
    /// Answered with [`Reply::McpTroubles`].
    BarServer {
        name: String,
        barred: bool,
    },
    /// Adds the server, or replaces the one of the same name for the same project.
    SetUpMcp {
        server: McpSetup,
    },
    RemoveMcp {
        name: String,
        #[serde(default)]
        project: Option<ProjectId>,
    },
    /// The accounts of a password manager that settings may read from, after a change if there is one. Answered with
    /// [`Reply::SecretStores`].
    SecretStores {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        change: Option<SecretStoreChange>,
    },
    /// Whether it can be read. Asks the password manager again, which may want to be unlocked for that.
    CheckSecret {
        secret: SecretReference,
    },
    /// Keeps a key in a file for the commands of an agent, for a day. With `from`, the one that is read there.
    /// Answered with [`Reply::KeyKept`].
    KeepKey {
        #[serde(default)]
        key: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        from: Option<SecretReference>,
    },
    /// Gives the agent of a thread what it asked for: files with the values, by the names of the fields. With `from`,
    /// the single value is read there.
    AnswerSecret {
        thread: ThreadId,
        request: RequestId,
        #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
        values: BTreeMap<String, String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        from: Option<SecretReference>,
    },
    /// The servers of GitHub Crucible has a token of the user for. Answered with [`Reply::Services`], as all calls about them.
    Services,
    /// Keeps the token unless the server refuses it, in place of one from before.
    SignInTo {
        key: HostKey,
    },
    /// Forgets the token. The server still knows it.
    SignOutOf {
        host: String,
    },
    /// The user's own team templates. Answered with [`Reply::TeamTemplates`], as all calls about them.
    TeamTemplates,
    /// Adds the template, or replaces the one of the same name for the same project.
    SaveTeamTemplate {
        template: TeamTemplate,
    },
    /// Threads that work with it keep its base.
    RemoveTeamTemplate {
        name: String,
        #[serde(default)]
        project: Option<ProjectId>,
    },
    /// Puts a model at the end of a class, or takes it out of every class with `None`. Answered with
    /// [`Reply::ModelClasses`].
    ModelClass {
        account: String,
        model: String,
        #[serde(default)]
        class: Option<ModelClass>,
    },
    /// How many subagents of the account may work at once, or `None` for as many as the computer allows.
    AccountTasksAtOnce {
        account: String,
        #[serde(default)]
        most: Option<u32>,
    },
    /// Lets the thread work as a team with a template, or alone with `None`. A template of the user's own,
    /// named in `template`, comes before `team`. Answered with [`Reply::Tasks`].
    Team {
        thread: ThreadId,
        #[serde(default)]
        team: Option<Team>,
        #[serde(default)]
        template: Option<String>,
    },
    /// How many subagents may work at once on this computer, one of a few choices.
    TasksAtOnce {
        most: u32,
    },
    /// Holds every message between agents from now on, or lets them go on, with those that waited.
    PauseAgents {
        paused: bool,
    },
    /// The local models of this computer and its graphics cards. Answered with [`Reply::Local`].
    Local,
    /// Loads, unloads or deletes a model of Ollama. Answered with [`Reply::Local`] as it is then.
    LocalModel {
        model: String,
        act: ModelAct,
    },
    /// Starts llama-server with a model, or stops it with `None`. Answered with [`Reply::Local`] as it is then.
    Llama {
        #[serde(default)]
        start: Option<crate::LlamaStart>,
    },
    /// How busy this computer is. Answered with [`Reply::Load`].
    Load,
    /// Waits until something in the folder of a thread changes that Git does not ignore. Answered with
    /// [`Reply::Stirred`] only then, or once the same client asks again. What changes in between is not lost.
    Stirred {
        thread: ThreadId,
    },
    /// Locks a thread at rest and packs it up for another computer. Answered with [`Reply::Parcel`].
    HandOut {
        thread: ThreadId,
        handover: HandoverId,
    },
    /// Unlocks a thread whose handover did not happen.
    HandBack {
        thread: ThreadId,
        handover: HandoverId,
    },
    /// The other computer has the thread now. It stays here only to be read.
    HandedOver {
        thread: ThreadId,
        handover: HandoverId,
        to: String,
    },
    /// Unpacks a thread from another computer into a project here. It stays locked until [`Call::Arrived`].
    /// Answered with [`Reply::TakenOver`].
    TakeOver {
        parcel: Box<Parcel>,
        project: ProjectId,
        account: String,
        from: String,
        /// What the agent is told about what happened there.
        story: String,
    },
    /// The computer it came from gave the thread up. From now on it is worked on here.
    Arrived {
        thread: ThreadId,
        handover: HandoverId,
    },
    /// The virtual machines of this computer. Answered with [`Reply::Vms`].
    Vms,
    /// Starts, stops or keeps a virtual machine. Answered with [`Reply::Vms`] as they are then.
    VmAct {
        vm: String,
        act: VmAct,
    },
    /// The servers that are looked after from this computer over SSH, as far as they are known now. Looks at those
    /// whose turn it is, more often if they are `watched`. Answered with [`Reply::Machines`].
    Machines {
        watched: bool,
    },
    /// Adds a machine, or takes the place of the one with its id. Answered with [`Reply::Machines`].
    SaveMachine {
        machine: Box<Machine>,
    },
    /// Forgets a machine. Nothing happens on it. Answered with [`Reply::Machines`].
    RemoveMachine {
        machine: String,
    },
    /// Looks at a machine that may not be saved yet. Answered with [`Reply::MachineSeen`].
    TryMachine {
        machine: Box<Machine>,
    },
    /// Does something with a machine or one of its virtual machines. Answered with [`Reply::Machines`] once it is
    /// begun, and a machine that is woken once it answers.
    MachineAct {
        machine: String,
        act: MachineAct,
    },
    /// Shuts this computer down, or starts it again. Answered with [`Reply::Done`] once its system took that on.
    Power {
        restart: bool,
    },
    /// Leaves a plugin out of the account's sessions from now on, or lets them use it again.
    SwitchPlugin {
        account: String,
        /// Its id, such as `name@marketplace`.
        plugin: String,
        on: bool,
    },
    /// Leaves a skill out of the account's sessions from now on, or lets them use it again.
    SwitchSkill {
        account: String,
        name: String,
        on: bool,
    },
    /// Crucible's own tools that the session with this token may use. Answered with [`Reply::OwnTools`].
    OwnTools {
        token: String,
    },
    /// Uses one of them for the thread of the token. Answered with [`Reply::Used`].
    UseTool {
        token: String,
        name: String,
        #[serde(default)]
        arguments: serde_json::Value,
    },
    /// After the setup of a thread's worktree failed, the next message starts without it.
    SkipSetup {
        thread: ThreadId,
    },
    /// Lets a thread at rest go on in a worktree of its own on this branch, or without one in the project's folder.
    /// What it leaves stays as it is.
    MoveThread {
        thread: ThreadId,
        #[serde(default)]
        branch: Option<String>,
        /// Whether what is not committed is also there afterwards. Refused if it does not fit.
        carry: bool,
    },
    /// Lets a thread at rest go on in the folder of another project, or without one in an empty folder of its own.
    /// All files stay where they are.
    MoveThreadTo {
        thread: ThreadId,
        #[serde(default)]
        project: Option<ProjectId>,
    },
    /// Lets a project whose folder is gone go on in another one, with all threads that worked there. It has to be
    /// trusted again.
    MoveProject {
        project: ProjectId,
        root: String,
    },
    /// Checks a branch out where the thread works, or makes a new one there with `create`. If the branch is
    /// checked out elsewhere, the thread goes on there, which only one at rest can.
    SwitchThread {
        thread: ThreadId,
        branch: String,
        #[serde(default)]
        create: bool,
    },
    /// The same for a worktree whose threads are gone.
    RemoveLeftover {
        path: String,
        #[serde(default)]
        discard: bool,
    },
    /// The build folders of all projects and worktrees. Measuring them can take minutes.
    Storage,
    /// What was measured last, by a client or once a day. Answered at once.
    LastStorage,
    /// Deletes one of these build folders, after checking again that nobody uses it.
    CleanStorage {
        path: String,
    },
    /// Removes at once what the user wants removed on its own. Answered with what is known then.
    Clear,
    /// What can run in a terminal.
    Programs,
    /// Which servers of repositories can be reached and who is signed in there. Answered with [`Reply::Hosts`].
    Hosts,
    /// Safe to repeat.
    OpenTerminal {
        terminal: TerminalId,
        place: TerminalPlace,
        columns: u16,
        rows: u16,
        /// Of text and background, for programs that ask.
        #[serde(default)]
        colors: Option<([u8; 3], [u8; 3])>,
        /// The id of one of the programs, or the user's own shell.
        #[serde(default)]
        program: Option<String>,
        /// The name of one of the project's actions. It is typed into the user's own shell.
        #[serde(default)]
        action: Option<String>,
        /// The account that the provider's own program signs in there.
        #[serde(default)]
        login: Option<String>,
        /// With `login`: signs that account in at one of its MCP servers instead.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        server: Option<String>,
        /// With `login`: the user sits at another computer, so a browser that opens here is of no use.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        afar: bool,
    },
    /// Ends what runs in it.
    CloseTerminal {
        terminal: TerminalId,
    },
    /// From now on, this connection's frames on `channel` belong to the terminal, as
    /// [`TerminalData`](crate::TerminalData) in both directions. Any channel but the control channel will do.
    WatchTerminal {
        terminal: TerminalId,
        channel: u32,
    },
    UnwatchTerminal {
        channel: u32,
    },
    /// Passes the screen of a virtual machine through `channel`, byte for byte as VNC sends it, and what is sent
    /// there back to it. An empty frame there says the screen went away. Answered with [`Reply::Done`] once it is
    /// connected.
    WatchScreen {
        vm: String,
        channel: u32,
    },
    /// The same for the screen of a machine, or of one of its virtual machines. The daemon signs in to it, so its
    /// password stays there. Ended with [`Call::UnwatchScreen`].
    WatchMachineScreen {
        machine: String,
        vm: Option<String>,
        channel: u32,
    },
    /// Asks how to sign in to the desktop of a machine, or of one of its virtual machines, over RDP. Lets the user of a
    /// copy in first. Answered with [`Reply::Desktop`], or refused where there is only [`Call::WatchMachineScreen`].
    OpenDesktop {
        machine: String,
        vm: Option<String>,
    },
    /// Asks how `ssh` gets into a machine or one of its virtual machines, so that a window on the same computer can
    /// reach the daemon there. Answered with [`Reply::WayIn`], or refused as long as nobody knows an address.
    WayIn {
        machine: String,
        vm: Option<String>,
    },
    /// Passes a connection to that server through `channel`, like [`Call::WatchScreen`]. The window signs in.
    WatchDesktop {
        machine: String,
        vm: Option<String>,
        port: u16,
        channel: u32,
    },
    UnwatchScreen {
        channel: u32,
    },
    /// The user has the mouse and keyboard of this screen of a machine, or gives them back. Agents wait meanwhile.
    HoldScreen {
        channel: u32,
        held: bool,
    },
    /// The tabs of the browser of `project`, or of the one without a project. Answered with [`Reply::Browser`].
    Browse {
        project: Option<ProjectId>,
        /// The thread it is shown for. A thread another agent started has a browser of its own, unless the user
        /// shares the logins with it.
        #[serde(default)]
        thread: Option<ThreadId>,
        /// The logins it has. `None` for the ones agents use.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        profile: Option<Cookies>,
        act: BrowserAct,
    },
    /// Ends the browsers with a profile and deletes everything they kept. Answered with [`Reply::Done`].
    ClearProfile {
        profile: Cookies,
    },
    /// Passes the pictures of a tab through `channel`, each a [`BrowserSeen`], and takes what the user does there
    /// as [`BrowserInput`]. An empty frame there says the tab went away. Ended with [`Call::UnwatchScreen`].
    /// Answered with [`Reply::Done`] once it is shown.
    WatchBrowser {
        project: Option<ProjectId>,
        #[serde(default)]
        thread: Option<ThreadId>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        profile: Option<Cookies>,
        tab: String,
        channel: u32,
        width: u32,
        height: u32,
        scale: f32,
        /// The window can answer what a page asks. Else nobody is asked.
        #[serde(default)]
        answers: bool,
    },
    /// Keeps an image, so that a message can have it.
    Attach {
        name: String,
        data: Blob,
        /// Only what no provider takes is made smaller.
        #[serde(default)]
        whole: bool,
        /// What is no image is kept too, for the agent to read.
        #[serde(default)]
        file: bool,
    },
    /// Copies a repository to a folder that does not exist yet, and adds it as a project. Answered once it is
    /// there. It goes on without this client, and [`Call::Clones`] says how far it is.
    CloneProject {
        project: ProjectId,
        address: String,
        folder: String,
        /// The folder in it that is the project, if it is not all of it.
        #[serde(default, skip_serializing_if = "String::is_empty")]
        within: String,
    },
    /// Copies another repository of a project that is there already, and adds it to the project unless it lies in
    /// its folder. The folder may exist if it is the same repository. [`Call::Clones`] lists it under the id
    /// `clone`, which [`Call::StopClone`] takes as well.
    CloneBeside {
        project: ProjectId,
        clone: ProjectId,
        address: String,
        folder: String,
    },
    /// The files of a project that Git ignores, without folders that it ignores as a whole. Only those with these
    /// words in their path, if there are any. Answered with [`Reply::Ignored`].
    IgnoredFiles {
        project: ProjectId,
        #[serde(default)]
        words: String,
    },
    /// All of one small file of a project, to copy it. Answered with [`Reply::Taken`].
    TakeFile {
        project: ProjectId,
        path: String,
    },
    /// Puts a file into a project. Refused if there is one already.
    PlaceFile {
        project: ProjectId,
        path: String,
        data: Blob,
    },
    /// Nothing of it stays.
    StopClone {
        project: ProjectId,
    },
    /// Projects that are being cloned.
    Clones,
    /// The agents' programs, with their versions and how to update them. Asks their makers for the newest version,
    /// with `fresh` even if it did so a short while ago. Answered with [`Reply::Installs`].
    Installs {
        #[serde(default)]
        fresh: bool,
    },
    /// Updates the program of this provider, or installs it if it is missing, where [`Install::runs`] says that it
    /// can. Answers like [`Call::Installs`] once that is over. It goes on without this client, and
    /// [`Call::Installs`] says how far it is.
    Install {
        provider: String,
    },
    /// Makes a folder with an empty repository, and adds it as a project.
    CreateProject {
        project: ProjectId,
        folder: String,
    },
    /// Looks for words in all the [`Files`] of a thread.
    Search {
        thread: ThreadId,
        words: String,
        #[serde(default)]
        how: Strictly,
    },
    /// Looks for messages and answers with all of these words, in every thread, however they are capitalized.
    SearchThreads {
        words: String,
        /// Only in these, if any are named.
        #[serde(default)]
        among: Option<Vec<ThreadId>>,
    },
    /// What the turns since then used, in every thread.
    Spent {
        since: Time,
    },
    /// What the agents used outside Crucible since then, from their own records. Only reads those of the accounts
    /// the user allowed.
    SpentElsewhere {
        since: Time,
    },
    /// Allows or forbids to read an account's records, and then answers like [`Call::SpentElsewhere`].
    CountElsewhere {
        account: String,
        allowed: bool,
        since: Time,
    },
    /// The files in the thread's folder, without those that Git ignores.
    Files {
        thread: ThreadId,
    },
    /// The same of a project's folder, for a thread that does not exist yet.
    ProjectFiles {
        project: ProjectId,
    },
    /// What is in one of the [`Files`].
    File {
        thread: ThreadId,
        path: String,
    },
    /// What is in one of the [`Files`] from this byte on, whatever kind it is. Answered with
    /// [`Reply::FilePart`].
    FilePart {
        thread: ThreadId,
        path: String,
        from: u64,
    },
    /// Writes a file that was read before. Refused if it has changed since then.
    SaveFile {
        thread: ThreadId,
        path: String,
        text: String,
        /// The one from [`Content::Text`] or [`Reply::Saved`].
        version: String,
    },
    /// Makes an empty file, and the folders it is in.
    CreateFile {
        thread: ThreadId,
        path: String,
    },
    /// Moves a file or a folder. Refused if there is something already.
    MoveFile {
        thread: ThreadId,
        from: String,
        to: String,
    },
    /// Puts a copy in the place of a damaged database, or an empty one. The damaged one is kept. Refused unless the
    /// daemon said that it is [`Broken`](crate::Broken).
    RestoreDatabase {
        /// One of [`Broken::backups`](crate::Broken::backups).
        #[serde(default)]
        backup: Option<Time>,
    },
    Status,
    Logs {
        lines: u32,
    },
    Shutdown,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "message", rename_all = "snake_case")]
pub enum ServerMessage {
    Response {
        id: u64,
        #[serde(flatten)]
        result: Outcome,
    },
    /// Sent to subscribers in order and without gaps.
    Event { seq: u64, event: Box<Event> },
    /// The client fell behind and has to subscribe again.
    Lagged,
    /// All terminals there are now. Sent to subscribers that named [`TERMINALS`](crate::hello::TERMINALS).
    Terminals { terminals: Vec<Terminal> },
    /// More is known about the accounts, such as their models, so [`Call::Accounts`] has another answer now. Sent to
    /// subscribers that named [`ACCOUNTS`](crate::hello::ACCOUNTS).
    AccountsChanged,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Outcome {
    Ok(Reply),
    Err(Failure),
}

/// One of Crucible's own tools, as an agent sees it over MCP.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct OwnTool {
    pub name: String,
    pub description: String,
    /// What it takes, as a JSON schema.
    pub schema: serde_json::Value,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "reply", rename_all = "snake_case")]
pub enum Reply {
    /// The command is stored. Its effects may still be under way.
    Accepted {
        seq: u64,
    },
    /// The state as of `seq`; later events follow.
    Snapshot {
        seq: u64,
        overview: Overview,
    },
    /// Instead of a snapshot. Nothing follows, and the connection ends once the database is back.
    Broken(Broken),
    /// The daemon starts again with it.
    RestoredDatabase,
    /// Events after the requested one follow.
    Resumed {
        seq: u64,
    },
    Conversation(Conversation),
    Output {
        output: String,
    },
    Accounts {
        accounts: Vec<Account>,
    },
    Repository {
        #[serde(default)]
        repository: Option<Repository>,
        /// There is one, but it has no commit yet.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        fresh: bool,
    },
    ProjectFolders {
        folders: Vec<ProjectFolder>,
        /// A list of folders that an editor keeps in the project.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        file: Option<String>,
        /// What that list names besides.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        offered: Vec<TrackedFolder>,
    },
    /// `None` without a Git repository, while the thread's worktree does not exist, or if the turn's start or end
    /// was not kept.
    Changes {
        #[serde(default)]
        changes: Option<Changes>,
    },
    /// `None` without a Git repository, or while the thread's worktree does not exist.
    Compared {
        #[serde(default)]
        compared: Option<Compared>,
    },
    /// The files are back. How they were until now was kept as this.
    Restored {
        before: Kept,
    },
    /// The files that differ from the last commit, by their paths.
    /// `None` if nothing is under way.
    Underway {
        #[serde(default)]
        underway: Option<Underway>,
    },
    Uncommitted {
        files: Vec<Touched>,
    },
    /// Also the answer to a commit and a push, as it is after them. `None` without a Git repository or while the
    /// thread's worktree does not exist.
    Outgoing {
        #[serde(default)]
        outgoing: Option<Outgoing>,
    },
    CaughtUp {
        /// How many commits came.
        taken: usize,
        #[serde(default)]
        outgoing: Option<Outgoing>,
    },
    ForgeHosts {
        hosts: Vec<ForgeHost>,
    },
    GithubYear {
        year: GithubYear,
    },
    Published {
        published: Published,
    },
    /// `None` without one, without the forge's program or without a sign-in there. Also the answer to what is done
    /// with one, as it is after that.
    Pull {
        #[serde(default)]
        pull: Option<Box<Pull>>,
        /// The forge knows the repository and says that there is none.
        #[serde(default)]
        missing: bool,
    },
    Pulls {
        #[serde(default)]
        pulls: Vec<Pull>,
        /// The forge has more than were asked for.
        #[serde(default)]
        more: bool,
    },
    Names {
        #[serde(default)]
        names: Vec<Named>,
    },
    Releases {
        #[serde(default)]
        releases: Vec<Release>,
    },
    Runs {
        #[serde(default)]
        runs: Vec<Run>,
    },
    RunDetail(RunDetail),
    Issues {
        #[serde(default)]
        issues: Vec<Issue>,
        /// There are more that fit.
        #[serde(default)]
        more: bool,
    },
    Inbox {
        #[serde(default)]
        notices: Vec<Notice>,
    },
    IssueDetail(Box<IssueDetail>),
    IssueTemplates {
        #[serde(default)]
        templates: Vec<IssueTemplate>,
    },
    /// The number of an issue that was made.
    Issue {
        number: u64,
    },
    /// `None` without a branch.
    Tracking {
        tracking: Option<Tracking>,
    },
    ReleaseDetail(ReleaseDetail),
    ReleaseNotes {
        #[serde(default)]
        name: String,
        #[serde(default)]
        body: String,
    },
    /// `commit` is what was asked for, `None` if it does not name one.
    FilesAt {
        commit: Option<String>,
        #[serde(default)]
        files: Files,
    },
    /// `None` if the commit has no such file. A file that is no text comes with its bytes, unless it is large.
    FileAt {
        content: Option<Content>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        data: Option<Blob>,
    },
    History {
        #[serde(default)]
        commits: Vec<Logged>,
    },
    /// The commits with the newest first, but none before those that follow on it. `more` if there are older ones.
    Graph {
        #[serde(default)]
        commits: Vec<Logged>,
        #[serde(default)]
        more: bool,
        #[serde(default)]
        branches: Vec<Branched>,
    },
    Steps {
        #[serde(default)]
        steps: Vec<Step>,
    },
    /// `cut` if the file goes on after the last line.
    Blame {
        chunks: Vec<Blamed>,
        cut: bool,
    },
    PullDetail(Box<PullDetail>),
    /// What the branch of a pull request is called here.
    PullBranch {
        branch: String,
    },
    PullOptions(PullOptions),
    MergeQueue(crate::queue::MergeQueue),
    Suggested(Suggested),
    /// The end of it, where the failure is.
    CheckLog {
        log: String,
    },
    PullArtifacts(PullArtifacts),
    /// What is not saved, so nothing was removed. Empty if the worktree is gone.
    RemovedWorktree {
        #[serde(default)]
        unsaved: Vec<String>,
    },
    /// The PNGs of a page from the top down, each 1000 points of it high and with two pixels to a point.
    PageDrawn {
        pictures: Vec<Blob>,
        height: u32,
    },
    DeclaredActions {
        actions: Vec<ProjectAction>,
        /// The file is there, but cannot be used.
        #[serde(default)]
        invalid: bool,
    },
    WorktreeSetup {
        #[serde(default)]
        setup: Option<WorktreeSetup>,
        /// Looked for as long as there is none.
        #[serde(default)]
        found: Option<FoundSetup>,
    },
    Skills {
        skills: Vec<Skill>,
        /// Its MCP servers.
        #[serde(default)]
        servers: Vec<Server>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        plugins: Vec<Plugin>,
    },
    OwnTools {
        tools: Vec<OwnTool>,
    },
    Local(Local),
    Load(Load),
    Stirred,
    Parcel(Box<Parcel>),
    TakenOver {
        thread: ThreadId,
    },
    Vms(Vms),
    Machines {
        machines: Vec<MachineNow>,
    },
    MachineSeen(Box<MachineSeen>),
    Desktop(Desktop),
    WayIn(WayIn),
    Browser {
        tabs: Vec<BrowserTab>,
        /// The tab that was just opened, to be shown.
        #[serde(default)]
        opened: Option<String>,
    },
    Tasks {
        tasks: Vec<TaskLink>,
        /// The threads whose agent may ask an advisor.
        #[serde(default)]
        advised: Vec<ThreadId>,
        /// The threads that work as a team, with their template.
        #[serde(default)]
        teams: Vec<(ThreadId, Team)>,
        /// The threads that work with a template of the user's own, with its name.
        #[serde(default)]
        templated: Vec<(ThreadId, String)>,
    },
    ToolGroups {
        off: Vec<String>,
        /// The tools that may be used without asking.
        #[serde(default)]
        leaves: Vec<ToolLeave>,
    },
    /// How many subagents of each limited account may work at once.
    AccountTasks {
        limits: BTreeMap<String, u32>,
    },
    ModelClasses {
        classes: Vec<ClassModel>,
    },
    Writing(Box<WritingNow>),
    Guide(Box<GuideNow>),
    McpSetups {
        servers: Vec<McpSetup>,
    },
    McpFound {
        servers: Vec<McpFound>,
    },
    McpTroubles {
        /// The names of those that no agent gets.
        barred: Vec<String>,
        troubles: Vec<McpTrouble>,
    },
    McpStates {
        states: Vec<McpState>,
    },
    McpPage {
        url: String,
    },
    SecretStores {
        stores: Vec<SecretStore>,
    },
    KeyKept {
        file: String,
    },
    AcpAgents {
        agents: Vec<AcpListed>,
    },
    Services {
        services: Vec<SignedIn>,
    },
    TeamTemplates {
        templates: Vec<TeamTemplate>,
    },
    /// What the tool says to the agent. `failed` if it could not do what was asked.
    Used {
        text: String,
        failed: bool,
    },
    Listening {
        programs: Vec<Listening>,
    },
    /// Without the signs that colour a terminal.
    Written {
        text: String,
    },
    KnownProjects {
        projects: Vec<KnownProject>,
    },
    /// How many threads came, and how many conversations could not be read.
    Brought {
        threads: u32,
        failed: u32,
    },
    AgentSessions(AgentSessions),
    Folder(Folder),
    Storage(Measured),
    Cleaned {
        bytes: u64,
    },
    Attached {
        attachment: Attachment,
    },
    Programs {
        programs: Vec<Program>,
    },
    Hosts {
        /// The version of Git, if it is installed.
        #[serde(default)]
        git: Option<String>,
        hosts: Vec<HostSeen>,
    },
    Clones {
        clones: Vec<Cloning>,
    },
    Installs {
        installs: Vec<Install>,
    },
    Prices(Prices),
    Quotas {
        sources: Vec<QuotaSource>,
    },
    LimitsReset {
        outcome: LimitReset,
        /// As they were looked at again after that.
        accounts: Vec<Account>,
    },
    Upkeep {
        upkeep: Upkeep,
        /// When the programs were looked at the last time.
        #[serde(default)]
        checked: Option<Time>,
    },
    Files(Files),
    Ignored {
        files: Vec<IgnoredFile>,
        /// There are more.
        #[serde(default)]
        cut: bool,
    },
    Taken {
        data: Blob,
    },
    Found(Found),
    Said(Said),
    Spent(Spent),
    SpentElsewhere(Elsewhere),
    File(Content),
    FilePart(FilePart),
    Saved {
        version: String,
    },
    /// Nothing more to say.
    Done,
    Status(Status),
    Logs {
        lines: Vec<String>,
    },
    ShuttingDown,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Status {
    pub version: String,
    pub pid: u32,
    pub started: u64,
    pub threads: u32,
    pub active_turns: u32,
    pub open_requests: u32,
    #[serde(default)]
    pub terminals: u32,
    /// Whether the user paused the messages between agents.
    #[serde(default)]
    pub agents_paused: bool,
    /// How many subagents may work at once. Zero from an older daemon.
    #[serde(default)]
    pub tasks_at_once: u32,
    /// The messages between agents that wait meanwhile.
    #[serde(default)]
    pub held: u32,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, thiserror::Error)]
#[error("{message}")]
pub struct Failure {
    pub kind: FailureKind,
    /// In English, for logs and for what has no [`Reason`].
    pub message: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<Reason>,
}

macro_rules! reasons {
    ($($name:ident $kind:ident $text:literal,)*) => {
        /// Why something was refused, as far as a client can say it in its own words.
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
        #[serde(rename_all = "snake_case")]
        pub enum Reason {
            $($name,)*
            /// From a newer daemon. The message says it.
            #[serde(other)]
            Unknown,
        }

        impl From<Reason> for Failure {
            fn from(reason: Reason) -> Self {
                let (kind, message) = match reason {
                    $(Reason::$name => (FailureKind::$kind, $text),)*
                    Reason::Unknown => (FailureKind::Internal, "unknown"),
                };
                Self { kind, message: message.into(), reason: Some(reason) }
            }
        }
    };
}

reasons! {
    Broken Conflict "the database cannot be used",
    NotBroken Conflict "the database is fine",
    NoThread NotFound "this thread does not exist",
    NoProject NotFound "this project does not exist",
    NoAccount NotFound "this account does not exist",
    NoAcp NotFound "the registry has no such agent for this computer",
    NoAcpRegistry Conflict "the registry of agents cannot be reached",
    BadAccountId Invalid "an account needs an id of its own that begins with a letter and has only letters, digits, - or _",
    NoWriter Conflict "there is no signed in account with a cheap model for short texts",
    NoGenerator NotFound "this text generator does not exist",
    BadAddress Invalid "the address has to begin with http:// or https:// and must not hold a user, ? or #",
    AccountOff Conflict "this account is switched off in the settings",
    BadArguments Invalid "a quotation mark in the launch arguments is not closed",
    BadWindow Invalid "a conversation is summed up after 100000 to 1000000 tokens",
    BadPrices Invalid "a price is below nothing, or models count as each other",
    NoReset Conflict "the reset credit could not be used",
    NoSecret Conflict "this secret could not be read. Check the settings of the secret provider and that it is unlocked",
    BadEndpoint Invalid "this is not the address of a server",
    McpNoSignIn Conflict "this server offers no sign-in with OAuth",
    McpNoAnswer Conflict "the sign-in did not answer. Try again",
    McpNeedsClient Conflict "this server does not let Crucible register itself. Register a client there and enter it",
    McpBadClient Conflict "the server does not accept this client. Check its ID and its secret",
    McpStrange NotAllowed "the server names another place for its sign-in than its settings allow",
    McpAgain Conflict "this sign-in is over. Start it again",
    McpOtherAddress Invalid "this address does not belong to this sign-in",
    McpDeclined Conflict "access was declined",
    McpRefused Conflict "the server refused the sign-in. Start it again",
    BadVariable Invalid "a variable needs a name of its own without spaces or =",
    AccountUsed Conflict "archive the account's threads first",
    KnownProject Conflict "this folder is already a project",
    ThreadsLeft Conflict "archive the project's threads first",
    GoalStays Conflict "a goal of this agent cannot be paused, only removed with /goal clear",
    Closed Conflict "this request is no longer open",
    SessionEnded Conflict "the session that asked has ended",
    NothingRuns Conflict "nothing is running",
    NotQueued Conflict "this message is no longer queued",
    NoWayBack Conflict "the agent cannot go on from this place",
    Running Conflict "stop the running turn first",
    NoFork Conflict "the thread this one branched off from is gone",
    NothingNew Conflict "nothing was finished since this thread branched off",
    OriginWorks Conflict "wait until the thread this one branched off from has finished",
    Untrusted NotAllowed "trust this project first",
    NotKept NotFound "this state of the files was not kept",
    NoWorktree Conflict "this thread has no worktree of its own",
    Placing Conflict "another worktree is being made or removed",
    NoFolder NotFound "this thread's folder does not exist",
    NoWholePath Invalid "a whole path is needed, such as D:\\worktrees or ~/worktrees",
    Stopping Internal "the daemon is stopping",
    Merging Conflict "finish or abort the merge in this folder first",
    CreditsAgent Conflict "the message names an agent as an author",
    NoForgeProgram NotFound "the GitHub CLI (gh) is not installed",
    NoForgeLogin NotAllowed "sign in to GitHub with `gh auth login` first",
    NoGitlabProgram NotFound "the GitLab CLI (glab) is not installed",
    NoHost Invalid "this is not the name of a server, such as github.com",
    HostOff NotAllowed "this server is turned off in the settings for source control",
    NoGitlabLogin NotAllowed "sign in to GitLab with `glab auth login` first",
    NoAzureProgram NotFound "the Azure CLI (az) is not installed",
    NoAzureLogin NotAllowed "sign in to Azure DevOps with `az login` first",
    BadToken Invalid "this is no token",
    NoForge NotFound "this repository has no server on GitHub, GitLab or Azure DevOps",
    NotOffered Invalid "the server of this project does not offer that",
    PullMoved Conflict "the pull request has changed since",
    NoServer Conflict "this repository has no server to push to",
    NoBranch Conflict "no branch is checked out",
    NoCommit NotFound "this commit does not exist",
    Behind Conflict "the server has newer commits on this branch",
    Protected NotAllowed "the branch is protected on the server",
    LargeFile Conflict "a commit holds a file that is too large for the server",
    PrivateEmail NotAllowed "a commit shows an email address that is private on GitHub",
    NoPermission NotAllowed "this account may not push to this repository",
    NoSignIn NotAllowed "Git could not sign in to the server",
    Diverged Conflict "the branch and its branch on the server went apart",
    NoFile NotFound "this file does not exist",
    OutsideProject NotAllowed "this file is outside the project",
    IsFolder Invalid "this is a folder and no file",
    Moved Conflict "the file has changed since",
    NoFit Conflict "the changes do not fit the files there",
    Working Conflict "an agent is working there",
    Building Conflict "a build is running",
    Mounted Conflict "another drive is mounted in it",
    Tracked Conflict "contains tracked files",
    Changed Conflict "its packages were changed",
    Unsaved Conflict "not everything in it is saved",
    Open Conflict "a terminal is open there",
    OtherMachine Invalid "the file is on another computer",
    StashFull Invalid "no more drafts can be put aside",
    NoLog Invalid "this check has no log here",
    NoImage Invalid "this is not an image that agents can see",
    TooLargeToCopy Invalid "this file is too large to copy",
    TooLarge Invalid "this image is too large",
    BadMachine Invalid "this description of a machine cannot be used",
    NoMachine NotFound "this machine is not known",
    NoMachineScreen NotFound "no VNC server was found there",
    StillAsleep Conflict "the machine was called, but did not answer over SSH in three minutes",
    NoAnswer Conflict "the machine did not answer in time",
    MachineFull Conflict "there is not enough memory free on the machine",
    NeedsMemory Conflict "it only fits if others give up memory that they do not need now",
    NoTemplate Conflict "the template has to be there and off",
    TemplateInUse Conflict "this template cannot be started while there are copies of it",
    VmNameTaken Conflict "there is already a virtual machine with this name",
    BadVmName Invalid "a name has 1 to 15 small letters, digits and hyphens, and begins with a letter",
    BadVmSize Invalid "a virtual machine needs at least 1024 MB of memory and 1 processor",
    VmNotOff Conflict "the virtual machine has to be shut down first",
    NoCopy Conflict "this virtual machine was not made from a template",
    CopyUnfinished Conflict "the copy was made and started, but did not get ready. Look at its screen, or delete it",
    WorkLeft Conflict "there is work in it that was not pushed",
    WorkUnseen Conflict "nobody can see whether there is work in it that was not pushed, because it is off or does not let Crucible in",
    NoTerminal NotFound "this terminal does not exist",
    TooManyTerminals Conflict "close a terminal first",
    NoProgram NotFound "this program is not installed here",
    Updating Conflict "this agent is being updated",
    AgentWorks Conflict "a thread works with this agent",
    SessionInUse Conflict "a thread goes on with this session",
    NotUpdated Conflict "Crucible cannot update this program",
    NoAction NotFound "this project has no such action",
    FileExists Conflict "there is already a file with this name",
    FolderTaken Conflict "there is already something in this place",
    NoParent NotFound "the folder it should be in does not exist",
    Stopped Conflict "it was stopped",
    NoStart Conflict "the commit the work started from is not in this repository, nor on its server",
    HandedOver Conflict "this thread is handed over to another computer",
    Asking Conflict "answer the open requests first",
    OtherHandover Conflict "another handover of this thread is in progress",
    Damaged Conflict "the work did not arrive as it left",
    OtherRepository Conflict "the project there is another repository",
    NoRepository Conflict "only a thread in a Git repository can be handed over",
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FailureKind {
    /// The object does not exist (any more).
    NotFound,
    /// Not possible in the current state.
    Conflict,
    NotAllowed,
    /// The daemon does not know this call or could not read it.
    Invalid,
    #[serde(other)]
    Internal,
}

impl Failure {
    pub fn new(kind: FailureKind, message: impl Into<String>) -> Self {
        Self { kind, message: message.into(), reason: None }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::acp::ACP;

    #[test]
    fn what_a_page_shows_and_takes_survives_its_frame() {
        use crate::model::{BrowserInput, BrowserPage, BrowserSeen, PointerButton};
        let picture = BrowserSeen::Picture(vec![0xff, 0xd8]);
        assert_eq!(BrowserSeen::decode(&picture.encode()), Some(picture));
        let page = BrowserSeen::Page(BrowserPage {
            url: "http://localhost:3000/".into(),
            back: true,
            ..Default::default()
        });
        assert_eq!(BrowserSeen::decode(&page.encode()), Some(page));
        let tabs = BrowserSeen::Tabs(vec![crate::model::BrowserTab { id: "A".into(), ..Default::default() }]);
        assert_eq!(BrowserSeen::decode(&tabs.encode()), Some(tabs));
        let said =
            BrowserSeen::Said(crate::model::BrowserSaid { level: "error".into(), text: "broken".into() });
        assert_eq!(BrowserSeen::decode(&said.encode()), Some(said));
        assert_eq!(BrowserSeen::decode(&BrowserSeen::Loaded.encode()), Some(BrowserSeen::Loaded));
        assert_eq!(BrowserSeen::decode(&[]), None);
        assert_eq!(BrowserSeen::decode(&[200, 1]), None);
        assert_eq!(BrowserSeen::decode(&BrowserSeen::FoundAt(3).encode()), Some(BrowserSeen::FoundAt(3)));
        let file = crate::BrowserDownload { id: "1".into(), name: "a.png".into() };
        let there = crate::BrowserTaken::There { file, path: "/a.png".into(), film: false, cut: false };
        let taken = BrowserSeen::Taken(there);
        assert_eq!(BrowserSeen::decode(&taken.encode()), Some(taken));
        let film = BrowserInput::Film { on: true };
        assert_eq!(BrowserInput::decode(&film.encode()), Some(film));
        let (x, y, button) = (4.5, 8.0, PointerButton::Left);
        let press = BrowserInput::Press { x, y, button, clicks: 2, modifiers: 2 };
        assert_eq!(BrowserInput::decode(&press.encode()), Some(press));
        // As an older window sends it.
        let old = br#"{"input":"press","x":4.5,"y":8.0,"button":"left","clicks":2}"#;
        let press = BrowserInput::Press { x, y, button, clicks: 2, modifiers: 0 };
        assert_eq!(BrowserInput::decode(old), Some(press));
        assert_eq!(BrowserInput::decode(b"{\"input\":\"jump\"}"), None);
    }
    use crate::ids::TurnId;
    use crate::model::{Item, ItemKind, Mode};

    #[test]
    fn a_reason_from_a_newer_daemon_still_has_its_words() {
        let json = serde_json::json!({ "kind": "conflict", "message": "new", "reason": "not_known_yet" });
        let failure: Failure = serde_json::from_value(json).unwrap();
        assert_eq!((failure.reason, failure.to_string()), (Some(Reason::Unknown), "new".into()));
        let failure = Failure::from(Reason::ThreadsLeft);
        let json = serde_json::to_value(&failure).unwrap();
        assert_eq!(json["reason"], "threads_left");
        assert_eq!(serde_json::from_value::<Failure>(json).unwrap(), failure);
    }

    #[test]
    fn messages_keep_their_shape_on_the_wire() {
        let thread = ThreadId::new();
        let message = ClientMessage {
            id: 4,
            call: Call::Conversation { thread, short: false, parts: false, before: None },
        };
        let json = serde_json::to_value(&message).unwrap();
        // As older windows ask, who get all of it.
        assert_eq!(json, serde_json::json!({ "id": 4, "call": "conversation", "thread": thread }));
        assert_eq!(serde_json::from_value::<ClientMessage>(json).unwrap(), message);

        let body = Command::Stop { thread };
        for call in [
            Call::Run { command: CommandId::new(), body },
            Call::Subscribe { after: Some(3) },
            Call::Conversation { thread, short: true, parts: true, before: None },
            Call::Conversation { thread, short: false, parts: true, before: Some(7) },
            Call::Output { thread, item: ItemId::new() },
            Call::Accounts,
            Call::CheckAccounts,
            Call::CheckLimits,
            Call::ResetLimits { account: "codex".into() },
            Call::AddAccount {
                provider: ACP.into(),
                name: "Work".into(),
                account: "work".into(),
                setup: Some(Box::default()),
                acp: Some(AcpSource::Registry { agent: "own".into(), method: None }),
            },
            Call::AcpAgents { query: "own".into() },
            Call::FetchAcp { agent: "own".into() },
            Call::RenameAccount { account: "codex-1".into(), name: "Home".into() },
            Call::SetUpAccount {
                account: "codex".into(),
                setup: AccountSetup {
                    program: "~/bin/codex".into(),
                    variables: vec![crate::Variable {
                        name: "KEY".into(),
                        value: "1".into(),
                        secret: true,
                        from: Some(SecretReference::default()),
                    }],
                    ..AccountSetup::default()
                },
            },
            Call::Upkeep,
            Call::Prices,
            Call::SetPrices { prices: Prices::default() },
            Call::SetUpkeep { upkeep: Upkeep { every: 0, updates: false, installs: true } },
            Call::Quotas { read: true },
            Call::AddQuota {
                label: String::new(),
                url: "https://quota.example".into(),
                token: "t".into(),
                token_from: None,
            },
            Call::RemoveQuota { source: "quota.example".into() },
            Call::SwitchServer { account: "codex-1".into(), name: "docs".into(), on: false },
            Call::SwitchSkill { account: "claude-1".into(), name: "deploy".into(), on: false },
            Call::PauseAgents { paused: true },
            Call::Tasks,
            Call::TasksAtOnce { most: 4 },
            Call::AccountTasks,
            Call::ModelClasses,
            Call::Writing,
            Call::SetWriting { writing: Writing::default() },
            Call::KeepGenerator {
                generator: Generator { url: "http://localhost/v1".into(), ..Generator::default() },
            },
            Call::LookAtGenerator { generator: "openai".into() },
            Call::SwitchGenerator { generator: "openai".into(), on: false },
            Call::RemoveGenerator { generator: "openai".into() },
            Call::TryGenerator { generator: "openai".into(), model: "small".into() },
            Call::WriteTitle { thread: ThreadId::new() },
            Call::Guide { url: "https://github.com/a/b/pull/7".into() },
            Call::WriteGuide { project: ProjectId::new(), number: 7 },
            Call::McpSetups,
            Call::McpFound,
            Call::McpTroubles,
            Call::BarServer { name: "docs".into(), barred: true },
            Call::McpStates { fresh: true },
            Call::McpSignIn { name: "docs".into(), project: None },
            Call::McpSignedIn { name: "docs".into(), project: None, address: "127.0.0.1/?code=1".into() },
            Call::McpSignOut { name: "docs".into(), project: None },
            Call::Team { thread: ThreadId::new(), team: Some(Team::Balanced), template: None },
            Call::TeamTemplates,
            Call::SaveTeamTemplate {
                template: TeamTemplate {
                    name: "careful".into(),
                    project: None,
                    base: Team::Balanced,
                    workers: [ModelClass::Local, ModelClass::Cheap, ModelClass::Medium, ModelClass::Strong],
                    advisor_elsewhere: true,
                },
            },
            Call::RemoveTeamTemplate { name: "careful".into(), project: None },
            Call::SetUpMcp {
                server: McpSetup { name: "docs".into(), command: "docs-mcp".into(), ..McpSetup::default() },
            },
            Call::RemoveMcp { name: "docs".into(), project: None },
            Call::SecretStores { change: Some(SecretStoreChange::Remove("work".into())) },
            Call::CheckSecret { secret: SecretReference { store: "work".into(), path: "op://a/b/c".into() } },
            Call::KeepKey {
                key: String::new(),
                from: Some(SecretReference { store: "work".into(), path: "op://a/b/c".into() }),
            },
            Call::AnswerSecret {
                thread: ThreadId::new(),
                request: RequestId::new(),
                values: BTreeMap::from([("user".into(), "u".into())]),
                from: None,
            },
            Call::Services,
            Call::SignInTo {
                key: HostKey { host: "github.com".into(), token: "t0".into(), token_from: None },
            },
            Call::SignOutOf { host: "github.com".into() },
            Call::ModelClass {
                account: "claude-1".into(),
                model: "claude-haiku-5-5".into(),
                class: Some(ModelClass::Cheap),
            },
            Call::Advised { thread: ThreadId::new(), on: true },
            Call::AccountTasksAtOnce { account: "codex-1".into(), most: Some(2) },
            Call::ToolGroups,
            Call::RevokeTools {
                leaves: vec![ToolLeave {
                    project: ProjectId::new(),
                    account: "codex".into(),
                    tool: "start_thread".into(),
                }],
            },
            Call::SwitchToolGroup { group: "models".into(), on: false },
            Call::Local,
            Call::LocalModel { model: "qwen2.5-coder:7b".into(), act: ModelAct::Unload },
            Call::Llama {
                start: Some(crate::LlamaStart {
                    model: "/opt/models/m.gguf".into(),
                    context: 8192,
                    gpu_layers: 99,
                    port: 8080,
                    free_gpu: true,
                    idle_minutes: Some(30),
                }),
            },
            Call::Load,
            Call::Stirred { thread: ThreadId::new() },
            Call::HandBack { thread: ThreadId::new(), handover: HandoverId::new() },
            Call::Arrived { thread: ThreadId::new(), handover: HandoverId::new() },
            Call::Vms,
            Call::VmAct { vm: "builder".into(), act: VmAct::Revert { snapshot: "clean".into() } },
            Call::Machines { watched: true },
            Call::SaveMachine { machine: Box::default() },
            Call::RemoveMachine { machine: "atlas".into() },
            Call::TryMachine { machine: Box::default() },
            Call::MachineAct {
                machine: "atlas".into(),
                act: MachineAct::Vm { vm: "win".into(), act: crate::machine::VmPower::Reboot },
            },
            Call::WatchMachineScreen { machine: "atlas".into(), vm: Some("win".into()), channel: 5 },
            Call::OpenDesktop { machine: "atlas".into(), vm: None },
            Call::WayIn { machine: "atlas".into(), vm: Some("win".into()) },
            Call::WatchDesktop { machine: "atlas".into(), vm: None, port: 3389, channel: 5 },
            Call::Power { restart: true },
            Call::SwitchPlugin { account: "claude-1".into(), plugin: "notes@market".into(), on: false },
            Call::OwnTools { token: "t".into() },
            Call::UseTool {
                token: "t".into(),
                name: "rename_thread".into(),
                arguments: serde_json::json!({ "title": "x" }),
            },
            Call::SignOutAccount { account: "codex-1".into() },
            Call::RemoveAccount { account: "codex-1".into() },
            Call::Restore { thread, to: Kept::Before { turn: TurnId::new() } },
            Call::ChangesSince { thread, since: Kept::Restored { at: 5 } },
            Call::Discard {
                thread,
                since: None,
                paths: vec!["file".into()],
                section: Some(Section::default()),
                against: None,
            },
            Call::Outgoing { thread, fetch: true },
            Call::CatchUp { thread },
            Call::ForgeHosts,
            Call::GithubYear,
            Call::Publish {
                thread,
                publish: Publish {
                    host: ForgeHost {
                        kind: crate::HostKind::Github,
                        name: "github.com".into(),
                        account: Some("anna".into()),
                    },
                    repository: "anna/app".into(),
                    private: true,
                    remote: "origin".into(),
                    ssh: true,
                },
            },
            Call::PublishProject {
                project: ProjectId::new(),
                publish: Publish {
                    host: ForgeHost { kind: crate::HostKind::Gitlab, name: "git.team".into(), account: None },
                    repository: "anna/app".into(),
                    private: true,
                    remote: "origin".into(),
                    ssh: false,
                },
            },
            Call::Pull { thread },
            Call::OpenPull {
                thread,
                title: "Add a file".into(),
                body: "Why".into(),
                draft: true,
                write: false,
            },
            Call::ReadyPull { thread, number: 7 },
            Call::Pulls { project: ProjectId::new(), ended: true, search: None, most: None },
            Call::Pulls {
                project: ProjectId::new(),
                ended: false,
                search: Some(Box::new(PullQuery { words: "csv".into(), ..PullQuery::open() })),
                most: Some(50),
            },
            Call::Names { project: ProjectId::new() },
            Call::Releases { project: ProjectId::new() },
            Call::Runs { project: ProjectId::new() },
            Call::RunDetail { project: ProjectId::new(), run: 7 },
            Call::ActOnRun { project: ProjectId::new(), run: 7, act: RunAct::RerunFailed },
            Call::Issues {
                project: ProjectId::new(),
                closed: true,
                search: "label:bug".into(),
                query: Some(Box::new(IssueQuery {
                    role: Some(crate::IssueRole::Assigned),
                    labels: vec!["bug".into()],
                    ..IssueQuery::open()
                })),
                most: Some(100),
            },
            Call::Inbox { all: true, participating: false },
            Call::ActOnNotice { notice: "12".into(), act: NoticeAct::Unsubscribe },
            Call::IssueDetail { project: ProjectId::new(), number: 4 },
            Call::IssueTemplates { project: ProjectId::new() },
            Call::CreateIssue {
                project: ProjectId::new(),
                title: "A".into(),
                body: "B".into(),
                labels: vec!["bug".into()],
                assignees: Vec::new(),
            },
            Call::ActOnIssue {
                project: ProjectId::new(),
                number: 4,
                act: IssueAct::Close { not_planned: true, duplicate: false },
            },
            Call::ActOnIssue {
                project: ProjectId::new(),
                number: 4,
                act: IssueAct::Rename { title: "C".into() },
            },
            Call::Tracking { project: ProjectId::new(), fetch: true },
            Call::Sync { project: ProjectId::new() },
            Call::Switch { project: ProjectId::new(), branch: "origin/main".into(), create: false },
            Call::SwitchThread { thread, branch: "next".into(), create: true },
            Call::ReleaseDetail { project: ProjectId::new(), tag: "v1".into() },
            Call::SaveRelease {
                project: ProjectId::new(),
                was: Some("v1".into()),
                release: ReleaseDraft { tag: "v1".into(), draft: true, ..ReleaseDraft::default() },
            },
            Call::DeleteRelease { project: ProjectId::new(), tag: "v1".into() },
            Call::ReleaseNotes { project: ProjectId::new(), tag: "v2".into(), target: "main".into() },
            Call::FilesAt { project: ProjectId::new(), at: "v1".into() },
            Call::FileAt {
                project: ProjectId::new(),
                commit: "abc".into(),
                path: "a b".into(),
                pull: Some(7),
            },
            Call::PullDetail { project: ProjectId::new(), number: 7 },
            Call::PullOptions { project: ProjectId::new() },
            Call::Suggest { project: ProjectId::new(), what: Suggest::References('#'), words: "fix".into() },
            Call::EditPull {
                project: ProjectId::new(),
                number: 7,
                edit: PullEdit { facet: crate::PullFacet::Labels, name: "bug".into(), on: true },
            },
            Call::PullDiff { project: ProjectId::new(), number: 7, commit: None },
            Call::PullDiff { project: ProjectId::new(), number: 7, commit: Some("1b0c665".into()) },
            Call::ActOnPull {
                project: ProjectId::new(),
                number: 7,
                act: PullAct::React { remark: "IC_1".into(), kind: crate::ReactionKind::Heart, on: true },
            },
            Call::TakePull { project: ProjectId::new(), number: 7, switch: true },
            Call::MergeOnPage {
                project: ProjectId::new(),
                number: 7,
                head: "c0ffee".into(),
                act: MergeAct::Merge { how: Merging::Rebase, delete: true },
            },
            Call::MergeOnPage {
                project: ProjectId::new(),
                number: 7,
                head: String::new(),
                act: MergeAct::Update,
            },
            Call::MergeQueue { project: ProjectId::new() },
            Call::ActOnQueue {
                project: ProjectId::new(),
                act: crate::QueueAct::Retry { number: 7, head: "c0ffee".into() },
            },
            Call::History { project: ProjectId::new(), file: None },
            Call::Graph { project: ProjectId::new(), most: None, lines: false },
            Call::Graph { project: ProjectId::new(), most: Some(50), lines: true },
            Call::Steps { project: ProjectId::new() },
            Call::Blame { project: ProjectId::new(), file: "src/main.rs".into() },
            Call::GoBack { project: ProjectId::new(), to: "1f".into() },
            Call::History { project: ProjectId::new(), file: Some("src/main.rs".into()) },
            Call::CommitDiff { project: ProjectId::new(), commit: "1f".into(), since: None },
            Call::CommitDiff { project: ProjectId::new(), commit: "1f".into(), since: Some("2e".into()) },
            Call::ReviewPull {
                project: ProjectId::new(),
                number: 7,
                head: "c0ffee".into(),
                verdict: Verdict::Approve,
                body: "Fine".into(),
                remarks: vec![LineRemark {
                    path: "a.rs".into(),
                    removed: false,
                    from: 1,
                    to: 2,
                    text: "Why?".into(),
                }],
            },
            Call::Discuss {
                project: ProjectId::new(),
                discussion: "T1".into(),
                act: Discussing::Answer("Moved.".into()),
            },
            Call::CheckLog {
                project: ProjectId::new(),
                url: "https://github.com/o/r/actions/runs/1/job/2".into(),
            },
            Call::PullArtifacts { project: ProjectId::new(), number: 7, head: "c0ffee".into(), page: 1 },
            Call::MergePull { thread, number: 7, head: "c0ffee".into(), how: Merging::Squash },
            Call::Changes {
                thread,
                span: Span::Commit { id: "1f".into() },
                ignore_space: true,
                against: None,
            },
            Call::Changes { thread, span: Span::All, ignore_space: false, against: Some("main".into()) },
            Call::Compared { thread, against: Some("origin/main".into()) },
            Call::Commit { thread, message: "Add a file".into(), write: false },
            Call::Commit { thread, message: String::new(), write: true },
            Call::Uncommitted { thread },
            Call::Underway { thread },
            Call::InitRepository { project: ProjectId::new() },
            Call::ProjectFolders { project: ProjectId::new(), addresses: true },
            Call::Within { repository: "/srv/ada/docs".into(), ask: Box::new(Call::Push { thread }) },
            Call::CommitPart {
                thread,
                message: "Add a file".into(),
                write: false,
                paths: Some(vec!["src/main.rs".into()]),
                apart: true,
            },
            Call::Push { thread },
            Call::Storage,
            Call::LastStorage,
            Call::Clear,
            Call::CleanStorage { path: "/project/target".into() },
            Call::RemoveLeftover { path: "/worktrees/one".into(), discard: true },
            Call::OpenTerminal {
                terminal: TerminalId::new(),
                place: TerminalPlace::Thread { thread },
                columns: 80,
                rows: 24,
                colors: Some(([255; 3], [0; 3])),
                program: Some("zsh".into()),
                action: Some("Test".into()),
                login: Some("codex".into()),
                server: Some("docs".into()),
                afar: true,
            },
            Call::Programs,
            Call::DeclaredActions { project: ProjectId::new() },
            Call::ReachRepository { address: "https://example.com/a/b.git".into() },
            Call::Folder { path: "~/code".into() },
            Call::Hosts,
            Call::CloneProject {
                project: ProjectId::new(),
                address: "a".into(),
                folder: "/b".into(),
                within: "web".into(),
            },
            Call::CloneBeside {
                project: ProjectId::new(),
                clone: ProjectId::new(),
                address: "a".into(),
                folder: "/b".into(),
            },
            Call::IgnoredFiles { project: ProjectId::new(), words: "env".into() },
            Call::TakeFile { project: ProjectId::new(), path: ".env".into() },
            Call::FilePart { thread, path: "a.png".into(), from: 7 },
            Call::PlaceFile { project: ProjectId::new(), path: ".env".into(), data: Blob(vec![1]) },
            Call::StopClone { project: ProjectId::new() },
            Call::Clones,
            Call::Installs { fresh: true },
            Call::Install { provider: "codex".into() },
            Call::CreateProject { project: ProjectId::new(), folder: "/b".into() },
            Call::CreateFile { thread, path: "src/new.rs".into() },
            Call::MoveFile { thread, from: "one".into(), to: "two".into() },
            Call::Search {
                thread,
                words: "fn main".into(),
                how: Strictly { whole: true, ..Strictly::default() },
            },
            Call::ProjectFiles { project: ProjectId::new() },
            Call::SearchThreads { words: "fn main".into(), among: Some(vec![thread]) },
            Call::Spent { since: 7 },
            Call::SpentElsewhere { since: 7 },
            Call::CountElsewhere { account: "a".into(), allowed: true, since: 7 },
            Call::CloseTerminal { terminal: TerminalId::new() },
            Call::WatchTerminal { terminal: TerminalId::new(), channel: 3 },
            Call::UnwatchTerminal { channel: 3 },
            Call::WatchScreen { vm: "builder".into(), channel: 4 },
            Call::UnwatchScreen { channel: 4 },
            Call::HoldScreen { channel: 4, held: true },
            Call::Browse {
                project: None,
                thread: None,
                profile: Some(Cookies::Incognito),
                act: BrowserAct::Open { url: "http://localhost:3000".into() },
            },
            Call::WatchBrowser {
                project: None,
                thread: Some(ThreadId::new()),
                profile: None,
                tab: "A1".into(),
                channel: 5,
                width: 800,
                height: 600,
                scale: 1.5,
                answers: true,
            },
            Call::RestoreDatabase { backup: Some(3) },
            Call::Status,
            Call::Logs { lines: 5 },
            Call::Shutdown,
            Call::Written { thread, task: "b1".into() },
        ] {
            let message = ClientMessage { id: 4, call };
            let json = serde_json::to_string(&message).unwrap();
            assert_eq!(serde_json::from_str::<ClientMessage>(&json).unwrap(), message);
        }

        let response = ServerMessage::Response { id: 4, result: Outcome::Ok(Reply::Accepted { seq: 9 }) };
        let json = serde_json::to_string(&response).unwrap();
        assert_eq!(serde_json::from_str::<ServerMessage>(&json).unwrap(), response);
    }

    #[test]
    fn an_unknown_item_is_shown_as_unsupported_and_an_unknown_mode_is_refused() {
        let item = serde_json::json!({
            "id": ItemId::new(), "thread": ThreadId::new(), "turn": TurnId::new(), "kind": "hologram", "size": 3
        });
        assert_eq!(serde_json::from_value::<Item>(item).unwrap().kind, ItemKind::Unknown);
        assert!(serde_json::from_str::<Mode>("\"everything\"").is_err());
    }

    #[test]
    fn records_without_newer_fields_are_read_with_defaults() {
        let thread = serde_json::json!({
            "id": ThreadId::new(), "title": "t", "account": "claude", "workdir": "/w", "created": 1, "updated": 1
        });
        let thread: crate::Thread = serde_json::from_value(thread).unwrap();
        assert_eq!(thread.mode, Mode::Supervised);
        assert!(thread.queue.is_empty());
    }
}

#[cfg(test)]
mod parcel_wire {
    use super::*;
    use crate::{Blob, Extra, Extras, Parcel};

    #[test]
    fn a_kind_of_choice_from_a_newer_version_is_no_mistake() {
        let read: Extras = serde_json::from_str(r#"{ "speed": "fast", "taste": "sweet" }"#).unwrap();
        assert_eq!(read.get(&Extra::Speed).map(String::as_str), Some("fast"));
        assert_eq!(read.get(&Extra::Unknown).map(String::as_str), Some("sweet"));
        assert_eq!(
            serde_json::to_string(&Extras::from([(Extra::Window, "1m".into())])).unwrap(),
            r#"{"window":"1m"}"#
        );
    }

    #[test]
    fn a_parcel_survives_the_wire() {
        let parcel = Parcel {
            handover: HandoverId::new(),
            thread: ThreadId::new(),
            title: "t".into(),
            remote: None,
            branch: Some("b".into()),
            from: None,
            base: "a".into(),
            head: "b".into(),
            bundle: Blob(vec![1, 2]),
            patch: Blob(Vec::new()),
            commits: 1,
            files: vec!["f".into()],
            sum: "s".into(),
            story: "x".into(),
            model: None,
            effort: None,
            extras: Default::default(),
        };
        let message = ServerMessage::Response { id: 1, result: Outcome::Ok(Reply::Parcel(Box::new(parcel))) };
        let text = serde_json::to_string(&message).unwrap();
        let back: ServerMessage =
            serde_json::from_str(&text).unwrap_or_else(|error| panic!("{error}: {text}"));
        assert_eq!(back, message);
    }
}
