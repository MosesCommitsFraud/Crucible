//! What the window knows and what the user can do in it.

use std::cell::Cell;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use crucible_chat::Chat;
use crucible_client::Update;
use crucible_core::State;
use crucible_diff::{Comment, Review, Source};
use crucible_files::{Browser, Edit};
use crucible_kit::Texts;
use crucible_proto::{
    Account, Attachment, Call, Changes, Cloning, Command, Conversation, Delivery, Event, Extras, Failure,
    Item, ItemKind, Kept, Listening, Mode, Origin, Program, Project, ProjectAction, ProjectId, Pull, Quote,
    Reason, Repository, Server, Skill, Span, Terms, Thread, ThreadId, ThreadState, Time, ToolClass,
    ToolState, TurnId, WorktreeSetup, without_quotes,
};
use rune::{PointerPress, TextEdit, Tx};
use rune_kit::MenuState;
use serde::{Deserialize, Serialize};

use crate::actions::Editing;
use crate::against::Against;
use crate::agents::Agents;
use crate::alike::{Kin, Rule};
use crate::aside::Aside;
use crate::asks::Asks;
use crate::attach::{Attached, Pictures};
use crate::beginnings::Beginnings;
use crate::begun::Begun;
use crate::beyond::Beyond;
use crate::bookmarks::Bookmarks;
use crate::branch;
use crate::broken::Breakage;
use crate::choice::Choosing;
use crate::commit::Leaving;
use crate::context::Inspected;
use crate::daemon::Daemon;
use crate::deleting::{Deleting, Doom};
use crate::emblem::Emblems;
use crate::enlarged::Enlarged;
use crate::field::chips;
use crate::files::{Editor, Listing, Reads};
use crate::header::Head;
use crate::issue_list::ISSUES_BESIDE;
use crate::link::{Link, News};
use crate::machine::Machine;
use crate::marks::Marks;
use crate::memory::{self, Memory};
use crate::menus::Menus;
use crate::notices::Teller;
use crate::others::{Others, Thing};
use crate::overview::{self, Grouping, Only, Order, Section, Shelf};
use crate::palette::Palette;
use crate::picker::Picker;
use crate::preparing::{Known, Preparing};
use crate::project::Listed;
use crate::pull;
use crate::pull_list::PULLS_BESIDE;
use crate::pulls::Pulls;
use crate::queue::change::Change;
use crate::reason::own;
use crate::restore::GoingBack;
use crate::rewind::Coming;
use crate::said::{Hits, Picked};
use crate::settings::{Page, Picturing, Settings};
use crate::shifts::Shifts;
use crate::shortcuts::{Binding, Shortcuts};
use crate::sidebar::{Below, Edge, Layout, Scope, Submenu};
use crate::snooze::Custom;
use crate::sorting::{Place, Row};
use crate::start::Start;
use crate::stash::Stash;
use crate::storage::Storage;
use crate::sweep::Sweep;
use crate::tabs::lists::Lists;
use crate::tabs::{Eager, Extent, Panel, Strip, Tab};
use crate::terminals::{Rack, Seen, Spot};
use crate::themes::Themes;
use crate::tracked::Tracked;
use crate::unsent::{Drafts, Dropped};
use crate::usage::Spending;
use crate::worktree::Unsaved;
use crucible_proto::{Terminal, TerminalId};

/// How often the running programs are looked at while there may be any.
const PROGRAMS: Time = 5_000;
/// Whoever switches between windows does not have the changes read again each time.
const CHANGES_REST: Time = 10_000;

#[derive(Debug, PartialEq)]
pub enum Connection {
    Connecting,
    Connected,
    /// The daemon is there, but cannot use its database.
    Broken,
    Lost,
}

/// A conversation that was asked for. Events that arrive before it may be newer than it is.
pub struct Loading {
    pub thread: ThreadId,
    /// It is shown already, and all of it is asked for, so that nothing goes until the new one is there.
    pub anew: bool,
    pub missed: Vec<(u64, Event)>,
}

impl Loading {
    pub fn new(thread: ThreadId) -> Self {
        Self { thread, anew: false, missed: Vec::new() }
    }

    /// Asks for the conversation of a thread, for a chat that may show it already.
    pub fn ask(link: Option<&Link>, chat: &Chat, thread: ThreadId) -> Self {
        let anew = chat.thread() == Some(thread);
        match link {
            Some(link) if anew => link.reload(thread),
            Some(link) => link.open(thread),
            None => {}
        }
        Self { anew, ..Self::new(thread) }
    }
}

/// The changes of a thread were asked for. If something changes before they arrive, they are old already.
struct Looking {
    thread: ThreadId,
    span: Span,
    ignore_space: bool,
    against: Option<String>,
    again: bool,
}

/// How an agent works in a thread.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Setup {
    pub model: Option<String>,
    pub effort: Option<String>,
    pub extras: Extras,
    pub mode: Mode,
}

/// What was done last, at the foot of the list.
pub enum Notice {
    /// And what each thread was before.
    Archived(Vec<(ThreadId, ThreadState)>),
    /// Done with together, and the one of them that was open.
    Settled(Vec<ThreadId>, Option<ThreadId>),
    /// Out of sight for a while, and the one of them that was open.
    Snoozed(Vec<ThreadId>, Option<ThreadId>),
    Unpinned(Vec<ThreadId>),
    WorktreeRemoved,
    /// Another pull request was opened that takes the changes of one back.
    Reverted,
    /// A pull request was approved.
    Reviewed,
    /// Pull requests were closed together, and not all of them could be.
    ClosedPulls {
        closed: usize,
        all: usize,
    },
    /// A thread works somewhere else now.
    Moved,
    /// The files went back, and how they were before that.
    Restored(ThreadId, Kept),
    Discarded(ThreadId, Vec<String>, Kept),
    /// What was written and not sent.
    Dropped(Dropped),
    /// The files before a turn were not kept.
    NotKept,
    /// The message that was changed left the queue, and whether the new text stayed in the field.
    NotQueued {
        kept: bool,
    },
}

/// How long it says that threads were put away.
const NOTICED: Time = 5000;

impl Notice {
    /// Whether it is only said for a while, as that threads were put away.
    pub fn passes(&self) -> bool {
        matches!(
            self,
            Self::Settled(..)
                | Self::Snoozed(..)
                | Self::Archived(_)
                | Self::Unpinned(_)
                | Self::Dropped(_)
                | Self::Reverted
                | Self::Reviewed
                | Self::ClosedPulls { .. }
        )
    }

    /// The same done to more threads in a row is said and taken back in one.
    fn and(self, next: Self) -> Self {
        let both = |mut first: Vec<ThreadId>, next: Vec<ThreadId>| {
            first.retain(|it| !next.contains(it));
            first.extend(next);
            first
        };
        match (self, next) {
            (Self::Archived(first), Self::Archived(next)) => {
                let kept = first.into_iter().filter(|it| next.iter().all(|other| other.0 != it.0));
                Self::Archived(kept.chain(next.iter().copied()).collect())
            }
            (Self::Settled(first, open), Self::Settled(next, now)) => {
                Self::Settled(both(first, next), open.or(now))
            }
            (Self::Snoozed(first, open), Self::Snoozed(next, now)) => {
                Self::Snoozed(both(first, next), open.or(now))
            }
            (Self::Unpinned(first), Self::Unpinned(next)) => Self::Unpinned(both(first, next)),
            (_, next) => next,
        }
    }

    /// Whether taking it back would need this thread.
    pub fn is_about(&self, thread: ThreadId) -> bool {
        match self {
            Self::Archived(threads) => threads.iter().any(|it| it.0 == thread),
            Self::Settled(threads, _) | Self::Snoozed(threads, _) | Self::Unpinned(threads) => {
                threads.contains(&thread)
            }
            Self::Restored(it, _) | Self::Discarded(it, ..) | Self::Dropped(Dropped::Of(it, ..)) => {
                *it == thread
            }
            Self::Dropped(Dropped::New(..)) => false,
            Self::WorktreeRemoved
            | Self::Reverted
            | Self::Reviewed
            | Self::ClosedPulls { .. }
            | Self::Moved
            | Self::NotKept
            | Self::NotQueued { .. } => false,
        }
    }
}

/// What the sidebar looks like, apart from what the daemon knows.
#[derive(Default)]
pub struct Sidebar {
    pub search: TextEdit,
    /// The field for that is open, also while nothing is in it.
    pub searching: bool,
    /// What was looked for last, the newest first, and its menu.
    pub searched: Vec<String>,
    pub searches: MenuState,
    /// The thread the pointer rests on.
    pub pointed: Option<ThreadId>,
    pub hits: Hits,
    /// The hit the arrows or the pointer chose.
    pub picked: Option<Picked>,
    pub grouping: Grouping,
    /// What the row of a thread shows, and where.
    pub layout: Layout,
    pub order: Order,
    /// The menu that limits it to projects.
    pub scope: Option<Scope>,
    pub only: Only,
    /// How many more than at first a shelf shows.
    pub deeper: Option<(Shelf, usize)>,
    /// Projects that show only how many threads they have.
    pub closed: HashSet<ProjectId>,
    /// Those that show all of them, however many there are.
    pub whole_folders: HashSet<ProjectId>,
    /// In the order the user wants. Others come after them.
    pub projects: Vec<ProjectId>,
    pub pins: Vec<ThreadId>,
    /// Where a dragged row would go now.
    pub over: Option<Place>,
    /// The row that is dragged now.
    pub dragged: Option<Row>,
    /// It is over the message, which would name it.
    pub naming: bool,
    /// The list shows something else now and has not gone to its top yet.
    pub to_top: bool,
    /// A thread was opened and the list has not gone to it yet.
    pub reveal: bool,
    pub edge: Edge,
    /// The parts of the list that show only how many threads they have.
    pub folded: BTreeSet<Section>,
    /// When the user did something last, and since when news count. See [`App::note_use`].
    pub used: Time,
    pub stale: Time,
    /// The threads the user marked as not read, which count until they are read.
    pub reminders: BTreeSet<ThreadId>,
    /// The last turn of each thread whose work they reviewed.
    pub reviewed: BTreeMap<ThreadId, TurnId>,
    /// Which of the shelves at the bottom are open.
    pub snoozed: bool,
    pub settled: bool,
    /// The thread whose menu is open, and where.
    pub menu: Option<(ThreadId, PointerPress)>,
    pub project_menu: Option<(ProjectId, PointerPress)>,
    /// The new thread that was not sent whose menu is open.
    pub unsent_menu: Option<(ThreadId, PointerPress)>,
    pub submenu: Option<Submenu>,
    pub renaming: Option<(ThreadId, TextEdit)>,
    pub shifts: Shifts,
    /// The button of a thread is dragged over others.
    pub sweep: Option<Sweep>,
    /// The open thread, once its row was pressed and nothing was done since.
    pub pressed: Option<ThreadId>,
    pub marks: Marks,
    pub notice: Option<Notice>,
    /// The limits that are not told to run out for now.
    pub quiet_limits: Vec<crate::sidebar::ends::Quiet>,
    /// All that is said at the foot is there, and not only the first of it.
    pub tells_all: bool,
    /// Since when it says that threads were put away.
    pub noticed: Option<Time>,
    /// The keys to take that back mean it even in a field, until another key is pressed.
    pub claims: bool,
    /// They are held since they took something back.
    pub undoing: bool,
    /// The rows a number opens, as they are listed while the key for that is held.
    pub numbered: Vec<ThreadId>,
    /// What each agent did last, as far as this window saw it.
    pub steps: HashMap<ThreadId, String>,
    /// The pull requests of threads, as they were last seen.
    pub pulls: HashMap<ThreadId, Pull>,
    /// The thread that was last open in each project.
    pub last: HashMap<ProjectId, ThreadId>,
    /// Which projects are the same is told by these, and by what the user decided for some of them.
    pub kin: HashMap<ProjectId, Kin>,
    pub rules: HashMap<ProjectId, Rule>,
    /// Those that a daemon was asked about.
    pub asked: HashSet<ProjectId>,
}

pub struct App {
    /// Which thread gave a task to which, by the subagent's thread.
    pub tasks: std::collections::HashMap<ThreadId, ThreadId>,
    /// The threads whose agent may ask an advisor, once the daemon said it.
    pub advised: Option<std::collections::HashSet<ThreadId>>,
    /// The threads that work as a team, with their template.
    pub teams: HashMap<ThreadId, crucible_proto::Team>,
    /// The threads that work with a template of the user's own, with its name.
    pub templated: HashMap<ThreadId, String>,
    /// When the window was last brought up to date.
    pub now: Time,
    pub clock: fn() -> Time,
    /// The name of this computer.
    pub here: String,
    /// Who is signed in on it.
    pub user: Option<String>,
    /// What the computers are called, and what their page shows.
    pub environments: crate::environments::Environments,
    pub hosts: crate::hosts::Hosts,
    pub list: Sidebar,
    pub areas: crate::areas::Areas,
    pub way: crate::way::Way,
    pub link: Option<Link>,
    memory: Option<Memory>,
    /// Those of last time, until there is a link.
    machines: Vec<String>,
    pub connection: Connection,
    pub daemon: Daemon,
    /// Until its database can be used again.
    pub breakage: Option<Breakage>,
    pub state: State,
    /// The agents of this computer.
    pub accounts: Vec<Account>,
    pub others: Others,
    pub scenes: crate::scene::Scenes,
    /// Which work of others is unfolded on the page about the program.
    pub notice: Option<usize>,
    pub licenses: crate::licenses::Licenses,
    pub agents: Agents,
    pub chat: Chat,
    pub review: Review,
    /// Comments on the changes of threads that are not open.
    comments: HashMap<ThreadId, Vec<Comment>>,
    /// The files that the user has seen in them.
    viewed: HashMap<ThreadId, Vec<u64>>,
    /// The same of pull requests, with the comments on them.
    pub begun: Vec<Begun>,
    looking: Option<Looking>,
    pub terminals: Vec<Terminal>,
    /// What stands beside the chat of the open thread, and of the others.
    pub panel: Panel,
    pub panels: BTreeMap<ThreadId, Panel>,
    /// How wide it is where it is as wide in every thread.
    pub panels_wide: Option<f32>,
    /// Which changes were chosen last, for threads where none were.
    pub extent: Extent,
    /// The tabs that were closed last.
    pub closed_tabs: crate::tabs::closed::Closed,
    /// Where the user was in the threads that were open.
    pub bookmarks: Bookmarks,
    pub eager: Eager,
    pub strip: Strip,
    pub lists: Lists,
    pub lists_away: HashMap<ThreadId, Lists>,
    pub links: crate::links::Links,
    pub inspected: Inspected,
    pub files: Browser,
    pub reads: Reads,
    pub listing: Listing,
    /// What was typed into files of threads that are not open.
    pub edits: HashMap<ThreadId, BTreeMap<String, Edit>>,
    pub editors: Vec<Editor>,
    /// The menus in the infos about the thread: with which editor, and which action.
    pub editor_menu: MenuState,
    /// The choice of a team for the open thread.
    pub team_menu: MenuState,
    pub action_menu: MenuState,
    pub offered_menu: MenuState,
    pub way_menu: MenuState,
    /// What can run in a terminal besides the user's own shell.
    pub programs: Vec<Program>,
    /// Those that the daemon was asked for and does not list yet.
    pub opening: Vec<TerminalId>,
    /// What is written into one as soon as it is there.
    pub to_type: Vec<(TerminalId, String)>,
    /// The computers that said which terminals they have, `None` for this one.
    pub heard_terminals: BTreeSet<Option<Arc<str>>>,
    /// How the terminals of a thread or a project are shown.
    pub racks: Vec<Rack>,
    pub seen: Seen,
    /// How high the field for a message is, with what stands at it.
    pub dock: Cell<f32>,
    /// The same for what is asked above it.
    pub asked_high: Cell<f32>,
    /// How high the pill is while closed. It can take more than one line.
    pub closed_high: Cell<f32>,
    /// The room that is kept for the pill.
    pub pill_room: crate::pill::Room,
    /// How much room there is above the field for it.
    pub pill_above: Cell<f32>,
    pub details: crate::info::Details,
    /// Whether the menu with the thread's infos is open.
    pub info: bool,
    /// The threads whose infos do not stand beside the chat.
    pub bare: BTreeSet<ThreadId>,
    pub visits: crate::browser::visits::Visits,
    pub strains: crate::strain::Strains,
    pub stirs: crate::stirs::Stirs,
    pub everything: crate::everything::Everything,
    pub head: Head,
    /// The open thread, or `None` while a new one is being written.
    pub open: Option<ThreadId>,
    pub loading: Option<Loading>,
    /// The threads whose next message begins a new session.
    pub cleared: HashSet<ThreadId>,
    /// Which answer the next message of a thread is about, by its beginning.
    pub replies: HashMap<ThreadId, Quote>,
    pub drifts: crate::drifted::Drifts,
    /// The waiting messages that are in the field, by their threads.
    pub changes: HashMap<ThreadId, Change>,
    /// What was typed but not sent, for each thread and for the new one.
    pub drafts: HashMap<Option<ThreadId>, TextEdit>,
    pub stash: Stash,
    /// New threads that were begun and not sent.
    pub unsent: Drafts,
    pub aside: Aside,
    /// Another thread was opened, and the keyboard has to go there.
    pub entered: bool,
    pub prefetch: crate::prefetch::Prefetch,
    pub away: crate::away::Away,
    /// The panel at the right went away, maybe with the keyboard.
    pub panel_left: bool,
    /// What had the keyboard last in each part of the window.
    pub last_in: HashMap<&'static str, String>,
    /// The part the keyboard was sent back into, and how many frames that may still take.
    pub returning: Option<(&'static str, u8)>,
    /// When the changes were last asked for because the user came back to the window.
    changes_seen: Time,
    /// The threads the user last typed in a terminal of, and in which.
    pub typed_in: HashMap<ThreadId, TerminalId>,
    /// An earlier message shown in the field: in which thread, how far back and as it was put there.
    pub recalled: Option<(Option<ThreadId>, usize, String)>,
    blank: TextEdit,
    pub attached: HashMap<Option<ThreadId>, Attached>,
    pub pictures: Pictures,
    pub previews: crate::previews::Previews,
    pub afar: crate::afar::Afar,
    pub emblems: Emblems,
    pub suggestions: crate::suggest::Suggestions,
    pub math: rune_kit::math::Client,
    /// The image that is shown in full size.
    pub enlarged: Option<Enlarged>,
    pub picture_menu: Option<crate::picture_menu::PictureMenu>,
    pub link_menu: Option<crate::link_menu::LinkMenu>,
    pub lost: crate::lost::Lost,
    /// What the user did while a connection was lost, until it is there again.
    pub unanswered: Vec<crate::unanswered::Unanswered>,
    pub helper: crate::helper::Helper,
    /// The message that waits for its images.
    pub held: Option<crate::held::Held>,
    /// What is being said about a part of an answer that a message cites.
    pub commenting: Option<crate::cite::comment::Commenting>,
    /// Whether the dialog about the work in the background is open.
    pub background: bool,
    /// What each command in it wrote last to its file, by the name of the task.
    pub written: HashMap<String, String>,
    /// What describes the diagram that is.
    pub enlarged_diagram: Option<String>,
    pub enlarged_page: Option<crate::html::Enlarged>,
    pub pages: crate::html::Pages,
    /// Whether files are held over the chat.
    pub dropping: bool,
    /// A file from the tree is held over the message.
    pub mentioning: bool,
    /// Whether files are held over the sidebar, but over no thread of it.
    pub dropping_folders: bool,
    /// The next paste stays text, however long it is.
    pub pastes_text: bool,
    /// Where a new thread will work.
    pub project: Option<ProjectId>,
    /// Whether it gets an empty folder instead of a project.
    pub free: bool,
    pub account: Option<String>,
    /// Whether it gets a worktree and a branch of its own.
    pub apart: bool,
    /// Whose earlier files the new thread starts with. It then always gets a worktree of its own.
    pub origin: Option<Origin>,
    /// The branch that is here already and that the new thread goes on with in a worktree of its own.
    pub on_branch: Option<String>,
    /// A new thread goes on in the worktree of this one.
    pub beside: Option<ThreadId>,
    /// Whether its worktree starts at what the server has, if that was chosen for it.
    pub remote: Option<bool>,
    /// The machine a new thread has its work done on.
    pub work_on: Option<crucible_proto::WorkOn>,
    /// The list of such places that is open, by its key.
    pub choosing_place: Option<&'static str>,
    /// What the user wrote before, for where they go on from soon.
    pub coming: Option<Coming>,
    /// Accounts and models that get the same task, each in a thread and a worktree of its own.
    pub also: Vec<(String, String)>,
    /// The thread whose conversation is not to be summed up before the next message, see [`crate::compact`].
    pub keeps_all: Option<ThreadId>,
    /// The branch that one starts at, if not at what the project is on.
    pub base: Option<String>,
    /// The menu that says where it works.
    pub folders: bool,
    /// A list to search that is open.
    pub choosing: Option<Choosing>,
    /// A branch with a menu open on it, and where.
    pub offered_branch: Option<(String, rune::PointerPress)>,
    /// What is known about the projects' folders. A folder without Git is `None`.
    pub repositories: HashMap<ProjectId, Option<Repository>>,
    pub beginnings: Beginnings,
    pub tracked: Tracked,
    /// What a new thread starts with.
    pub setup: Setup,
    /// What the window's own buttons take at the right, where a still imitates another system.
    pub buttons: Option<f32>,
    /// The same at the left, where a still imitates macOS.
    pub lights: Option<f32>,
    /// The colours of a contrast theme, where a still imitates a system that has one.
    pub contrast: Option<rune::SystemContrast>,
    /// What is looked for in the settings.
    pub page_search: TextEdit,
    /// Which of the settings that were found is chosen.
    pub page_hit: usize,
    /// Where that led.
    pub jumped: Option<crate::settings::Jump>,
    /// Whether the keyboard is in the search and stays there.
    pub page_searching: bool,
    /// Whether the list of the pages is there and not the page, where there is no room for both.
    pub page_list: bool,
    /// The user went from the list to a page or back since the settings were opened.
    pub page_stepped: bool,
    /// Whether there was room for both when the window was last drawn.
    pub split: Cell<bool>,
    /// Whether to ask before the settings go back to what they were at first.
    pub restoring_settings: bool,
    pub arranging: crate::settings::Arranging,
    pub shaping: crate::settings::Shaping,
    /// Which lists of choices in the settings are open.
    /// What a screen reader heard already.
    pub heard: Option<crate::aloud::Heard>,
    /// What the window is called.
    pub title: String,
    /// The first language of the system.
    pub language: Option<String>,
    pub picks: std::collections::HashMap<std::borrow::Cow<'static, str>, rune_kit::headless::SelectState>,
    /// Models that are not offered, by their account.
    pub hidden: BTreeSet<(String, String)>,
    /// Models the user marked with a star, by their account.
    pub starred: BTreeSet<(String, String)>,
    /// How a pull request was merged here the last time.
    pub last_merge: Option<crucible_proto::Merging>,
    /// See [`memory::Kept::usual`].
    pub usual: BTreeMap<ProjectId, (String, String)>,
    /// When the limits were asked about last.
    pub limits_asked: Option<Time>,
    /// What the agent may do, while that is chosen: the mode that is explained.
    pub modes: Option<Mode>,
    /// Shows all messages that wait, instead of the first few.
    pub all_waiting: bool,
    /// What the page of a project lists. `None` where a new thread starts.
    pub listed: Option<Listed>,
    pub pulls: Pulls,
    pub ahead: crate::ahead::Ahead,
    pub ready: crate::ready::Ready,
    pub forge_memory: crate::heard::Keeping,
    /// The pull request or issue whose number the pointer is on.
    pub peek: Option<crate::peek::Peek>,
    /// While something is pointed at.
    pub pointing: Option<crate::point::Pointing>,
    /// The link under the pointer, and where it is.
    pub over_link: Option<(crucible_kit::Link, [f32; 4])>,
    pub history: crate::history::History,
    pub stand: crate::stand::Stand,
    pub releases: crate::releases::Releases,
    pub settled: crate::settled::Settled,
    pub reviews: crate::reviews::Reviews,
    /// A page in place of the chat.
    pub board: Option<crate::way::Board>,
    pub pull_list: crate::pull_list::PullList,
    pub merges: crate::merge_queue::Merges,
    pub runs: crate::runs::Runs,
    pub sync: crate::sync::Sync,
    pub issues: crate::issues::Issues,
    /// The issues of all projects.
    pub issue_list: crate::issue_list::IssueList,
    pub inbox: crate::inbox::Inbox,
    pub herald: Option<crate::inbox::Herald>,
    pub typefaces: crate::typefaces::Choosing,
    /// The rows of the settings that are folded out.
    pub folds: crate::settings::Folds,
    /// What is written into the field for the days until a thread settles.
    pub settle_days: rune_kit::NumberFieldState,
    pub tuning: crate::settings::Tuning,
    /// The fields for how many days something is kept.
    pub days: std::collections::HashMap<crate::trees::After, rune_kit::NumberFieldState>,
    pub draft_days: Option<crate::trees::Draft>,
    /// The field for where new worktrees are made.
    pub trees_folder: TextEdit,
    /// The lines of the times a thread can be put off to.
    pub laters: crate::settings::Laters,
    /// The folder that is typed for new projects.
    pub folder: TextEdit,
    pub browser_written: crate::browser::wishes::Written,
    /// Which small window of the settings is open.
    pub popped: Option<&'static str>,
    /// Whether the pill above the field shows all that goes on.
    pub pill_open: bool,
    pub pill: crate::pill::Moves,
    /// The long text that was pasted last as a file: into which draft, its name and how long it is.
    pub became_file: Option<(Option<ThreadId>, String)>,
    /// Whether there is a field to write in, and so a place for the pill.
    pub talks: Cell<bool>,
    /// The project whose settings are shown, instead of those of all.
    pub scope: Option<ProjectId>,
    /// The computer whose own rules the settings show, `None` for all.
    pub scope_home: Option<crate::handing::Home>,
    pub scope_search: TextEdit,
    /// The name of that project while the user writes it.
    pub project_name: TextEdit,
    pub picturing: Option<Picturing>,
    /// The user chose something for the new thread that is being written.
    pub wished: bool,
    /// The model that the fallback stands in for in a new thread.
    pub stands_in: Option<crucible_proto::Chosen>,
    /// The page with every part of the kit, for pictures of it.
    #[cfg(debug_assertions)]
    pub gallery: bool,
    pub picker: Option<Picker>,
    pub menus: Menus,
    pub start: Start,
    /// What the open thread's agent has started and listens for connections.
    pub servers: Vec<Listening>,
    /// What agents can do, by account and project.
    pub skills: HashMap<(String, Option<ProjectId>), Vec<Skill>>,
    /// The MCP servers of each agent, as the daemon last knew them.
    pub mcp: HashMap<(String, Option<ProjectId>), Vec<Server>>,
    /// The same for its plugins.
    pub plugins: HashMap<(String, Option<ProjectId>), Vec<crucible_proto::Plugin>>,
    pub palette: Option<Palette>,
    /// Which part of the window had the keyboard before the palette took it.
    pub area: Option<&'static str>,
    /// The actions of a project, while the user changes them.
    pub editing: Option<Editing>,
    /// How the projects want new worktrees made ready, as far as it is known.
    pub setups: HashMap<ProjectId, Known>,
    /// What the files of the projects offer, or `None` for one that cannot be used.
    pub declared: HashMap<ProjectId, Option<Vec<ProjectAction>>>,
    /// What the user does not want to run in new worktrees, until the app ends.
    pub declined: HashMap<ProjectId, WorktreeSetup>,
    pub preparing: Option<Preparing>,
    /// The thread that the user wants to have in another place.
    pub moving: Option<ThreadId>,
    /// A thread that may get another project.
    pub relocating: Option<crate::moving::project::Relocating>,
    /// Threads whose folder is becoming this project.
    pub becoming: Vec<(ThreadId, ProjectId)>,
    pub recents: crate::recent::Recents,
    /// A thread on its way to another computer.
    pub handing: Option<crate::handing::Handing>,
    /// Threads that go when their turn ends.
    pub handing_later: Vec<crate::handing::Handing>,
    /// Places that are made ready for threads which are to go there.
    pub fetching: Vec<crate::handing::fetch::Fetching>,
    /// A thread that just went to another computer, and what its agent there is told first.
    pub first_there: Option<(ThreadId, String)>,
    /// The virtual machines of each computer.
    pub vms: crate::vms::Machines,
    /// The screen of a virtual machine that is open.
    pub screen: Option<crate::screen::Screen>,
    pub screens: crate::screen::Screens,
    pub own_screens: crate::screen::OwnScreens,
    pub browser: crate::browser::Browsing,
    /// The profile the browser has beside a thread, where it is not the usual one.
    pub profiles: HashMap<ThreadId, crucible_proto::Cookies>,
    pub clones: Vec<Cloning>,
    /// The question where else a project goes, and those that are on their way there.
    pub placing: Option<crate::placing::Placing>,
    /// The copies that this window began, until they end.
    pub copying: HashMap<ProjectId, crate::making::Copying>,
    /// The dialog that gets a pull request for a new thread.
    pub checkout: Option<crate::checkout::Checkout>,
    pub placed: crate::placing::Placed,
    /// The ports of other computers that are reached from this one.
    pub forwards: crate::forwards::Forwards,
    /// Those that ended since the window is connected. A list that was on its way may still name them.
    pub cloned: HashSet<ProjectId>,
    /// What is made on a server for a new project once its folder is there.
    pub hosting: HashMap<ProjectId, crucible_proto::Publish>,
    /// What would be lost with a worktree, until the user decided.
    pub unsaved: Option<Unsaved>,
    /// The time the user chooses to put threads off until.
    pub snoozing: Option<Custom>,
    /// What the user is asked before threads are deleted.
    pub deleting: Option<Deleting>,
    /// What the user is to be sure about first.
    pub doubt: Option<crate::sure::Doubt>,
    /// The threads that are deleted as soon as something else is done.
    pub doomed: HashMap<ThreadId, Doom>,
    pub going_back: Option<GoingBack>,
    pub leaving: Option<Leaving>,
    /// How often that was asked, and the newest question it answers.
    pub leaving_asked: u64,
    pub leaving_known: u64,
    pub beyond: Beyond,
    /// What the changes of threads are compared to, where the user chose that.
    pub compared_to: HashMap<ThreadId, String>,
    pub against: Against,
    /// When the servers of the threads were last asked what is new there.
    pub(crate) fetched: HashMap<ThreadId, Time>,
    /// The pull request of a thread's branch, as the forge said last.
    pub pull: Option<(ThreadId, Pull)>,
    /// The forge says that this thread's branch has none.
    pub no_pull: Option<ThreadId>,
    pub storage: Storage,
    pub spending: Spending,
    pub machine: Machine,
    /// How short texts are written. `None` as long as the daemon has not said it, also if it cannot.
    pub writing: Option<crucible_proto::WritingNow>,
    pub said: crate::writing::Said,
    /// The services that only write, and what is open about them.
    pub generators: crate::generators::Generators,
    pub guides: crate::guides::Guides,
    /// Threads that get a new title.
    pub retitling: HashSet<ThreadId>,
    /// MCP servers set up in Crucible.
    pub set_up: crate::mcp::Mcp,
    pub secrets: crate::secrets::Secrets,
    pub services: crate::services::Services,
    pub forges: crate::settings::Forges,
    pub archive: crate::settings::Archive,
    /// The user's own team templates.
    pub templates: crate::templates::Templates,
    pub sidebar: bool,
    pub settings: Settings,
    pub updates: crate::updates::Updates,
    pub voice: crate::voice::Voice,
    pub floating: crate::floating::Floating,
    pub shortcuts: Shortcuts,
    /// See [`Kept::shell`].
    pub shell: Option<String>,
    /// What is being changed about the shortcuts.
    pub binding: Binding,
    pub themes: Themes,
    pub theme_port: crate::themes::Port,
    /// The page of the settings that is open.
    pub page: Option<Page>,
    pub problem: Option<Failure>,
    pub asks: Asks,
    pub table: crate::table::Table,
    pub pasted: crate::pasted::Pasted,
    pub wishes: crate::wishes::Wishes,
    /// Whether the user works in this window.
    pub focused: bool,
    pub teller: Option<Teller>,
    /// The threads the system tells of, until the user is back at the window.
    pub unseen: HashSet<ThreadId>,
    pub toasts: crate::toasts::Toasts,
    pub window_place: Option<crate::place::Place>,
    pub screen_places: crate::place::Places,
    /// The thread that is copied by keys or from the palette, which is said once it is done.
    pub said_when_copied: Option<ThreadId>,
    pub quitting: crate::quitting::Quitting,
    /// How the system writes the time of day. Unknown without a real window.
    pub hour_cycle: Option<rune::HourCycle>,
    /// How large the window was last drawn. The view reads the size of the window in points of that.
    pub drawn: Cell<f32>,
    /// How wide and how tall the window was then.
    pub wide: Cell<f32>,
    pub tall: Cell<f32>,
    /// What stood in the window then.
    pub slid: Cell<crate::sliding::Drawn>,
    /// The sides of the small window in the settings are closed.
    pub sample_shut: bool,
    /// Whether the window is dark right now.
    pub dark: Cell<bool>,
    /// Whether there was room for the infos beside the chat.
    pub roomy: Cell<bool>,
}

impl App {
    pub fn new() -> Self {
        let mut app = Self {
            now: clock(),
            tasks: std::collections::HashMap::new(),
            advised: None,
            teams: HashMap::new(),
            templated: HashMap::new(),
            clock,
            here: crate::handing::here(),
            user: crate::access::user(),
            environments: Default::default(),
            hosts: Default::default(),
            list: Sidebar::default(),
            areas: Default::default(),
            way: crate::way::Way::default(),
            link: None,
            memory: None,
            machines: Vec::new(),
            connection: Connection::Connecting,
            breakage: None,
            daemon: Daemon::default(),
            state: State::default(),
            accounts: Vec::new(),
            others: Others::default(),
            scenes: Default::default(),
            notice: None,
            licenses: Default::default(),
            agents: Agents::default(),
            chat: Chat::default(),
            review: Review::new(Settings::default().wrap),
            comments: HashMap::new(),
            viewed: HashMap::new(),
            begun: Vec::new(),
            looking: None,
            terminals: Vec::new(),
            panel: Panel::default(),
            panels: BTreeMap::new(),
            panels_wide: None,
            extent: Extent::default(),
            closed_tabs: Vec::new(),
            bookmarks: Bookmarks::default(),
            eager: Eager::default(),
            strip: Strip::default(),
            lists: Lists::default(),
            links: Default::default(),
            lists_away: HashMap::new(),
            inspected: Inspected::default(),
            files: Browser::default(),
            reads: Reads::default(),
            listing: Listing::default(),
            edits: HashMap::new(),
            editors: Vec::new(),
            editor_menu: MenuState::new(),
            team_menu: MenuState::new(),
            action_menu: MenuState::new(),
            offered_menu: MenuState::new(),
            way_menu: MenuState::new(),
            programs: Vec::new(),
            opening: Vec::new(),
            to_type: Vec::new(),
            heard_terminals: BTreeSet::new(),
            racks: Vec::new(),
            seen: Seen::default(),
            dock: Cell::new(0.0),
            asked_high: Cell::new(0.0),
            closed_high: Cell::new(0.0),
            pill_room: Default::default(),
            pill_above: Cell::new(f32::MAX),
            details: Default::default(),
            info: false,
            bare: BTreeSet::new(),
            visits: Default::default(),
            strains: Default::default(),
            stirs: Default::default(),
            everything: Default::default(),
            head: Head::default(),
            open: None,
            loading: None,
            cleared: HashSet::new(),
            replies: HashMap::new(),
            drifts: crate::drifted::Drifts::default(),
            changes: HashMap::new(),
            drafts: HashMap::new(),
            stash: Stash::default(),
            unsent: Drafts::new(clock()),
            aside: Aside::default(),
            entered: false,
            prefetch: crate::prefetch::Prefetch::default(),
            away: crate::away::Away::default(),
            panel_left: false,
            last_in: HashMap::new(),
            returning: None,
            changes_seen: 0,
            typed_in: HashMap::new(),
            recalled: None,
            blank: TextEdit::new(""),
            attached: HashMap::new(),
            enlarged: None,
            picture_menu: None,
            link_menu: None,
            lost: crate::lost::Lost::default(),
            unanswered: Vec::new(),
            helper: crate::helper::Helper::default(),
            held: None,
            commenting: None,
            background: false,
            written: HashMap::new(),
            enlarged_diagram: None,
            enlarged_page: None,
            pages: crate::html::Pages::default(),
            previews: Default::default(),
            afar: Default::default(),
            pictures: Pictures::default(),
            emblems: Emblems::default(),
            suggestions: crate::suggest::Suggestions::default(),
            math: rune_kit::math::Client::default(),
            dropping: false,
            mentioning: false,
            dropping_folders: false,
            pastes_text: false,
            project: None,
            free: false,
            account: None,
            apart: false,
            also: Vec::new(),
            keeps_all: None,
            base: None,
            origin: None,
            on_branch: None,
            beside: None,
            remote: None,
            work_on: None,
            choosing_place: None,
            coming: None,
            folders: false,
            choosing: None,
            offered_branch: None,
            repositories: HashMap::new(),
            beginnings: Beginnings::default(),
            tracked: Tracked::default(),
            setup: Setup::default(),
            buttons: None,
            lights: None,
            contrast: None,
            page_search: TextEdit::new(""),
            page_hit: 0,
            jumped: None,
            page_searching: false,
            page_list: false,
            page_stepped: false,
            split: Cell::new(false),
            restoring_settings: false,
            arranging: crate::settings::Arranging::default(),
            shaping: Default::default(),
            heard: None,
            title: String::new(),
            language: None,
            picks: Default::default(),
            hidden: BTreeSet::new(),
            usual: BTreeMap::new(),
            limits_asked: None,
            starred: BTreeSet::new(),
            last_merge: None,
            modes: None,
            all_waiting: false,
            listed: None,
            pulls: Pulls::default(),
            ahead: crate::ahead::Ahead::default(),
            ready: crate::ready::Ready::default(),
            forge_memory: crate::heard::Keeping::default(),
            peek: None,
            pointing: None,
            over_link: None,
            history: crate::history::History::default(),
            stand: crate::stand::Stand::default(),
            releases: crate::releases::Releases::default(),
            settled: Default::default(),
            reviews: Default::default(),
            board: None,
            pull_list: Default::default(),
            merges: Default::default(),
            runs: crate::runs::Runs::default(),
            sync: crate::sync::Sync::default(),
            issues: crate::issues::Issues::default(),
            issue_list: Default::default(),
            inbox: crate::inbox::Inbox::default(),
            herald: None,
            typefaces: crate::typefaces::Choosing::default(),
            folds: crate::settings::Folds::default(),
            settle_days: rune_kit::NumberFieldState::empty(),
            tuning: Default::default(),
            days: Default::default(),
            draft_days: None,
            trees_folder: TextEdit::new(""),
            laters: Default::default(),
            folder: TextEdit::new(""),
            browser_written: Default::default(),
            profiles: HashMap::new(),
            popped: None,
            pill_open: false,
            pill: Default::default(),
            became_file: None,
            talks: Cell::new(true),
            scope: None,
            scope_home: None,
            scope_search: TextEdit::new(""),
            project_name: TextEdit::new(""),
            picturing: None,
            wished: false,
            stands_in: None,
            #[cfg(debug_assertions)]
            gallery: false,
            picker: None,
            menus: Menus::default(),
            start: Start::default(),
            servers: Vec::new(),
            palette: None,
            area: None,
            editing: None,
            setups: HashMap::new(),
            declared: HashMap::new(),
            skills: HashMap::new(),
            mcp: HashMap::new(),
            plugins: HashMap::new(),
            declined: HashMap::new(),
            preparing: None,
            moving: None,
            relocating: None,
            becoming: Vec::new(),
            recents: crate::recent::Recents::default(),
            handing: None,
            handing_later: Vec::new(),
            fetching: Vec::new(),
            first_there: None,
            vms: Default::default(),
            screen: None,
            screens: Default::default(),
            own_screens: Default::default(),
            browser: Default::default(),
            clones: Vec::new(),
            placing: None,
            copying: HashMap::new(),
            checkout: None,
            placed: crate::placing::Placed::default(),
            forwards: crate::forwards::Forwards::default(),
            cloned: HashSet::new(),
            hosting: HashMap::new(),
            unsaved: None,
            snoozing: None,
            deleting: None,
            doubt: None,
            doomed: HashMap::new(),
            going_back: None,
            leaving: None,
            leaving_asked: 0,
            leaving_known: 0,
            beyond: Beyond::default(),
            fetched: HashMap::new(),
            compared_to: HashMap::new(),
            against: Against::default(),
            pull: None,
            no_pull: None,
            storage: Storage::default(),
            spending: Spending::default(),
            machine: Machine::default(),
            writing: None,
            guides: Default::default(),
            said: Default::default(),
            generators: Default::default(),
            secrets: Default::default(),
            retitling: HashSet::new(),
            set_up: crate::mcp::Mcp::default(),
            services: crate::services::Services::default(),
            forges: crate::settings::Forges::default(),
            archive: Default::default(),
            templates: crate::templates::Templates::default(),
            sidebar: true,
            settings: Settings::default(),
            updates: Default::default(),
            voice: Default::default(),
            floating: Default::default(),
            shortcuts: Shortcuts::default(),
            shell: None,
            binding: Binding::default(),
            themes: Themes::default(),
            theme_port: crate::themes::Port::default(),
            page: None,
            drawn: Cell::new(1.0),
            wide: Cell::new(0.0),
            tall: Cell::new(0.0),
            slid: Cell::default(),
            sample_shut: false,
            dark: Cell::new(false),
            roomy: Cell::new(false),
            problem: None,
            asks: Asks::default(),
            table: Default::default(),
            pasted: Default::default(),
            wishes: Default::default(),
            focused: true,
            teller: None,
            unseen: HashSet::new(),
            toasts: crate::toasts::Toasts::default(),
            window_place: None,
            screen_places: Default::default(),
            said_when_copied: None,
            quitting: crate::quitting::Quitting::default(),
            hour_cycle: None,
        };
        app.settle_changes();
        app
    }

    /// How changes begin.
    fn settle_changes(&mut self) {
        self.review.ignore_space(self.settings.hides_space);
        self.review.fold_new(self.settings.folds_files);
        self.review.set_wrap(self.settings.wrap);
    }

    /// Continues where the last window stopped, and writes down what changes from now on.
    pub fn remember(&mut self, folder: &Path) -> anyhow::Result<()> {
        let (memory, kept) = Memory::open(folder)?;
        self.afar.start(folder);
        self.recall_heard(folder);
        let drafts = kept.drafts.into_iter().map(|(thread, text)| (Some(thread), text));
        for (thread, text) in drafts.chain([(None, kept.draft)]).filter(|it| !it.1.is_empty()) {
            let edit = self.editing(text);
            self.drafts.entry(thread).or_insert(edit);
        }
        let attached = kept.attached_to.into_iter().map(|(thread, files)| (Some(thread), files));
        for (draft, files) in attached.chain([(None, kept.attached)]).filter(|it| !it.1.is_empty()) {
            self.attached.entry(draft).or_default().files = files;
        }
        self.stash.kept = kept.stash;
        self.remember_unsent(kept.unsent, kept.writing);
        self.window_place = self.window_place.or(kept.window);
        self.screen_places = kept.screens;
        self.list.grouping = kept.grouping;
        self.list.folded = kept.folded;
        (self.list.used, self.list.stale) = (kept.used, kept.stale);
        self.list.reminders = kept.reminders;
        self.list.reviewed = kept.reviewed;
        self.list.closed = kept.closed.into_iter().collect();
        // Whoever had dragged them before there was a choice keeps that order.
        let dragged = if kept.projects.is_empty() { Order::default() } else { Order::Own };
        self.list.order = kept.order.unwrap_or(dragged);
        self.list.projects = kept.projects;
        self.list.pins = kept.pins;
        (self.list.snoozed, self.list.settled) = (kept.snoozed, kept.settled);
        self.list.pulls.extend(kept.seen_pulls);
        self.list.only.projects = kept.scope;
        (self.areas.all, self.areas.chosen) = (kept.areas, kept.area);
        self.list.only.without = kept.without.into_iter().map(|it| it.map(Into::into)).collect();
        self.list.kin = kept.kin.into_iter().collect();
        self.list.rules = kept.rules.into_iter().collect();
        self.sidebar = !kept.narrow;
        self.list.edge.wide = kept.wide;
        self.bare = kept.bare;
        self.visits = kept.visits;
        self.list.searched = kept.searched;
        self.strains.hidden = kept.strains;
        self.list.quiet_limits = kept.quiet_limits;
        self.everything.kept = kept.updating;
        self.racks = kept.terminals;
        self.panels = kept.panels;
        self.panels.values_mut().for_each(Panel::leave_outside);
        self.panels_wide = kept.panels_wide;
        self.extent = kept.extent;
        self.closed_tabs = kept.closed_tabs;
        self.review.set_split(kept.split);
        self.review.set_aside(kept.aside);
        self.files.set_habits(kept.files);
        self.settings = kept.settings;
        self.list.layout = kept.rows;
        self.details.order = kept.details;
        self.details.turned = kept.turned;
        self.details.programs = kept.programs;
        if let Some(below) = self.settings.below.take() {
            self.settings.two_lines = below != Below::Nothing;
            self.list.layout = Layout::after(below);
        }
        self.settle_changes();
        self.spending.shown = kept.usage;
        self.pull_list.search = TextEdit::new(&kept.pulls.words);
        self.pull_list.wanted = kept.pulls;
        self.pull_list.views.kept = kept.pull_views;
        self.issue_list.search = TextEdit::new(&kept.issues.words);
        self.issue_list.wanted = kept.issues;
        self.issue_list.views.kept = kept.issue_views;
        self.shortcuts = kept.shortcuts;
        self.shell = kept.shell;
        self.voice.wanted = kept.voice;
        self.hidden = kept.hidden;
        self.starred = kept.starred;
        self.last_merge = kept.merging;
        self.usual = kept.usual;
        self.themes = Themes::read(kept.themes);
        self.comments.extend(kept.comments);
        self.viewed.extend(kept.viewed);
        self.begun = kept.begun;
        self.edits.extend(kept.edits);
        self.start.wanted = !kept.started;
        self.memory = Some(memory);
        self.machines = kept.machines;
        self.compared_to = kept.bases.into_iter().collect();
        self.beyond.pins = kept.repositories;
        self.environments.kept = kept.environments;
        Ok(())
    }

    pub fn kept(&self) -> memory::Kept {
        let threads = self.attached.keys().chain(self.drafts.keys());
        let threads = threads.filter(|it| it.is_none_or(|it| !self.asks.names(it)));
        let attached = threads.filter_map(|it| Some(((*it)?, self.own_files(*it).to_vec())));
        memory::Kept {
            draft: String::new(),
            unsent: self.kept_unsent(),
            writing: self.written_draft(),
            drafts: self.drafts.keys().filter_map(|it| Some(((*it)?, self.draft_of(*it)?))).collect(),
            attached: Vec::new(),
            attached_to: attached.filter(|it| !it.1.is_empty()).collect(),
            stash: self.stash.kept.clone(),
            grouping: self.list.grouping,
            folded: self.list.folded.clone(),
            used: self.list.used,
            stale: self.list.stale,
            reminders: self.list.reminders.clone(),
            reviewed: self.list.reviewed.clone(),
            closed: self.list.closed.iter().copied().collect(),
            order: Some(self.list.order),
            window: self.window_place,
            screens: self.screen_places.clone(),
            projects: self.list.projects.clone(),
            pins: self.list.pins.clone(),
            snoozed: self.list.snoozed,
            settled: self.list.settled,
            seen_pulls: self.seen_pulls(),
            scope: self.scoped(),
            areas: self.areas.all.clone(),
            area: self.areas.chosen.clone(),
            without: self.list.only.without.iter().map(|it| it.as_deref().map(str::to_owned)).collect(),
            kin: self.list.kin.iter().map(|(id, it)| (*id, it.clone())).collect(),
            rules: self.list.rules.iter().map(|(id, it)| (*id, *it)).collect(),
            narrow: !self.sidebar,
            wide: self.list.edge.wide,
            visits: self.visits.clone(),
            strains: self.strains.hidden.clone(),
            quiet_limits: self.list.quiet_limits.clone(),
            searched: self.list.searched.clone(),
            updating: self.everything.kept.clone(),
            bare: self.bare.iter().filter(|it| self.state.threads.contains_key(it)).copied().collect(),
            terminals: self.racks.iter().filter(|it| self.keeps_rack(it)).cloned().collect(),
            started: !self.start.wanted,
            panels: {
                let open = self.open.map(|it| (it, self.panel.clone())).filter(|it| it.1.is_worth_keeping());
                let others = self.panels.iter().map(|(thread, it)| (*thread, it.clone()));
                others.chain(open).filter(|it| self.state.threads.contains_key(&it.0)).collect()
            },
            panels_wide: self.panels_wide,
            extent: self.extent,
            closed_tabs: self.closed_tabs.clone(),
            split: self.review.is_split(),
            aside: self.review.aside(),
            files: self.files.habits(),
            settings: self.settings,
            rows: self.list.layout.clone(),
            details: self.details.order.clone(),
            turned: self.details.turned.clone(),
            programs: self.details.programs.clone(),
            usage: self.spending.shown.clone(),
            pulls: self.pull_list.wanted.clone(),
            pull_views: self.pull_list.views.kept.clone(),
            issues: self.issue_list.wanted.clone(),
            issue_views: self.issue_list.views.kept.clone(),
            shortcuts: self.shortcuts.clone(),
            shell: self.shell.clone(),
            voice: self.voice.wanted.clone(),
            machines: self.others.all.iter().map(|it| it.address.to_string()).collect(),
            environments: self.environments.kept.clone(),
            hidden: self.hidden.clone(),
            starred: self.starred.clone(),
            merging: self.last_merge,
            usual: self.usual.clone(),
            themes: self.themes.kept(),
            viewed: {
                let open = self.open.map(|it| (it, self.review.viewed().to_vec()));
                let others = self.viewed.iter().map(|(thread, it)| (*thread, it.clone()));
                others.chain(open).filter(|it| !it.1.is_empty()).collect()
            },
            bases: {
                let there = self.compared_to.iter().filter(|it| self.state.threads.contains_key(it.0));
                there.map(|(thread, base)| (*thread, base.clone())).collect()
            },
            repositories: {
                let there = self.beyond.pins.iter().filter(|it| self.state.threads.contains_key(it.0));
                there.map(|(thread, all)| (*thread, all.clone())).collect()
            },
            begun: self.all_begun(),
            comments: {
                let open = || self.review.comments().into_iter().chain(self.comments_beyond()).collect();
                let open = self.open.map(|it| (it, open()));
                let others = self.comments.iter().map(|(thread, it)| (*thread, it.clone()));
                others.chain(open).filter(|it| !it.1.is_empty()).collect()
            },
            edits: {
                let open = self.open.map(|it| (it, self.files.edits()));
                let others = self.edits.iter().map(|(thread, it)| (*thread, it.clone()));
                others.chain(open).filter(|it| !it.1.is_empty()).collect()
            },
        }
    }

    /// Writes down what the next window should know.
    pub fn save(&mut self) {
        let kept = self.kept();
        if let Some(Err(error)) = self.memory.as_mut().map(|it| it.save(kept)) {
            self.problem = Some(own(&error));
        }
    }

    /// Keeps the times right and what was typed safe. Says whether the window has to be drawn again.
    pub fn tick(&mut self, _: f64, tx: &mut Tx) -> bool {
        self.reveal(tx);
        self.keep_bookmark(tx);
        // A thread that was fetched ahead is there without any news.
        self.chat.arrive(tx);
        let went_on = self.go_on(tx);
        self.speak(tx);
        self.enter_thread(tx);
        self.note_typing(tx);
        self.focus_aside(tx);
        let filtered =
            self.chat.show_calls(self.settings.calls) | self.aside.chat.show_calls(self.settings.calls);
        let now = (self.clock)();
        let (written, rest) = self.chat.keep_pace(self.settings.pace, now);
        let aside = self.aside.chat.keep_pace(self.settings.pace, now);
        let written = written | aside.0;
        if let Some(rest) = rest.into_iter().chain(aside.1).min() {
            tx.wake_after(Duration::from_millis(rest.max(1)));
        }
        self.tell_screens_wishes();
        self.tell_own_screens();
        let problem = self.problem.is_some();
        self.seek_in_pull(tx);
        self.keep_prefetch(now);
        self.keep_heard(now);
        self.fetch_outputs();
        self.fetch_earlier();
        let forgot = self.forget_notice(now, tx)
            | self.keep_shifts(now, tx)
            | self.keep_away(now, tx)
            | self.keep_did(now, tx)
            | self.keep_beyond(now, tx)
            | self.keep_toasts(tx)
            | self.keep_quitting(tx)
            | self.keep_jump(now, tx)
            | self.keep_uses(now, tx)
            | self.keep_recent(now, tx)
            | self.keep_zoom(tx)
            | self.seen.pull(tx)
            | self.keep_checkout(now, tx)
            | self.keep_typed(tx)
            | self.keep_previews(tx)
            | self.keep_voice(now, tx)
            | self.keep_wave(tx)
            | self.keep_done(now, tx)
            | self.keep_stash(now, tx)
            | self.keep_everything(now, tx);
        let reviews = [&mut self.review, &mut self.pulls.files, &mut self.history.files];
        let forgot = reviews
            .into_iter()
            .chain(self.beyond.review())
            .fold(forgot, |forgot, it| it.poll(tx.clock()) | forgot);
        match self.memory.as_mut().map(|it| it.pause(now)) {
            Some(Some(pause)) => tx.wake_after(Duration::from_millis(pause)),
            Some(None) => self.save(),
            None => {}
        }
        // A server takes a while until it listens, and may end by itself.
        let runs = !self.servers.is_empty()
            || self.chat.working()
            || self.aside.chat.working()
            || self.thread().is_some_and(|it| !it.background.is_empty());
        let pulling = self.pulling();
        let leaves = self.leaving.as_ref().is_some_and(Leaving::busy) || self.beyond.busy();
        let busy = !self.clones.is_empty() || pulling || leaves || self.installing() || self.background;
        let pace = if busy || overview::working(self).next().is_some() {
            1000
        } else if runs {
            PROGRAMS
        } else {
            60_000
        };
        if runs && now / PROGRAMS != self.now / PROGRAMS {
            self.look_at_programs();
        }
        if now / 1000 != self.now / 1000 {
            self.look_at_written();
        }
        if now / pull::AGAIN != self.now / pull::AGAIN {
            self.look_at_pull();
        }
        self.keep_inbox(now);
        self.keep_pulls(now, tx);
        self.keep_queues(now, tx);
        self.keep_issues(now, tx);
        self.keep_live(now, tx);
        self.keep_ahead(now, tx);
        self.keep_ready(now, tx);
        self.keep_peek(now, tx);
        self.keep_news(now, tx);
        self.keep_lists(now, tx);
        self.keep_guides(now, tx);
        self.keep_links(now, tx);
        self.weigh_reviews(now);
        self.keep_suggesting(now, tx);
        self.recall_load(now, tx);
        self.watch_strain(now, tx);
        self.watch_hosts(now, tx);
        self.watch_folder(now, tx);
        let due = now / pace != self.now / pace;
        if due {
            self.pass_to(now);
            self.recall_storage();
            self.recall_spent();
            self.recall_limits(now);
            self.watch_clones();
            self.watch_installs();
            self.keep_updated(now);
            if pulling && let Some(link) = &self.link {
                link.local();
            }
        }
        self.slide_rows(tx);
        self.move_pill(tx);
        tx.wake_after(Duration::from_millis(pace - now % pace));
        // Not only if nothing else is new, since it takes note of them.
        let arrived = self.pictures.arrived()
            | self.emblems.arrived()
            | crate::faces::arrived()
            | self.hear_of_themes(tx);
        // A formula is drawn somewhere else, and takes the place of its source once it is there.
        arrived
            || self.math.changed()
            || due
            || went_on
            || forgot
            || filtered
            || written
            || problem != self.problem.is_some()
    }

    /// What [`hear`](Self::hear) does, in a window that can scroll to what has come.
    pub fn hear_in(&mut self, news: News, tx: &mut Tx) {
        if let News::ToCopy(thread, conversation) = news {
            return self.copy_conversation(thread, &conversation, tx);
        }
        if let News::Copied(copied) = news {
            return crate::screen::put(copied, tx);
        }
        self.hear(news);
        self.slide_rows(tx);
        self.keep_done((self.clock)(), tx);
        self.move_pill(tx);
        if std::mem::take(&mut self.pulls.brought) {
            self.write(tx);
        }
        self.show_forwarded(tx);
        self.browser_heard(tx);
        self.go_onward();
        self.hand_over_now();
        self.fetch_on();
        self.look_for_project();
        self.send_first();
        self.chat.arrive(tx);
        self.focus_aside(tx);
    }

    pub fn hear(&mut self, news: News) {
        self.keep_writing(|app| {
            app.learn_here(news);
            app.meet_beneath();
        });
        self.offer_beside();
        self.replace_daemon();
    }

    pub fn learn(&mut self, news: News) {
        match news {
            News::Within(within, news) => self.learn_beyond(&within, *news),
            News::Update(update) => self.update(*update),
            News::Conversation(thread, conversation) => self.loaded(thread, conversation),
            // Only a window can copy, see above.
            News::ToCopy(..) | News::Copied(_) => {}
            News::Reloaded(thread, parts) => self.reloaded(thread, parts),
            News::Earlier(thread, before, part) => self.earlier_came(thread, before, part),
            News::Output(thread, item, output) => self.output_came(thread, item, &output),
            News::Accounts(accounts) => self.accounts_known(accounts),
            News::Other(address, update) => self.hear_other(&address, *update),
            News::OtherAccounts(address, accounts) => self.accounts_known_of(&address, accounts),
            News::OtherLoad(address, load) => self.load_known_of(&address, load.ok()),
            News::Looked(host, found) => self.looked(&host, found),
            News::Renewed(address, result) => self.renewed(&address, result),
            News::Forwarded(address, port, result) => self.forwarded(address, port, result),
            News::Keys(host, keys) => self.keys_known(&host, keys),
            News::Reached(address, result) => self.repository_reached(&address, result),
            News::Folder(address, path, folder) => {
                self.tracked_folder_known(&path, &folder);
                self.folder_known(address.as_deref(), &path, folder);
            }
            News::Repository(project, repository, fresh) => self.repository_known(project, repository, fresh),
            News::ProjectFolders(project, listed) => self.tracked_known(project, listed),
            News::Initialized(project, result) => self.initialized(project, result),
            News::Underway(thread, way) => self.underway(thread, way),
            News::MovedThread(thread, result) => self.moved_thread(thread, result),
            News::Switched(thread, result) => self.switched(thread, result),
            News::Relocated(thread, result) => self.relocated(thread, result),
            News::Rehomed(result) => self.rehomed(result),
            News::Stands(thread, path, found) => self.folder_seen(thread, path, found),
            News::Setup(project, known) => self.setup_known(project, known),
            News::Declared(project, actions) => drop(self.declared.insert(project, actions)),
            News::PageDrawn(asked, drawn) => self.page_drawn(asked, drawn),
            News::AgentSessions(asked, answer) => self.sessions_known(asked, answer),
            News::KnownProjects(projects) => self.projects_found(projects),
            News::Brought(project, result) => self.threads_brought(project, result),
            News::Listening(thread, programs) => {
                if self.open == Some(thread) {
                    self.servers = programs;
                }
            }
            News::Written(thread, task, text) => self.saw_written(thread, task, text),
            News::Skills(of, skills, servers, plugins) => {
                self.mcp.insert(of.clone(), servers);
                self.plugins.insert(of.clone(), plugins);
                self.skills.insert(of, skills);
            }
            News::Stirred(thread, watched) => self.stirred(thread, watched),
            News::Compared(thread, found) => self.compared_known(thread, found),
            News::Changes(thread, changes) => self.changed(thread, changes),
            News::Worth(thread, turn, changes) => self.changes_offered(thread, turn, changes),
            News::Weighed(thread, turn, weight) => self.reviews_weighed(thread, turn, weight),
            News::RemovedWorktree(tree, result) => self.removed_worktree(tree, result),
            News::ChangesSince(thread, since, changes) => self.may_go_back(thread, since, changes),
            News::Storage(result) => self.storage_measured(result),
            News::Cleared(result) => self.storage_cleared(result),
            News::Prices(home, result) => self.prices_known(home, result),
            News::Quotas(home, result) => self.quotas_known(home, result),
            News::LimitsReset(home, account, result) => self.limits_reset(home, account, result),
            News::Spent(home, result) => self.spent_known(home, result),
            News::Elsewhere(home, result) => self.elsewhere_known(home, result),
            News::Machine(result) => self.machine_known(result),
            News::Local(result) => (self.machine.local, self.machine.acting) = (Some(result), None),
            News::LocalFailed(failure) => {
                (self.machine.acting, self.machine.model_failed) = (None, Some(failure))
            }
            News::Load(result) => {
                self.machine.load = result.ok();
                self.weighed(&None, self.machine.load.clone().as_ref());
            }
            News::Hand(answer) => self.handed(answer),
            News::Vms(home, answer, acted) => self.vms_known(home, answer, acted),
            News::Hosts(home, asked, said) => self.hosts_said(home, asked, said),
            News::ToolGroups(off, leaves) => {
                (self.machine.groups_off, self.machine.leaves) = (Some(off), leaves);
            }
            News::Writing(now) => self.writing_known(*now),
            News::Guide(url, now) => self.guide_known(url, *now),
            News::GuideBegun(project, number, begun) => self.guide_begun(project, number, begun),
            News::Retitled(thread, failed) => {
                self.retitling.remove(&thread);
                if let Some(failure) = failed {
                    self.learn(News::Problem(failure));
                }
            }
            News::AccountTasks(limits) => self.agents.task_limits = Some(limits),
            News::ModelClasses(classes) => self.agents.classes = Some(classes),
            News::Installs(installs) => {
                self.agents.care.installs = installs;
                self.programs_known(&None);
            }
            News::OtherInstalls(address, installs) => {
                if let Some(other) = self.others.get_mut(&address) {
                    other.installs = installs;
                }
                self.programs_known(&Some(address));
            }
            News::ProgramInstalled(home, provider, refused) => {
                self.program_installed(&home, &provider, refused);
            }
            News::Upkeep(upkeep, checked) => {
                (self.agents.care.upkeep, self.agents.care.checked) = (Some(upkeep), checked);
            }
            News::Mcp(answer) => self.mcp_known(answer),
            News::McpFound(answer) => self.set_up.found = Some(answer),
            News::McpTroubles(answer) => self.troubles_known(answer),
            News::McpSign(number, answer) => self.mcp_signs_said(number, answer),
            News::SecretStores(answer) => self.secret_stores_known(answer),
            News::SecretChecked(secret, answer) => self.secret_checked(&secret, answer),
            News::KeyKept(draft, number, answer) => self.key_kept(draft, number, answer),
            News::SecretGiven(id, answer) => self.secret_given(id, answer),
            News::Services(sent, answer) => self.services_known(sent, answer),
            News::Generators(number, answer) => self.generators_said(number, answer),
            News::Registry(number, answer) => self.registry_said(number, answer),
            News::AccountAdded(answer) => self.account_added(answer),
            News::Forges(answer) => self.forges_known(answer),
            News::Templates(Ok(list)) => (self.templates.list, self.templates.failed) = (Some(list), None),
            News::Templates(Err(failure)) => {
                self.templates.failed = Some(failure);
                self.look_at_templates();
            }
            News::Tasks(home, tasks, advised, teams, templated) => {
                // Each computer only knows of its own threads.
                let homes = self.others.homes.clone();
                let stays = |it: &ThreadId| homes.of(Thing::Thread(*it)) != home;
                self.templated.retain(|it, _| stays(it));
                self.templated.extend(templated);
                self.tasks.retain(|it, _| stays(it));
                self.tasks.extend(tasks.into_iter().map(|it| (it.child, it.parent)));
                let known = self.advised.get_or_insert_default();
                known.retain(stays);
                known.extend(advised);
                self.teams.retain(|it, _| stays(it));
                self.teams.extend(teams);
            }
            News::LastStorage(found) => self.storage_known(found),
            News::Cleaned(path, result) => self.storage_cleaned(&path, result),
            News::Outgoing(thread, asked, found) => self.outgoing_answered(thread, asked, found),
            News::Committed(thread, found) => self.committed(thread, found),
            News::CaughtUp(thread, result) => self.caught_up(thread, result),
            News::GithubYear(found) => self.year_known(found),
            News::ForgeHosts(found) => self.forge_hosts_known(found),
            News::Published(thread, result) => self.published(thread, result),
            News::Hosted(kind, result) => self.project_hosted(kind, result),
            News::Uncommitted(thread, found) => self.uncommitted_known(thread, found),
            News::Pull(thread, pull, missing) => self.pulled(thread, pull, missing),
            News::Pulls(project, asked, found) => {
                self.saw_pulls(found.as_ref().map_or(&[], |it| &it.pulls));
                self.namable_pulls(project, &asked, &found);
                self.graph_pulls_known(project, &asked, &found);
                self.pulls_known(project, asked, found);
            }
            News::PullDetail(project, number, result) => {
                self.checkout_known(project, number, &result);
                self.saw_pull(project, &result);
                self.quick_detail_known((project, number), &result);
                self.linked_pull_known(project, number, &result);
                self.live_detail_known((project, number), &result);
                self.pull_detail_known(project, number, result);
            }
            News::PullKinds(project, number, kinds) => self.pull_kinds_known((project, number), kinds),
            News::CheckLog(url, log) => {
                self.run_log_known(&url, log.clone());
                self.log_known(&url, log);
            }
            News::PullArtifacts(project, number, page, found) => {
                self.pull_artifacts_known((project, number), &page, found);
            }
            News::PullDiff(project, number, commit, found) => {
                if commit.is_none() {
                    self.live_diff_known((project, number), &found);
                }
                self.pull_diff_known(project, number, commit.as_deref(), found);
            }
            News::PullActed(project, number, act, done) => self.pull_acted(project, number, &act, done),
            News::PullTaken(project, number, taken) => self.pull_taken(project, number, taken),
            News::MergeQueue(project, turn, act, found) => {
                self.queue_known(project, turn, act.as_ref(), found);
            }
            News::Graph(project, lines, found) => self.graph_known(project, lines, found),
            News::History(project, file, found) => self.history_known(project, file.as_deref(), found),
            News::Steps(project, found) => self.steps_known(project, found),
            News::Blame(project, file, found) => self.blame_known(project, &file, found),
            News::WentBack(project, done) => self.went_back(project, done),
            News::CommitDiff(project, id, since, found) => {
                self.commit_diff_known(project, &id, since.as_deref(), found);
            }
            News::Names(project, found) => self.names_known(project, found),
            News::Releases(project, found) => self.releases_known(project, found),
            News::Runs(project, found) => self.runs_known(project, found),
            News::RunDetail(project, run, found) => self.run_detail_known(project, run, found),
            News::ActedOnRun(project, run, done) => self.acted_on_run(project, run, done),
            News::Inbox(all, participating, found) => self.inbox_known(all, participating, found),
            News::NoticesChanged(ids, done) => self.notices_changed(&ids, done),
            News::Issues(project, asked, found) => {
                self.saw_issues(project, found.as_ref().map_or(&[], |it| &it.issues));
                self.namable_issues(project, &asked, &found);
                self.issues_known(project, asked, found);
            }
            News::IssueDetail(project, number, found) => {
                self.saw_issue(project, &found);
                self.linked_issue_known(project, number, &found);
                self.issue_detail_known(project, number, found);
            }
            News::IssueCreated(project, found) => self.issue_created(project, found),
            News::IssueTemplates(project, found) => self.issue_templates_known(project, found),
            News::IssueChanged(project, number, act, done) => self.issue_changed(project, number, act, done),
            News::Tracking(project, found, synced) => self.tracking_known(project, found, synced),
            News::ReleaseDetail(project, tag, found) => self.release_detail_known(project, tag, found),
            News::ReleaseChanged(project, saved, done) => self.release_changed(project, saved, done),
            News::ReleaseNotes(project, found) => self.release_notes_known(project, found),
            News::FilesAt(project, at, found) => self.stand_known(project, &at, found),
            News::PullFile(commit, path, found) => {
                self.pull_text_known(&commit, &path, &found);
                // Without it, the lines around an excerpt stay hidden, and nothing else is missing.
                if let Ok(Some(text)) = found {
                    self.pull_file_known(&commit, path, text);
                }
            }
            News::FileAt(project, commit, path, found) => {
                self.stand_file_known(project, &commit, &path, found)
            }
            News::Reviewed(project, number, done) => self.reviewed(project, number, done),
            News::PullOptions(project, found) => {
                self.saw_people(project, &found);
                self.pull_choices_known(project, found.as_ref().ok());
                self.issue_choices_known(project, found.as_ref().ok());
                self.pull_options_known(project, &found);
            }
            News::Suggested(project, what, words, found) => {
                let people = found.iter().flat_map(|it| &it.people);
                self.seen_in(project, people.map(|it| &it.login));
                self.suggested(project, what, &words, found);
            }
            News::PullEdited(project, number, done) => self.pull_edited(project, number, done),
            News::MergedOnPage(project, number, act, done) => self.merged_on_page(project, number, act, done),
            News::Discussed(project, number, discussion, act, done) => {
                self.discussed(project, number, &discussion, &act, done);
            }
            News::Pulled(thread, result) => self.acted_on_pull(thread, result),
            News::Left(thread, result) => self.left(thread, result),
            News::Restored(thread, before) => self.restored(thread, before),
            News::Discarded { thread, paths, since, before } => self.discarded(thread, paths, since, before),
            News::Watching(id, watching) => {
                if let Some((_, pane)) = self.panes().find(|it| it.0 == id) {
                    pane.connect(move |data| watching.send(data));
                }
            }
            News::Attached(draft, result) => self.taken(draft, result),
            News::DrawnOver(draft, over, result) => self.drawn(draft, &over, result),
            News::NotOpened(id, problem) => {
                self.terminal_failed(id);
                self.problem = Some(problem);
            }
            News::Programs(programs) => self.programs = programs,
            News::FileChanged(thread, change, result) => self.file_changed(thread, change, result),
            News::Found(thread, words, how, result) => self.contents_found(thread, words, how, result),
            News::Said(words, seeker, result) => self.said_found(words, seeker, result),
            News::Clones(home, clones) => self.clones_known(&home, clones),
            News::Ignored(project, words, listed) => self.ignored_known(project, words, listed),
            News::Clonable(project, folders) => self.clonable_known(project, folders),
            News::Placed(project, result) => self.placed(project, result),
            News::Beside(clone, name, result) => self.cloned_beside(clone, &name, result),
            News::Made(project, result) => self.made(project, result),
            News::Mentionable(place, paths) => self.mentionable(place, paths),
            News::Files(thread, result) => self.files_listed(thread, result),
            News::File(thread, path, asked, content) => self.file_read(thread, &path, asked, content),
            News::Fetching(number) => self.fetching(number),
            News::Fetched(number, result) => self.fetched(number, result),
            News::WrittenFile(thread, path, done) => self.file_written(thread, path, done),
            News::SavedFile(thread, path, result) => self.file_saved(thread, &path, result),
            News::RestoredDatabase(result) => self.restored_database(result),
            // Being here is enough: the window is drawn again.
            News::Drawn => self.browser_seen(),
            News::NoWindow => self.no_window(),
            News::NoDesktop(home, shown) => self.no_desktop(&home, &shown),
            News::ProfileCleared(profile, done) => self.profile_cleared(profile, done),
            News::Browsed(home, tabs) => self.browsed(home, tabs),
            News::BrowserShown(tab, shown) => self.browser_shown(&tab, shown),
            News::Screening(shown, screening) => self.screening(&shown, screening),
            News::Problem(problem) => {
                self.agents.checking = false;
                self.coming = None;
                // What is shown is old then.
                if problem.reason == Some(Reason::Moved) {
                    self.look_at_changes();
                }
                // A damaged database has its own page, and this may only arrive once it is restored.
                if problem.reason != Some(Reason::Broken) {
                    self.problem = Some(problem);
                }
            }
        }
    }

    /// From now on everything goes through this, also to the other computers of last time.
    pub fn connect(&mut self, link: Link) {
        self.others.homes = link.homes.clone();
        self.link = Some(link);
        let machines = std::mem::take(&mut self.machines);
        self.join(machines);
    }

    /// Asks for what the daemon only says when it is asked.
    fn look_up(&mut self) {
        // One whose end is only a lost connection goes on.
        self.cloned.clear();
        if let Some(link) = &self.link {
            link.accounts(Call::Accounts);
            link.programs();
            link.clones(None);
        }
        self.storage.asked = None;
        self.recall_storage();
        self.spending.recalled = None;
        self.recall_spent();
    }

    /// The daemon answers. That it did not for a while is no longer worth a word.
    fn daemon_answers(&mut self) {
        self.connection = Connection::Connected;
        self.problem.take_if(|it| crate::reason::is_lost(it));
        self.say_unanswered(None);
    }

    fn update(&mut self, update: Update) {
        match update {
            Update::Snapshot { overview, .. } => {
                self.daemon_answers();
                self.breakage = None;
                self.take_over(None, overview);
                self.defaults_known();
                self.trees_known();
                self.name_known();
                self.look_up();
                self.ask_care(false);
                self.ask_hosts_of(None);
                // What can be read from them is offered in many places.
                self.ask_secret_stores();
                self.ask_kin();
                self.refreshed(None);
            }
            Update::Met { version, built } => self.daemon.met(version, built),
            Update::Broken(broken) => {
                self.connection = Connection::Broken;
                self.breakage = Some(Breakage { broken, restoring: None });
            }
            Update::Resumed => {
                self.daemon_answers();
                // Answers that were on their way are lost.
                self.look_up();
                self.ask_hosts_of(None);
                self.ask_kin();
                self.resumed(None);
            }
            Update::Terminals { terminals } => {
                self.daemon.counted = true;
                self.terminals_of(None, terminals);
            }
            Update::AccountsChanged => {
                if let Some(link) = &self.link {
                    link.accounts(Call::Accounts);
                }
            }
            Update::Unanswered { call, sent } => self.note_unanswered(None, &call, sent),
            Update::Disconnected { .. } => self.connection = Connection::Lost,
            Update::Event { seq, event } => self.happened(seq, event),
        }
    }

    /// Whether what is open belongs to this computer, `None` for the one of the window.
    fn is_at(&self, machine: Option<&Arc<str>>) -> bool {
        self.open.is_none_or(|it| self.others.homes.of(Thing::Thread(it)).as_ref() == machine)
    }

    /// Whether the conversation of the open thread is still to come.
    pub fn is_loading(&self) -> bool {
        self.loading.is_some()
    }

    /// The connection is there again, and nothing was missed but answers.
    pub fn resumed(&mut self, machine: Option<&Arc<str>>) {
        if self.is_at(machine) {
            self.stirs_lost();
        }
        self.drop_ahead();
        if self.loading.is_some() && self.is_at(machine) {
            self.load();
        }
        if self.aside.loading.is_some() {
            self.load_aside_again(machine);
        }
        self.chat.ask_earlier_again();
        self.aside.chat.ask_earlier_again();
    }

    /// Everything about a computer was said anew.
    pub fn refreshed(&mut self, machine: Option<&Arc<str>>) {
        if self.is_at(machine) {
            self.stirs_lost();
        }
        self.drop_ahead();
        if self.open.is_some_and(|it| !self.state.threads.contains_key(&it)) && self.is_at(machine) {
            self.new_thread(None);
        }
        self.load_aside_again(machine);
        if self.is_at(machine) {
            // Events were missed, so the open conversation may have moved on.
            self.load();
            self.look_at_changes();
            self.listing = Listing::default();
            self.files.contents_lost();
            self.said_lost();
            self.look_at_files();
            self.look_at_project();
        }
    }

    /// Something happened on one of the computers.
    pub fn happened(&mut self, seq: u64, event: Event) {
        self.tell(&event);
        // A new thread may be a subagent's.
        if let Event::Thread(it) = &event
            && !self.state.threads.contains_key(&it.id)
            && let Some(link) = &self.link
        {
            link.tasks(self.others.homes.of(Thing::Thread(it.id)).as_deref());
        }
        // What a subagent does since an older turn is not what the agent is at.
        let newest = |it: &Item| self.state.turns.get(&it.thread).is_none_or(|turn| turn.id == it.turn);
        if let Event::Item(item @ Item { thread, kind: ItemKind::Tool(tool), .. }) = &event
            && newest(item)
        {
            self.list.steps.insert(*thread, tool.title.clone());
        }
        if let Event::Item(item) = &event {
            self.float_opened(item);
        }
        if let Event::ThreadRemoved(thread) = &event {
            self.thread_is_gone(*thread);
            self.forget_float(*thread);
        }
        let order = self.order_before(&event);
        self.state.apply(&event);
        if let Some(order) = order {
            self.note_shifts(&order);
        }
        match &event {
            Event::Thread(thread) => self.mind_change(thread.id),
            Event::Defaults(_) => self.defaults_known(),
            Event::Trees(_) => self.trees_known(),
            Event::ProjectRemoved(it) => self.project_is_gone(*it),
            Event::Project(it) => {
                self.became(it.id);
                self.name_known();
                self.look_at_kin();
                let shown = self.thread().is_some_and(|thread| thread.project == Some(it.id));
                if shown || self.scope() == Some(it.id) {
                    self.look_at_tracked(it.id);
                }
            }
            _ => {}
        }
        if let Event::Turn(turn) = &event
            && !turn.state.is_active()
        {
            self.came_to_rest(turn.thread);
            self.live_worked(turn.thread);
        }
        // What it used is known now, and the list says so at its next look.
        if matches!(&event, Event::Turn(it) if !it.state.is_active()) {
            self.spending.recalled = None;
        }
        if matches!(&event, Event::Project(it) if Some(it.id) == self.project()) {
            self.look_at_project();
        }
        if self.may_change_files(&event) {
            self.look_at_programs();
            self.look_at_changes();
            self.look_at_files();
            if matches!(event, Event::Turn(_)) {
                self.look_at_project();
            }
        }
        self.aside_happened(seq, &event);
        self.happened_ahead(seq, &event);
        if let Some(loading) = &mut self.loading {
            loading.missed.push((seq, event));
        } else {
            self.chat.apply(seq, &event);
            if matches!(event, Event::Item(_) | Event::Turn(_) | Event::Thread(_)) {
                self.look_at_helper();
            }
        }
        self.keep_asks();
        self.keep_background();
        self.arrived();
        self.read();
    }

    pub fn loaded(&mut self, thread: ThreadId, conversation: Conversation) {
        if self
            .loading
            .as_ref()
            .is_some_and(|it| it.thread == thread && (!it.anew || conversation.earlier.is_none()))
        {
            self.show_loaded(vec![conversation]);
        } else if self.aside_waits_for(thread, false) {
            self.aside_loaded(vec![conversation]);
        } else {
            self.came_ahead(thread, conversation);
        }
    }

    /// All of a conversation that is shown already.
    pub fn reloaded(&mut self, thread: ThreadId, parts: Vec<Conversation>) {
        if self.loading.as_ref().is_some_and(|it| it.thread == thread && it.anew) {
            self.show_loaded(parts);
        } else if self.aside_waits_for(thread, true) {
            self.aside_loaded(parts);
        }
    }

    fn show_loaded(&mut self, parts: Vec<Conversation>) {
        let Some(loading) = self.loading.take() else { return };
        let thread = loading.thread;
        let new = self.chat.thread() != Some(thread);
        self.chat.ask_again();
        self.helper.chat.ask_again();
        self.chat.show_parts(thread, parts);
        if new {
            self.return_to_bookmark(thread);
        }
        for (seq, event) in loading.missed {
            self.chat.apply(seq, &event);
        }
        self.look_at_helper();
        self.arrived();
        self.fetch_earlier();
    }

    /// Whether the open thread's files may differ after this.
    fn may_change_files(&self, event: &Event) -> bool {
        match event {
            Event::Turn(turn) => {
                // With a new turn, the last one is another.
                let begins = self.review.source() == &Source::LastTurn;
                Some(turn.thread) == self.open && (begins || !turn.state.is_active())
            }
            Event::Item(item) if Some(item.thread) == self.open => match &item.kind {
                ItemKind::Tool(tool) => {
                    let writes = matches!(
                        tool.class,
                        ToolClass::Edit | ToolClass::Command | ToolClass::Task | ToolClass::Other
                    );
                    writes && tool.state != ToolState::Running
                }
                _ => false,
            },
            _ => false,
        }
    }

    /// Which changes the user wants to see. `None` for the last turn if there was none.
    fn span(&self, thread: ThreadId) -> Option<Span> {
        Some(match self.review.source() {
            Source::Thread => Span::All,
            Source::LastTurn => Span::Turn { turn: self.state.turns.get(&thread)?.id },
            Source::Turn { turn, .. } => Span::Turn { turn: *turn },
            Source::Uncommitted => Span::Uncommitted,
            Source::Commit(commit) => Span::Commit { id: commit.id.clone() },
        })
    }

    pub fn look_at_changes(&mut self) {
        if self.is_beyond() {
            return self.at(None, Self::look_at_changes);
        }
        if let Some(thread) = self.look_at_own_changes() {
            // What the server has now may take a while, so that is a question of its own.
            self.ask_for_news(thread);
            self.look_beyond();
        }
    }

    /// Only those in the folder of the open thread, which is given back if they were asked for right now.
    pub fn look_at_own_changes(&mut self) -> Option<ThreadId> {
        if self.is_beyond() {
            return self.at(None, Self::look_at_own_changes);
        }
        let (thread, link) = (self.open?, self.link.as_ref()?);
        let Some(span) = self.span(thread) else {
            self.review.show(None);
            return None;
        };
        match &mut self.looking {
            Some(looking) if looking.thread == thread => {
                looking.again = true;
                None
            }
            _ => {
                let ignore_space = self.review.ignores_space();
                let against = self.compared_to.get(&thread).cloned();
                self.looking = Some(Looking {
                    thread,
                    span: span.clone(),
                    ignore_space,
                    against: against.clone(),
                    again: false,
                });
                link.changes(thread, span, ignore_space, against.clone());
                link.compared(thread, against);
                self.leaving_asked += 1;
                link.outgoing(thread, self.leaving_asked, false);
                Some(thread)
            }
        }
    }

    fn changed(&mut self, thread: ThreadId, changes: Result<Option<Changes>, Failure>) {
        let Some(looking) = self.looking.take_if(|it| it.thread == thread) else { return };
        if self.open == Some(thread) {
            // The user may want to see something else meanwhile.
            let wanted = self.span(thread).as_ref() == Some(&looking.span)
                && looking.ignore_space == self.review.ignores_space()
                && looking.against.as_ref() == self.compared_to.get(&thread);
            match changes {
                Ok(_) if !wanted => {}
                Ok(changes) => self.review.show(changes),
                Err(problem) => {
                    self.problem = Some(problem);
                    // The branch that was chosen may be gone by now.
                    if looking.against.is_some() && self.compared_to.remove(&thread) == looking.against {
                        return self.look_at_changes();
                    }
                }
            }
            if looking.again || !wanted {
                self.look_at_changes();
            }
        }
    }

    /// Every view of changes looks alike.
    pub fn split_changes(&mut self, split: bool) {
        let all = [&mut self.review, &mut self.pulls.files, &mut self.history.files];
        for it in all.into_iter().chain(self.beyond.review()) {
            it.set_split(split);
        }
    }

    /// For changes other than those of the thread, set up like those.
    pub fn new_review(&self) -> Review {
        let mut review = Review::new(self.settings.wrap);
        review.set_split(self.review.is_split());
        review.set_aside(self.review.aside());
        review.fold_new(self.settings.folds_files);
        review
    }

    pub fn ignore_space(&mut self, ignore: bool) {
        self.review.ignore_space(ignore);
        self.look_at_changes();
    }

    /// Whether there is something beside the chat that can be searched.
    pub fn looks_beside(&self) -> bool {
        // Where there are no changes, nothing beside can be looked in, and the chat is.
        let something = match self.panel.shown {
            Tab::Changes => self.shown_review().can_find(),
            Tab::New
            | Tab::Context
            | Tab::Browser
            | Tab::Page(_)
            | Tab::Thread(_)
            | Tab::Helper(_)
            | Tab::Subagents
            | Tab::Pull(..)
            | Tab::Issue(..)
            | Tab::Links => false,
            Tab::Files | Tab::File(_) | Tab::Pulls | Tab::Issues => true,
            Tab::Terminal(_) => self.group(Spot::Beside).is_some(),
        };
        self.panel.open && something && self.open.is_some() && self.page.is_none() && self.palette.is_none()
    }

    /// Whether a conversation is in front of the user.
    pub fn looks_at_chat(&self) -> bool {
        self.open.is_some() && self.page.is_none() && self.palette.is_none()
    }

    pub fn find_beside(&mut self, tx: &mut Tx) {
        match self.panel.shown {
            Tab::Changes => self.shown_review_mut().find(tx),
            Tab::Files | Tab::File(_) => self.files.find(tx),
            Tab::New
            | Tab::Context
            | Tab::Browser
            | Tab::Page(_)
            | Tab::Thread(_)
            | Tab::Helper(_)
            | Tab::Subagents
            | Tab::Pull(..)
            | Tab::Issue(..)
            | Tab::Links => {}
            Tab::Pulls => tx.focus_when_shown(PULLS_BESIDE, tx.focus_visible()),
            Tab::Issues => tx.focus_when_shown(ISSUES_BESIDE, tx.focus_visible()),
            Tab::Terminal(_) => self.find_in_terminal(tx),
        }
    }

    /// The user chose them, so they come back with the thread, and other threads begin with them.
    pub fn pick_changes(&mut self, source: Source) {
        self.note_extent(&source);
        self.choose_changes(source);
    }

    pub fn note_extent(&mut self, source: &Source) {
        if let Some(extent) = Extent::of(source) {
            (self.panel.extent, self.extent) = (Some(extent), extent);
        }
    }

    pub fn choose_changes(&mut self, source: Source) {
        self.review.set_source(source);
        self.look_at_changes();
    }

    /// The user came back to the window, or left it.
    pub fn focus(&mut self, focused: bool) {
        if focused && !self.focused {
            // They may have changed something elsewhere.
            let now = (self.clock)();
            if now >= self.changes_seen + CHANGES_REST {
                self.changes_seen = now;
                self.look_at_changes();
            }
            self.look_at_files();
            self.look_at_project();
            self.look_at_shortcuts();
            self.hour_cycle = self.hour_cycle.map(|_| rune::system_hour_cycle());
        }
        self.focused = focused;
        self.hold_toasts(focused);
        if focused {
            self.note_use();
            self.forget_unseen();
        } else {
            self.stop_quitting();
            self.recents.cancel();
        }
    }

    /// Takes over what was changed in the file of the shortcuts.
    fn look_at_shortcuts(&mut self) {
        match self.memory.as_mut().and_then(memory::Memory::changed_keys) {
            Some(Ok(keys)) => (self.shortcuts, self.binding) = (keys, Binding::default()),
            Some(Err(error)) => self.problem = Some(own(&error)),
            None => {}
        }
    }

    pub fn has_shortcuts_file(&self) -> bool {
        self.memory.is_some()
    }

    /// For whoever would rather write them than press them.
    pub fn open_shortcuts_file(&mut self, tx: &mut Tx) {
        let Some(memory) = &mut self.memory else { return };
        let path = memory.keys_file();
        if !path.exists()
            && let Err(error) = memory.write_keys(&self.shortcuts)
        {
            self.problem = Some(own(&error));
            return;
        }
        let _ = match self.editor() {
            Some(editor) => tx.open_paths_with(&editor.path, [path]),
            None => tx.open_path(path),
        };
    }

    /// Shows the infos about the thread or takes them away: beside the chat, or as a menu without room for that.
    pub fn toggle_info(&mut self) {
        if !crate::info::is_there(self) {
            return;
        }
        match self.open {
            _ if !self.roomy.get() => self.info = !self.info,
            None => self.details.away = !self.details.away,
            Some(thread) if self.bare.remove(&thread) => {}
            Some(thread) => _ = self.bare.insert(thread),
        }
    }

    fn load(&mut self) {
        let Some(thread) = self.open else { return };
        if self.takes_ahead(thread) {
            return;
        }
        self.loading = Some(Loading::ask(self.link.as_ref(), &self.chat, thread));
    }

    /// What was written for a thread that is gone.
    pub fn forget_draft(&mut self, thread: ThreadId) {
        self.drafts.remove(&Some(thread));
        self.attached.remove(&Some(thread));
        self.pasted.forget(Some(thread));
        self.changes.remove(&thread);
        self.cleared.remove(&thread);
    }

    /// As a reminder. An open thread is read, so this is for the others.
    pub fn mark_unread(&mut self, thread: ThreadId) {
        self.list.reminders.insert(thread);
        self.run(Command::MarkUnread { thread });
    }

    pub fn can_mark_unread(&self, thread: ThreadId) -> bool {
        self.open != Some(thread) && self.state.threads.get(&thread).is_some_and(|it| !it.unread)
    }

    /// The conversation of a thread, to be pasted elsewhere. One that is not open is loaded first.
    pub fn copy_thread(&mut self, thread: ThreadId, tx: &mut Tx) {
        if self.chat.thread() == Some(thread) && self.chat.is_whole() && !self.chat.items().is_empty() {
            let items = self.chat.items().to_vec();
            self.copy_items(thread, &items, tx);
        } else if let Some(link) = &self.link {
            link.load_to_copy(thread);
        }
    }

    fn copy_conversation(&mut self, thread: ThreadId, conversation: &Conversation, tx: &mut Tx) {
        self.copy_items(thread, &conversation.items, tx);
    }

    fn copy_items(&mut self, thread: ThreadId, items: &[crucible_proto::Item], tx: &mut Tx) {
        let texts = self.spoken();
        let account = self.state.threads.get(&thread).and_then(|it| self.account_of(it));
        let agent = account.map_or(texts.agents, |it| it.name.as_str());
        if let Some(written) = crucible_chat::written(items, texts.you_said, agent) {
            tx.copy(written);
            if self.said_when_copied.take() == Some(thread) {
                let name = self.state.threads.get(&thread).map(|it| it.title.clone());
                self.say_copied(texts.thread_copied, name.unwrap_or_default());
            }
        }
    }

    /// Whether it counts as read. It says so only once it is at rest.
    pub fn turn_read(&mut self, thread: ThreadId) {
        if self.state.threads.get(&thread).is_some_and(|it| it.unread) {
            self.list.reminders.remove(&thread);
            self.run(Command::MarkRead { thread });
        } else {
            self.mark_unread(thread);
        }
    }

    /// An open thread counts as read.
    fn read(&self) {
        if let Some(thread) = self.thread().filter(|it| it.unread) {
            self.run_unasked(Command::MarkRead { thread: thread.id });
        }
        // Whoever looks at a thread that came back knows that it did.
        if let Some(thread) = self.thread().filter(|it| overview::woke(self, it)) {
            self.wake_thread(thread.id);
        }
    }

    pub fn thread(&self) -> Option<&Thread> {
        self.open.and_then(|it| self.state.threads.get(&it))
    }

    /// The only project whose threads the list shows, or `None` if it shows those of several.
    pub fn place(&self) -> Option<ProjectId> {
        match self.scoped().as_slice() {
            [one] => Some(self.starts_in(*one)),
            _ if self.list.only.without.is_empty() => None,
            // The computers it shows may have only one.
            _ => {
                let mut offered = overview::offered(self);
                offered.retain(|it| self.lists_project(it.id));
                let [one] = offered.as_slice() else { return None };
                Some(self.starts_in(one.id))
            }
        }
    }

    /// The project of the open thread, or the one a new thread is written for.
    pub fn in_front(&self) -> Option<ProjectId> {
        self.thread().map_or_else(|| self.project(), |it| it.project)
    }

    /// Tells the window how small it may get at the size of text that is set.
    pub fn fit_window(&self, tx: &mut Tx) {
        tx.set_window_size_limits(Some(self.settings.smallest()), None);
    }

    /// Goes to the next project of the list or to the one before. After the last it starts again.
    pub fn step_project(&mut self, down: bool, tx: &mut Tx) {
        if self.settings.rail {
            return self.step_in_rail(down, tx);
        }
        let all = overview::groups(self).into_iter().map(|it| it.id);
        let all: Vec<_> = all.filter(|it| self.lists_project(*it)).collect();
        if all.is_empty() {
            return;
        }
        let here = self.in_front().map(|it| self.first_of(it));
        let step = if down { 1 } else { all.len() - 1 };
        let at = all.iter().position(|it| Some(*it) == here).unwrap_or(if down { all.len() - 1 } else { 0 });
        self.go_to_project(all[(at + step) % all.len()], tx);
    }

    /// Shows a project from somewhere else than its folder, which may lie out of sight.
    pub fn go_to_project(&mut self, project: ProjectId, tx: &mut Tx) {
        self.show_project(project);
        tx.scroll_into_view_in("column", project.to_string());
    }

    /// Unfolds a project in the list. Whatever is open stays if it belongs there. Otherwise the thread that was
    /// last open in the project comes back, or its page.
    pub fn show_project(&mut self, project: ProjectId) {
        (self.page, self.sidebar) = (None, true);
        self.fold_project(project, false);
        if self.settings.rail || !self.limits().has_project(Some(project)) {
            self.limit_to(vec![self.first_of(project)]);
        }
        let same = |it: Option<ProjectId>| it.is_some_and(|it| self.is_same(it, project));
        if self.thread().is_some_and(|it| same(it.project)) {
            return;
        }
        let last = self.list.last.get(&self.first_of(project)).and_then(|it| self.state.threads.get(it));
        match last.filter(|it| overview::shelf(self, it) == Shelf::Active).map(|it| it.id) {
            Some(thread) => self.open(thread),
            None if self.open.is_some() || !same(self.project()) => {
                self.new_thread(Some(self.starts_in(project)));
            }
            None => self.board = None,
        }
    }

    pub fn open(&mut self, thread: ThreadId) {
        self.page = None;
        if self.open == Some(thread) {
            self.entered = true;
            return;
        }
        self.leave();
        self.note_search();
        self.note_use();
        self.list.reminders.remove(&thread);
        self.board = None;
        self.open = Some(thread);
        self.follow_thread_in_rail(thread);
        self.entered = true;
        self.list.reveal = true;
        let project = self.thread().and_then(|it| it.project);
        if let Some(project) = project {
            self.list.last.insert(self.first_of(project), thread);
        }
        self.widen(project);
        self.info = false;
        self.review.set_comments(self.comments.remove(&thread).unwrap_or_default());
        self.review.set_viewed(self.viewed.remove(&thread).unwrap_or_default());
        self.files.set_edits(self.edits.remove(&thread).unwrap_or_default());
        self.load();
        self.recall_pull(thread);
        self.look_at_changes();
        self.take_panel_out();
        self.offer_beside();
        self.look_at_project();
        self.look_at_programs();
        self.look_at_pull();
        if let Some(link) = &self.link {
            link.tasks(self.others.homes.of(Thing::Thread(thread)).as_deref());
        }
        self.look_at_templates();
        self.look_at_aside();
        self.look_at_terminal();
        self.show_ahead(thread);
        self.meet_beneath();
        self.read();
    }

    /// A list that is limited to projects shows all of them again rather than hide where the user is.
    fn widen(&mut self, project: Option<ProjectId>) {
        if !self.limits().has_project(project) {
            self.limit_to(Vec::new());
        }
    }

    /// A thread opened from the palette, a notification or the usage may lie out of sight in the list. The list
    /// goes to it, just as far as it takes.
    fn reveal(&mut self, tx: &mut Tx) {
        let to_top = std::mem::take(&mut self.list.to_top);
        if !std::mem::take(&mut self.list.reveal) {
            if to_top {
                tx.scroll_to_y("column", 0.0);
            }
            return;
        }
        let Some(thread) = self.thread() else { return };
        tx.scroll_into_view_in("column", thread.id.to_string());
    }

    pub fn look_at_programs(&self) {
        if let (Some(thread), Some(link)) = (self.open, &self.link) {
            link.listening(thread);
        }
    }

    pub fn end_program(&mut self, program: &Listening) {
        if let (Some(thread), Some(link)) = (self.open, &self.link) {
            link.end_program(thread, program);
        }
    }

    /// Puts away what belongs to the open thread.
    fn leave(&mut self) {
        self.note_stop();
        self.leave_unsent();
        self.leave_head();
        self.leave_bookmark();
        self.save_files();
        self.leave_looked();
        if let Some(thread) = self.open {
            self.comments.insert(thread, self.review.comments());
            self.viewed.insert(thread, self.review.viewed().to_vec());
            self.edits.insert(thread, self.files.edits());
        }
        self.loading = None;
        self.background = false;
        self.commenting = None;
        self.chat.clear();
        self.servers.clear();
        self.pictures.forget();
        self.previews.forget();
        self.afar.clear();
        self.forget_pages();
        self.review.clear();
        self.settle_front();
        self.leaving = None;
        self.beyond.clear();
        self.put_panel_away();
        self.inspected = Inspected::default();
        self.files.clear();
        self.seen = Seen::default();
    }

    pub fn new_thread(&mut self, project: Option<ProjectId>) {
        self.page = None;
        self.free &= project.is_none();
        // Without a wish it is the one that was worked in last.
        let last = self.thread().and_then(|it| it.project);
        let wanted = project.or(self.place()).or(last).or(self.project);
        // Before the project changes, as that is where one was.
        self.leave();
        self.board = None;
        self.project = wanted.filter(|it| self.state.projects.contains_key(it));
        if self.project.is_some() {
            self.follow_in_rail(self.project);
        }
        (self.open, self.listed) = (None, None);
        self.anywhere();
        self.wished = false;
        self.start_as_set();
        self.look_at_project();
        self.look_at_terminal();
        self.weigh();
    }

    /// Puts the keyboard where a message is written, once it is shown.
    pub fn write(&self, tx: &mut Tx) {
        tx.focus_when_shown_in("composer", "input", false);
    }

    /// `None` for an empty folder of its own.
    pub fn choose_project(&mut self, project: Option<ProjectId>) {
        if self.project() != project {
            self.base = None;
            self.anywhere();
        }
        self.free = project.is_none();
        self.project = project;
        self.widen(project);
        self.start_again();
        self.look_at_project();
        self.look_at_terminal();
    }

    /// Asks again each time, because branches change outside of Crucible.
    pub fn look_at_project(&mut self) {
        self.look_at_folder();
        self.look_at_skills();
        self.look_at_pulls();
        self.look_at_lists_first();
        self.look_at_names();
        self.look_at_releases();
        self.look_at_runs();
        self.look_at_sync();
        self.look_at_issues();
        let project = match self.open {
            // One with a branch of its own says which.
            Some(_) => self.thread().filter(|it| it.branch.is_none()).and_then(|it| it.project),
            None => self.project(),
        };
        if let (Some(project), Some(link)) = (project, &self.link) {
            link.repository(project);
            link.setup(project);
        }
        if let (Some(project), Some(link)) = (self.in_front(), &self.link) {
            link.declared(project);
        }
    }

    /// The repository a new thread can branch off from.
    pub fn repository(&self) -> Option<&Repository> {
        self.repositories.get(&self.project()?)?.as_ref()
    }

    /// The same for the open thread, or for a new one while it is written.
    pub fn repository_in_front(&self) -> Option<&Repository> {
        self.repositories.get(&self.in_front()?)?.as_ref()
    }

    /// The chosen branch, unless it is gone by now.
    pub fn base(&self) -> Option<&String> {
        self.base.as_ref().filter(|it| self.repository().is_some_and(|found| found.branches.contains(it)))
    }

    /// What the user writes: a message, or the answer to a question while there is one.
    pub fn draft(&self) -> &TextEdit {
        self.own_answer().unwrap_or_else(|| self.drafts.get(&self.open)).unwrap_or(&self.blank)
    }

    pub fn draft_mut(&mut self) -> &mut TextEdit {
        if self.question().is_some() {
            return self.own_answer_mut().expect("it was just there");
        }
        self.drafts.entry(self.open).or_insert_with(|| TextEdit::new(""))
    }

    /// What is written, which leaves an empty field. Whoever was writing goes on in the one of `next`.
    pub fn take_draft(&mut self, next: Option<ThreadId>) -> String {
        let Some(written) = self.drafts.remove(&self.open) else { return String::new() };
        self.drafts.entry(next).or_insert_with(|| TextEdit::new("")).focused = written.focused;
        chips::source(&written).trim().to_owned()
    }

    /// The open thread's account. For a new one the chosen one, or the first that works.
    pub fn account(&self) -> Option<&Account> {
        let chosen = self.thread().map(|it| it.account.as_str()).or(self.account.as_deref());
        let accounts = self.accounts_here();
        let (new, project) = (self.open.is_none(), self.project());
        let off = |it: &Account| it.off_in(project);
        let found = chosen.and_then(|id| accounts.iter().find(|it| it.id == id && !(new && off(it))));
        // The one that was chosen for a new thread may only be on another computer.
        let gone = chosen.is_some_and(|id| accounts.iter().any(|it| it.id == id && off(it)));
        let any = chosen.is_none() || (new && (gone || self.elsewhere().is_some()));
        found.or_else(|| accounts.iter().find(|it| any && it.problem.is_none() && !off(it)))
    }

    /// What the open thread or a new one works with.
    pub fn setup(&self) -> Setup {
        self.thread().map_or_else(
            || self.setup.clone(),
            |it| Setup {
                model: it.model.clone(),
                effort: it.effort.clone(),
                extras: it.extras.clone(),
                mode: it.mode,
            },
        )
    }

    /// The project at hand, if no agent may work in it yet.
    pub fn untrusted(&self) -> Option<&Project> {
        let project = match self.open {
            Some(_) => self.thread()?.project?,
            None => self.project()?,
        };
        self.state.projects.get(&project).filter(|it| !it.trusted)
    }

    pub fn trust(&self, project: ProjectId) {
        self.run(Command::TrustProject { project, trusted: true });
    }

    /// No agent works in the project until the user trusts it again.
    pub fn distrust(&self, project: ProjectId) {
        self.run(Command::TrustProject { project, trusted: false });
    }

    pub fn can_send(&self) -> bool {
        self.sendable() && !self.attaching()
    }

    /// Whether only its images keep a message from being sent. An answer to the agent does not wait for any.
    pub fn can_hold(&self) -> bool {
        self.attaching() && self.asked().is_none() && !self.held() && self.sendable()
    }

    fn sendable(&self) -> bool {
        let ready = match self.open {
            Some(_) if self.lost_folder().is_some() => false,
            // Nothing new happens in a thread that is away or on its way.
            Some(_) => {
                self.thread().is_some_and(|it| it.gone.is_none() && it.came.as_ref().is_none_or(|it| it.open))
            }
            None => (self.free || self.project().is_some()) && self.account().is_some(),
        };
        let written = match self.asked() {
            Some(_) if self.question().is_some() => self.is_answered(),
            _ => self.written() || self.attaching(),
        };
        ready && self.permitted() && written && self.too_long().is_none() && self.waiting_keys().is_empty()
    }

    /// Whether nothing has to be allowed before an agent may work here.
    fn permitted(&self) -> bool {
        self.untrusted().is_none() && self.undecided().is_none()
    }

    /// Goes on with a turn that was stopped, as long as nothing else is written.
    pub fn can_resume(&self) -> bool {
        self.going_on().is_some()
    }

    fn going_on(&self) -> Option<Command> {
        let thread =
            self.thread().filter(|it| it.gone.is_none() && it.came.as_ref().is_none_or(|it| it.open))?;
        let coming = self.attaching() || !self.waiting_keys().is_empty() || self.dictates_here();
        let (id, begun) = (thread.id, self.written() || self.reply().is_some() || coming);
        let other = begun || self.cleared.contains(&id) || self.changing(id).is_some();
        if other || self.lost_folder().is_some() || !self.permitted() {
            return None;
        }
        self.state.carry_on(id)
    }

    /// Whether there is anything where the user writes.
    pub fn written(&self) -> bool {
        !self.draft().text.trim().is_empty() || !self.attached().is_empty()
    }

    /// The project a new thread starts in: the chosen one, the one worked in last, or the only one. `None` if it has none.
    pub fn project(&self) -> Option<ProjectId> {
        if self.free {
            return None;
        }
        self.project.filter(|it| self.state.projects.contains_key(it)).or_else(|| {
            let last = self.state.threads.values().filter(|it| overview::project(self, it).is_some());
            let last = last.max_by_key(|it| it.updated).and_then(|it| it.project);
            let mut projects = self.state.projects.keys();
            last.or_else(|| projects.next().copied().filter(|_| projects.next().is_none()))
        })
    }

    pub fn send(&mut self) {
        self.send_as(self.delivery(false));
    }

    pub fn send_as(&mut self, delivery: Delivery) {
        if self.send_spoken(delivery) {
            return;
        }
        if let Some(go_on) = self.going_on() {
            self.problem = None;
            return self.run(go_on);
        }
        if self.can_hold() {
            return self.hold(delivery);
        }
        if !self.can_send() {
            return;
        }
        if self.question().is_some() {
            return self.next_question();
        }
        if let Some(thread) = self.open {
            // The other way to send puts it into the turn at once.
            let now = delivery == Delivery::Steer && self.delivery(false) != Delivery::Steer;
            if self.finish_change(thread, now) {
                return;
            }
        }
        if let Some(request) = self.asked().map(|it| it.id) {
            return self.refuse_in_words(request);
        }
        let text = self.written_text().trim().to_owned();
        if let Some(said) = crate::aside::question(&text).filter(|_| self.can_ask_aside()) {
            self.ask_aside(said);
            self.take_draft(self.open);
            return self.save();
        }
        if text == "/clear" && self.attached().is_empty() && self.can_clear() {
            self.clear_session();
            self.take_draft(self.open);
            return self.save();
        }
        let text = self.with_reply(text);
        let cleared = self.open.is_some_and(|it| self.cleared.remove(&it));
        let delivery = if cleared { Delivery::Fresh } else { delivery };
        let mut others = Vec::new();
        let thread = match self.open {
            Some(thread) => {
                self.keep_here(thread);
                thread
            }
            None => {
                if !self.wished {
                    self.take_fallback();
                }
                // Without words, the thread is named after what came with it.
                let name =
                    if text.is_empty() { self.attached()[0].name.clone() } else { without_quotes(&text) };
                let Some(account) = self.account() else { return };
                let Some(thread) = self.create(&name, account, &self.setup) else { return };
                let also = self.others();
                others.extend(also.iter().filter_map(|(account, setup)| self.create(&name, account, setup)));
                thread
            }
        };
        // What is sent waits for the computer it goes to.
        if let Some(address) =
            self.elsewhere().filter(|it| App::wakeable(it).is_some()).map(|it| it.address.clone())
        {
            self.wake(&address);
        }
        self.problem = None;
        self.also.clear();
        self.anywhere();
        let attachments = self.attached.remove(&self.open).map(|it| it.files).unwrap_or_default();
        for thread in others {
            let (text, attachments) = (text.clone(), attachments.clone());
            self.run(Command::Send { thread, text, attachments, delivery: Delivery::Queue });
        }
        let delivery = if !cleared && self.compact_first(thread) { Delivery::Queue } else { delivery };
        self.link_told(thread, &text);
        self.run(Command::Send { thread, text, attachments, delivery });
        self.take_draft(Some(thread));
        self.save();
        if self.open.is_none() {
            self.move_terminals(thread);
            self.unsent_is_sent();
            self.open = Some(thread);
            // Nothing to load: everything in it is still to come.
            self.chat.show(thread, Conversation::default());
        }
    }

    /// All comments on the changes as one message. If the agent still works, it waits like any other.
    pub fn send_comments(&mut self, texts: &'static Texts) {
        self.leave_looked();
        let comments = self.review.comments();
        let Some(thread) = self.open.filter(|_| !comments.is_empty() && self.untrusted().is_none()) else {
            return;
        };
        let text = self.review.message(texts);
        self.keep_here(thread);
        self.run(Command::Send { thread, text, attachments: Vec::new(), delivery: Delivery::Queue });
        self.review.set_comments(Vec::new());
        self.save();
    }

    fn create(&self, text: &str, account: &Account, setup: &Setup) -> Option<ThreadId> {
        let project = self.project();
        let beside = self.shared_tree();
        let workdir = match (project, beside) {
            // A daemon that knows nothing of sharing at least works in that folder.
            (_, Some(it)) => it.workdir.clone(),
            (Some(project), None) => self.state.projects.get(&project)?.root.clone(),
            (None, None) => String::new(),
        };
        let id = ThreadId::new();
        let apart = self.origin.is_some() || self.apart && self.repository().is_some();
        let on = self.on_branch.clone().filter(|_| self.origin.is_none());
        self.run(Command::CreateThread {
            id,
            project,
            account: account.id.clone(),
            workdir,
            model: setup.model.clone(),
            effort: setup.effort.clone(),
            mode: setup.mode,
            base: self.base().filter(|_| self.apart && self.origin.is_none() && on.is_none()).cloned(),
            branch: apart.then(|| on.unwrap_or_else(|| branch::name(text, id))),
            origin: self.origin,
            beside: beside.map(|it| it.id),
            remote: self.remote.filter(|_| apart),
        });
        if !setup.extras.is_empty() {
            self.run(Command::SetExtras { thread: id, extras: setup.extras.clone() });
        }
        if let Some(on) = self.work_on.clone() {
            self.run(Command::WorkOn { thread: id, on: Some(on) });
        }
        Some(id)
    }

    pub fn stop(&self) {
        if let Some(thread) = self.open {
            self.stop_thread(thread);
        }
    }

    pub fn stop_thread(&self, thread: ThreadId) {
        self.run(Command::Stop { thread });
    }

    pub fn stop_background(&mut self, id: String) {
        if let Some(thread) = self.open {
            self.run(Command::StopBackground { thread, id });
        }
    }

    /// Takes effect with the next turn.
    pub fn configure(&mut self, setup: Setup) {
        match self.open {
            Some(thread) => {
                let Setup { model, effort, extras, mode } = setup;
                if self.setup().extras != extras {
                    self.run(Command::SetExtras { thread, extras });
                }
                self.run(Command::Configure { thread, model, effort, mode });
            }
            None => {
                self.setup = setup;
                (self.wished, self.stands_in) = (true, None);
            }
        }
    }

    /// Puts a message into the draft, above what is there now.
    pub fn write_again(&mut self, mut text: String, attachments: Vec<Attachment>) {
        let written = self.written_text();
        let draft = written.trim();
        if !draft.is_empty() {
            text = format!("{text}\n\n{draft}");
        }
        self.rewrite(text);
        if !attachments.is_empty() {
            self.attached.entry(self.open).or_default().files.splice(..0, attachments);
        }
    }

    pub fn add_project(&mut self, root: &Path) {
        self.add_project_at(&root.to_string_lossy(), None);
    }

    /// With the address of another computer, if it is there.
    pub fn add_project_at(&mut self, root: &str, machine: Option<&Arc<str>>) {
        let root = root.to_owned();
        let here = |it: ProjectId| self.others.homes.of(Thing::Project(it)).as_ref() == machine;
        if let Some(known) = self.state.projects.values().find(|it| it.root == root && here(it.id)) {
            let known = known.id;
            return self.new_thread(Some(known));
        }
        self.start.wanted = false;
        let id = ProjectId::new();
        if let Some(machine) = machine {
            self.others.homes.put(Thing::Project(id), machine);
        }
        // The other computer may write paths in another way.
        let last = root.rsplit(['/', '\\']).find(|it| !it.is_empty());
        let name = last.unwrap_or(&root).to_owned();
        self.run(Command::AddProject { id, name, root });
        self.added_to_area(id);
        self.page = None;
        self.leave();
        (self.board, self.open, self.listed) = (None, None, None);
        self.free = false;
        self.project = Some(id);
        self.anywhere();
    }

    pub fn turn_pin(&mut self, thread: ThreadId) {
        if let Some(pinned) = self.state.threads.get(&thread).map(|it| it.pinned) {
            self.run(Command::Pin { thread, pinned: !pinned });
        }
    }

    pub fn settle(&mut self, thread: ThreadId, settled: bool) {
        if settled {
            return self.settle_all(vec![thread]);
        }
        self.run(Command::SetState { thread, state: ThreadState::Active });
    }

    /// What is done goes out of the way. If the open thread is among it, the next one of the list is there to go
    /// on with.
    pub fn settle_all(&mut self, threads: Vec<ThreadId>) {
        let active =
            |it: &ThreadId| self.state.threads.get(it).is_some_and(|it| it.state == ThreadState::Active);
        let threads: Vec<_> = threads.into_iter().filter(active).collect();
        if threads.is_empty() {
            return;
        }
        let open = self.move_on(&threads);
        for thread in &threads {
            self.run(Command::SetState { thread: *thread, state: ThreadState::Settled });
        }
        self.put_away(Notice::Settled(threads, open));
    }

    /// If the open thread is among those that leave the list, the next one of it is opened, after the last the
    /// first. Says which one it was.
    pub fn move_on(&mut self, threads: &[ThreadId]) -> Option<ThreadId> {
        let open = self.open.filter(|it| threads.contains(it));
        if let Some(open) = open {
            let listed = overview::listed(self).into_iter();
            let listed: Vec<_> =
                listed.filter(|it| overview::shelf(self, it) == Shelf::Active).map(|it| it.id).collect();
            let stays = |it: &&ThreadId| !threads.contains(it);
            let at = listed.iter().position(|it| *it == open);
            let next = at.and_then(|at| listed[at + 1..].iter().chain(&listed[..at]).find(stays));
            match next.copied() {
                Some(next) => self.open(next),
                None => self.new_thread(self.place()),
            }
        }
        open
    }

    /// The threads of a project that nothing holds in the list: read, not pinned, and neither at work nor failed
    /// nor asking.
    pub fn read_of(&self, project: ProjectId) -> Vec<ThreadId> {
        let rests = |it: &&Thread| {
            !it.unread && !it.pinned && matches!(overview::status(self, it), overview::Status::Idle(_))
        };
        let all = self.alike(project).into_iter();
        let all = all.flat_map(|it| overview::all_of(self, Some(it.id), Shelf::Active));
        all.filter(rests).map(|it| it.id).collect()
    }

    /// Whether the open thread neither works nor is put away already.
    pub fn can_settle(&self) -> bool {
        let rests = |it: &Thread| it.state == ThreadState::Active && self.state.active_turn(it.id).is_none();
        self.thread().is_some_and(rests)
    }

    pub fn settle_open(&mut self) {
        if let Some(thread) = self.open.filter(|_| self.can_settle()) {
            self.settle(thread, true);
        }
    }

    /// They come back together, too.
    pub fn put_in_archive(&mut self, threads: Vec<ThreadId>) {
        let before = |it: ThreadId| Some((it, self.state.threads.get(&it)?.state));
        let before: Vec<_> = threads.into_iter().filter_map(before).collect();
        for (thread, _) in &before {
            self.run(Command::SetState { thread: *thread, state: ThreadState::Archived });
        }
        if self.open.is_some_and(|open| before.iter().any(|it| it.0 == open)) {
            self.new_thread(None);
        }
        if !before.is_empty() {
            self.put_away(Notice::Archived(before));
        }
    }

    /// Says at the foot of the list what went out of sight, for as long as it can be taken back there.
    pub fn put_away(&mut self, notice: Notice) {
        let before = self.list.noticed.and(self.list.notice.take());
        self.list.notice = Some(match before {
            Some(before) => before.and(notice),
            None => notice,
        });
        self.list.noticed = Some((self.clock)());
        self.list.claims = true;
    }

    /// Whether what was said about that is over now.
    fn forget_notice(&mut self, now: Time, tx: &mut Tx) -> bool {
        let Some(since) = self.list.noticed else { return false };
        let rest = (since + NOTICED).saturating_sub(now);
        if rest > 0 {
            tx.wake_after(Duration::from_millis(rest));
            return false;
        }
        self.list.noticed = None;
        self.list.notice.take_if(|it| it.passes()).is_some()
    }

    pub fn undo(&mut self) {
        match self.list.notice.take() {
            Some(Notice::Archived(threads)) => {
                for (thread, state) in threads {
                    self.run(Command::SetState { thread, state });
                }
            }
            Some(Notice::Settled(threads, open)) => {
                for thread in threads {
                    self.run(Command::SetState { thread, state: ThreadState::Active });
                }
                if let Some(open) = open {
                    self.open(open);
                }
            }
            Some(Notice::Snoozed(threads, open)) => {
                for thread in threads {
                    self.wake_thread(thread);
                }
                if let Some(open) = open {
                    self.open(open);
                }
            }
            Some(Notice::Unpinned(threads)) => {
                for thread in threads {
                    self.run(Command::Pin { thread, pinned: true });
                }
            }
            Some(Notice::Restored(thread, before)) => {
                if let Some(link) = &self.link {
                    link.restore(thread, before);
                }
            }
            Some(Notice::Discarded(thread, paths, before)) => {
                if let Some(link) = &self.link {
                    link.discard(thread, Some(before), paths, None, None);
                }
            }
            Some(Notice::Dropped(dropped)) => self.take_back(dropped),
            Some(
                Notice::WorktreeRemoved
                | Notice::Reverted
                | Notice::Reviewed
                | Notice::ClosedPulls { .. }
                | Notice::Moved
                | Notice::NotKept
                | Notice::NotQueued { .. },
            )
            | None => {}
        }
    }

    pub fn rename(&mut self) {
        if let Some((thread, title)) = self.list.renaming.take() {
            self.rename_to(thread, &title.text);
        }
    }

    /// A thread always has a name, so nothing leaves the one it has.
    pub fn rename_to(&mut self, thread: ThreadId, title: &str) {
        let title = title.trim();
        if !title.is_empty() && self.state.threads.get(&thread).is_some_and(|it| it.title != title) {
            self.run(Command::Rename { thread, title: title.to_owned() });
        }
    }

    /// Whether a thread is put away once nothing happens in it for as long as the settings say.
    pub fn settle_alone(&mut self, thread: ThreadId, on: bool) {
        self.run(Command::SettleAlone { thread, on });
    }

    /// Its agent starts anew with the next message, and goes on with the same conversation.
    pub fn restart_session(&mut self, thread: ThreadId, texts: &Texts) {
        self.run(Command::Restart { thread });
        let about = texts.session_restarts_detail.to_owned();
        self.say(texts.session_restarts.to_owned(), Some(about), crate::toasts::Tone::Good);
    }

    pub fn set_terms(&self, terms: Terms) {
        self.run(Command::SetTerms { terms });
    }

    /// Without a project they are those for all projects.
    pub fn set_actions(&mut self, project: Option<ProjectId>, actions: Vec<ProjectAction>) {
        match project {
            Some(project) => self.run(Command::SetActions { project, actions }),
            None => self.set_defaults(|it| it.actions = actions),
        }
    }

    pub fn keep_builds(&self, project: ProjectId, keep: bool) {
        self.run(Command::KeepBuilds { project, keep });
    }

    pub fn run(&self, command: Command) {
        self.note_act();
        self.run_unasked(command);
    }

    /// What the user did not ask for just now.
    pub fn run_unasked(&self, command: Command) {
        if let Some(link) = &self.link {
            link.run(command);
        }
    }
}

pub fn clock() -> Time {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |it| it.as_millis() as Time)
}
