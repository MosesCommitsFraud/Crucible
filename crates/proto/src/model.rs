//! The data model: what the daemon owns and clients show.
//!
//! Changes are additive. New optional fields have defaults, and kinds a client does not know yet are read
//! as `Unknown` where they are only displayed.

use std::borrow::Cow;
use std::collections::BTreeMap;
use std::ops::Range;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::Blob;
use crate::action::ProjectAction;
use crate::defaults::Defaults;
use crate::hosts::HostKind;
use crate::ids::{HandoverId, ItemId, ProjectId, RequestId, TerminalId, ThreadId, TurnId};
use crate::issues::{IssueCan, IssueEvent, IssuePull};
use crate::message::Failure;
use crate::pages::{
    BrowserAnswer, BrowserAsk, BrowserChoices, BrowserDownload, BrowserIcon, BrowserPointer, BrowserTaken,
    BrowserWish, FilePiece,
};
use crate::repos::Repos;
use crate::trees::Trees;

/// Milliseconds since the Unix epoch.
pub type Time = u64;

/// A folder agents work in. It starts restricted: until the user trusts it, no agent runs there.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Project {
    pub id: ProjectId,
    pub name: String,
    pub root: String,
    #[serde(default)]
    pub trusted: bool,
    /// Tells the trusted folder from another one that takes its place.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub folder: Option<String>,
    /// Its build folders only go when the user deletes them.
    #[serde(default)]
    pub keep_builds: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub actions: Vec<ProjectAction>,
    /// Those count even if there are none, instead of the ones for all projects.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub own_actions: bool,
    /// What the user agreed to have done with new worktrees. It only runs while the project's file says the same.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub setup: Option<WorktreeSetup>,
    /// What it is recognised by, if the user chose something.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon: Option<ProjectIcon>,
    /// Folders from elsewhere whose repositories belong to it. Those in its own folder are found without this.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tracked: Vec<TrackedFolder>,
    /// Comes first where one chooses a project.
    #[serde(default)]
    pub pinned: bool,
    /// Is not offered where one chooses a project. Its threads stay where they are.
    #[serde(default)]
    pub archived: bool,
}

impl Project {
    /// Before there were any for all projects, a list said by itself that it is the project's own.
    pub fn has_own_actions(&self) -> bool {
        self.own_actions || !self.actions.is_empty()
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TrackedFolder {
    pub path: String,
    pub name: String,
}

impl TrackedFolder {
    /// More than these are not kept.
    pub const MOST: usize = 128;

    pub fn are_usable(all: &[Self]) -> bool {
        let fits = |it: &Self| {
            let name = it.name.trim();
            !it.path.trim().is_empty() && !name.is_empty() && name.chars().count() <= 128
        };
        all.len() <= Self::MOST
            && all.iter().all(fits)
            && all.iter().enumerate().all(|(at, it)| all[..at].iter().all(|other| other.path != it.path))
    }
}

/// One of the folders that belong to a project, as it is right now.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProjectFolder {
    pub path: String,
    pub name: String,
    /// It lies in the project's folder. The others were added.
    #[serde(default)]
    pub found: bool,
    pub state: FolderState,
    /// What another computer can clone it from, without any login that was in it. Only if it was asked for.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub address: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FolderState {
    Git,
    Plain,
    Missing,
}

/// A picture that the user chose for a project. Colours have the names of `crucible_theme::HUES`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ProjectIcon {
    /// One of the set that the interface has its icons from.
    Icon {
        name: String,
        color: String,
    },
    /// One or two signs.
    Letters {
        text: String,
        color: String,
    },
    Emoji {
        emoji: String,
    },
    /// Below the project's folder, or a whole path.
    File {
        path: String,
    },
}

impl ProjectIcon {
    /// Whether it can be drawn, as far as that is known without looking for a file.
    pub fn is_usable(&self) -> bool {
        let word = |it: &str| {
            let fits = |it: char| it.is_ascii_lowercase() || it.is_ascii_digit() || it == '-';
            (1..=60).contains(&it.len()) && it.chars().all(fits)
        };
        let short = |it: &str, most| !it.trim().is_empty() && it.len() <= most;
        match self {
            Self::Icon { name, color } => word(name) && word(color),
            Self::Letters { text, color } => short(text, 16) && word(color),
            Self::Emoji { emoji } => short(emoji, 64),
            Self::File { path } => short(path, 4096),
        }
    }
}

/// How a new worktree of a project is made ready. Kept in `.crucible/worktree.json`, for everyone who works on it.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct WorktreeSetup {
    /// A command that runs in the new worktree, before the agent starts.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub setup: String,
    /// Files that Git ignores and that are copied from the project's folder, such as `.env`.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub copy: Vec<String>,
    /// A command that runs in the worktree before it is removed.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub cleanup: String,
}

impl WorktreeSetup {
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }
}

/// What another program has for the same, such as `conductor.json`. It is only offered.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FoundSetup {
    /// Within the project.
    pub file: String,
    pub setup: WorktreeSetup,
}

/// A folder of the daemon's computer and the folders in it.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Folder {
    pub path: String,
    #[serde(default)]
    pub above: Option<String>,
    /// Their names, sorted.
    pub folders: Vec<String>,
}

/// A folder that agents have worked in before Crucible.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct KnownProject {
    pub root: String,
    /// The names of the agents that know it.
    pub agents: Vec<String>,
    /// How many conversations took place there that are not Crucible's, and when the last one did.
    #[serde(default)]
    pub threads: u32,
    #[serde(default)]
    pub latest: Option<Time>,
    #[serde(default)]
    pub git: bool,
    /// The server and the repository it comes from, such as `github.com/team/tool`.
    #[serde(default)]
    pub repository: Option<String>,
}

/// Instructions that an agent has ready for a kind of task.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Skill {
    pub name: String,
    #[serde(default)]
    pub detail: String,
    /// What a message begins with to use it.
    pub text: String,
    /// The user switched it off in Crucible, for the agent's sessions from then on.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub switched_off: bool,
    /// Whose it is. Without one it is a command of the agent, which only works at the start of a message.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<SkillSource>,
}

/// Where a skill comes from.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SkillSource {
    /// Comes with a plugin.
    App,
    Repo,
    Project,
    Personal,
    /// Comes with the agent.
    System,
    #[serde(other)]
    Other,
}

/// A task that the agent of one thread gave to a subagent in another.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TaskLink {
    pub child: ThreadId,
    pub parent: ThreadId,
}

/// How busy a computer is, and how it can be woken.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Load {
    /// The system and its version, such as `Ubuntu 24.04`.
    pub system: String,
    /// All processors together, from 0 to 100.
    pub cpu: u8,
    pub memory_used: u64,
    pub memory_total: u64,
    /// The drive that holds the data of Crucible.
    pub disk_free: u64,
    pub disk_total: u64,
    /// Seconds since the computer started.
    pub up: u64,
    /// The hardware addresses of its network cards, such as `a8:a1:59:12:34:56`, for Wake-on-LAN.
    #[serde(default)]
    pub wake: Vec<String>,
    /// How many processors it has, or 0 from a daemon that does not say it.
    #[serde(default)]
    pub cpus: u16,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shape: Option<Shape>,
    /// What its work waits for.
    #[serde(default, skip_serializing_if = "crate::strain::Strain::is_calm")]
    pub strain: crate::strain::Strain,
    /// The one that holds the data of Crucible comes first.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub drives: Vec<crate::strain::Drive>,
}

/// What a computer is, for the picture beside its name.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Shape {
    Server,
    /// Rented somewhere.
    Cloud,
    /// Linux inside Windows, too.
    Linux,
    Desktop,
    Laptop,
    Small,
    Workstation,
    #[serde(other)]
    Other,
}

/// What happens to a model of Ollama.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ModelAct {
    /// Into memory, where it stays for a while.
    Load,
    /// Out of memory, so that its graphics card is free.
    Unload,
    /// Off the disk.
    Delete,
    /// From Ollama's library onto the disk.
    Pull,
}

/// What happens to a virtual machine.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VmAct {
    Start,
    /// Asks the guest to shut itself down.
    ShutDown,
    /// Asks the guest to start again.
    Reboot,
    /// Pulls the plug, for a guest that does not listen.
    PowerOff,
    /// Keeps the state of the machine under this name.
    Snapshot {
        name: String,
    },
    /// Goes back to a kept state. What happened since is lost.
    Revert {
        snapshot: String,
    },
    DeleteSnapshot {
        snapshot: String,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VmState {
    Running,
    Paused,
    Off,
    /// Starting, shutting down, crashed: on the way somewhere.
    #[serde(other)]
    Other,
}

/// A virtual machine, as libvirt says it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Vm {
    pub name: String,
    pub state: VmState,
    #[serde(default)]
    pub cpus: u32,
    /// In bytes, the most it may use.
    #[serde(default)]
    pub memory: u64,
    /// Oldest first.
    #[serde(default)]
    pub snapshots: Vec<String>,
    /// Where it answers in its network, while it runs: IPv4 first.
    #[serde(default)]
    pub addresses: Vec<String>,
}

/// The virtual machines of a computer.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Vms {
    /// `None` if libvirt is not installed, else what it said when asked.
    #[serde(default)]
    pub libvirt: Option<Result<Vec<Vm>, String>>,
}

/// A page of the browser of a project on a computer.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct BrowserTab {
    pub id: String,
    pub url: String,
    pub title: String,
    /// The tab whose page opened it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub opener: Option<String>,
}

/// What is done to the tabs of a browser. Answered with all of them.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "act", rename_all = "snake_case")]
pub enum BrowserAct {
    /// Starts the browser if it does not run yet.
    List,
    Open {
        url: String,
    },
    Close {
        tab: String,
    },
    /// Downloads a Chromium for this computer, which has none. Only when the user asks.
    Install,
    /// The user takes over the browser: agents wait until it is given back.
    Hold {
        held: bool,
    },
}

/// How a watched page is now.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct BrowserPage {
    pub url: String,
    pub title: String,
    pub loading: bool,
    pub back: bool,
    pub forward: bool,
    /// Why the page did not come, as Chromium names it. Its own page about that is shown then.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub failed: Option<String>,
}

/// A mouse button, as the page sees it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PointerButton {
    #[default]
    None,
    Left,
    Middle,
    Right,
}

/// What the user does to a watched page. Sizes and places are in points of the page.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "input", rename_all = "snake_case")]
pub enum BrowserInput {
    Move {
        x: f32,
        y: f32,
    },
    Press {
        x: f32,
        y: f32,
        button: PointerButton,
        clicks: u8,
        /// Counted as for a [`Self::Key`].
        #[serde(default)]
        modifiers: u8,
    },
    Release {
        x: f32,
        y: f32,
        button: PointerButton,
        clicks: u8,
        #[serde(default)]
        modifiers: u8,
    },
    Wheel {
        x: f32,
        y: f32,
        dx: f32,
        dy: f32,
    },
    /// Text as it is written.
    Write {
        text: String,
    },
    /// A key that is no text, pressed and let go: `key` and `code` as the web names them, with the held
    /// modifiers as the web counts them: alt 1, ctrl 2, meta 4, shift 8.
    Key {
        key: String,
        code: String,
        number: u32,
        modifiers: u8,
    },
    Size {
        width: u32,
        height: u32,
        scale: f32,
        /// The page takes itself for one on a phone or tablet: touch, and the narrow layout.
        #[serde(default)]
        mobile: bool,
    },
    /// The colors the page is asked for: `None` as the system has them.
    Scheme {
        dark: Option<bool>,
    },
    Go {
        url: String,
    },
    Back,
    Forward,
    Reload,
    /// Loads everything anew, also what the browser kept.
    ReloadAll,
    /// Stops loading.
    Stop,
    /// Deletes the cookies or what else the whole browser kept of the web, not only of this page.
    Forget {
        cookies: bool,
    },
    /// The answer to a [`BrowserAsk`].
    Answer(BrowserAnswer),
    /// One of the offered [`BrowserChoices`], by its place among them.
    Choose {
        id: u64,
        at: u32,
    },
    /// Sends a downloaded file, or one that was [`BrowserSeen::Taken`], in pieces.
    Keep {
        id: String,
    },
    /// Takes a picture of what the page shows. Answered with [`BrowserSeen::Taken`], like the next one.
    Shoot,
    /// Records the page until it is asked for with `on` off.
    Film {
        on: bool,
    },
    /// Goes to the next place with these words, or the one before. Without words nothing is marked any more.
    Find {
        words: String,
        #[serde(default)]
        back: bool,
        /// The same words are looked for once more. Otherwise a place that still fits stays.
        #[serde(default)]
        on: bool,
    },
}

impl BrowserInput {
    pub fn encode(&self) -> Vec<u8> {
        serde_json::to_vec(self).unwrap_or_default()
    }

    pub fn decode(bytes: &[u8]) -> Option<Self> {
        serde_json::from_slice(bytes).ok()
    }
}

/// What comes from a watched page: a picture, or how the page is now.
#[derive(Clone, Debug, PartialEq)]
pub enum BrowserSeen {
    /// A JPEG.
    Picture(Vec<u8>),
    Page(BrowserPage),
    /// All tabs of the browser, once one came, went or changed. Also those an agent opened.
    Tabs(Vec<BrowserTab>),
    /// A warning or an error of the page, from its console or the browser's log.
    Said(BrowserSaid),
    /// A new document was loaded: what the one before said is over.
    Loaded,
    /// What the page waits for, or that it no longer does.
    Asks(Option<BrowserAsk>),
    Choices(Option<BrowserChoices>),
    /// The user copied this in the page.
    Copied(String),
    Downloaded(BrowserDownload),
    /// Of the file that was asked for with [`BrowserInput::Keep`].
    Piece(FilePiece),
    /// The page opened another tab.
    Opened(String),
    /// How often the words are in the page that [`BrowserInput::Find`] looked for.
    Found(u32),
    /// At which of them the page is, counted from 1. Told after [`Self::Found`], if it is known.
    FoundAt(u32),
    /// An agent pointed there.
    Agent(BrowserPointer),
    /// An agent wants the page to look like this.
    Wish(BrowserWish),
    Icon(BrowserIcon),
    Taken(BrowserTaken),
}

/// `kind` and then `value` as JSON.
fn framed(kind: u8, value: &impl Serialize) -> Vec<u8> {
    [vec![kind], serde_json::to_vec(value).unwrap_or_default()].concat()
}

/// A line of a page's console.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct BrowserSaid {
    /// As the console names it: `warning`, `error` and so on.
    pub level: String,
    pub text: String,
}

impl BrowserPage {
    /// Whether it is more than the empty page of a new tab.
    pub fn shows(&self) -> bool {
        !self.url.is_empty() && self.url != "about:blank"
    }
}

impl BrowserSeen {
    pub fn encode(&self) -> Vec<u8> {
        match self {
            Self::Picture(jpeg) => [&[0], jpeg.as_slice()].concat(),
            Self::Page(page) => framed(1, page),
            Self::Tabs(tabs) => framed(2, tabs),
            Self::Said(said) => framed(3, said),
            Self::Loaded => vec![4],
            Self::Asks(ask) => framed(5, ask),
            Self::Choices(choices) => framed(6, choices),
            Self::Copied(text) => framed(7, text),
            Self::Downloaded(it) => framed(8, it),
            Self::Piece(FilePiece::More(bytes)) => [&[9, 0], bytes.as_slice()].concat(),
            Self::Piece(FilePiece::End) => vec![9, 1],
            Self::Piece(FilePiece::Failed) => vec![9, 2],
            Self::Opened(tab) => framed(10, tab),
            Self::Agent(at) => framed(11, at),
            Self::Wish(wish) => framed(12, wish),
            Self::Found(count) => framed(13, count),
            Self::Icon(icon) => framed(14, icon),
            Self::FoundAt(at) => framed(15, at),
            Self::Taken(taken) => framed(16, taken),
        }
    }

    /// `None` for what this version does not know, and for the empty frame that ends it.
    pub fn decode(bytes: &[u8]) -> Option<Self> {
        match bytes.split_first()? {
            (0, jpeg) => Some(Self::Picture(jpeg.to_vec())),
            (1, page) => serde_json::from_slice(page).ok().map(Self::Page),
            (2, tabs) => serde_json::from_slice(tabs).ok().map(Self::Tabs),
            (3, said) => serde_json::from_slice(said).ok().map(Self::Said),
            (4, _) => Some(Self::Loaded),
            (5, ask) => serde_json::from_slice(ask).ok().map(Self::Asks),
            (6, choices) => serde_json::from_slice(choices).ok().map(Self::Choices),
            (7, text) => serde_json::from_slice(text).ok().map(Self::Copied),
            (8, it) => serde_json::from_slice(it).ok().map(Self::Downloaded),
            (9, piece) => Some(Self::Piece(match piece.split_first()? {
                (0, bytes) => FilePiece::More(bytes.to_vec()),
                (1, _) => FilePiece::End,
                _ => FilePiece::Failed,
            })),
            (10, tab) => serde_json::from_slice(tab).ok().map(Self::Opened),
            (11, at) => serde_json::from_slice(at).ok().map(Self::Agent),
            (12, wish) => serde_json::from_slice(wish).ok().map(Self::Wish),
            (13, count) => serde_json::from_slice(count).ok().map(Self::Found),
            (14, icon) => serde_json::from_slice(icon).ok().map(Self::Icon),
            (15, at) => serde_json::from_slice(at).ok().map(Self::FoundAt),
            (16, taken) => serde_json::from_slice(taken).ok().map(Self::Taken),
            _ => None,
        }
    }
}

/// Local models on a computer, and the graphics cards they run on.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Local {
    #[serde(default)]
    pub gpus: Vec<Gpu>,
    /// The programs that use a graphics card now.
    #[serde(default)]
    pub consumers: Vec<GpuConsumer>,
    /// `None` if Ollama is not installed.
    #[serde(default)]
    pub ollama: Option<Ollama>,
    /// The version of llama-server, if it is installed.
    #[serde(default)]
    pub llama_server: Option<String>,
    /// The llama-server that Crucible started, or that ended last.
    #[serde(default)]
    pub llama_running: Option<Box<LlamaRunning>>,
    /// The model Ollama is downloading now.
    #[serde(default)]
    pub pulling: Option<Box<Pulling>>,
}

/// How far a download of Ollama is.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Pulling {
    pub model: String,
    /// What Ollama says it does, such as `pulling manifest`.
    #[serde(default)]
    pub status: String,
    /// Bytes of the part it downloads now, where it says.
    #[serde(default)]
    pub completed: u64,
    #[serde(default)]
    pub total: u64,
}

/// How llama-server is to run a model.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LlamaStart {
    /// The GGUF file.
    pub model: String,
    /// Tokens of context.
    pub context: u32,
    /// How many layers go to the graphics card, 0 for none.
    pub gpu_layers: u32,
    /// 0 for the first free one from 8080 on.
    pub port: u16,
    /// Whether the models Ollama holds on the graphics card are unloaded first.
    #[serde(default)]
    pub free_gpu: bool,
    /// Stops it after so many minutes without a request; never with `None`.
    #[serde(default)]
    pub idle_minutes: Option<u32>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LlamaRunning {
    pub start: LlamaStart,
    #[serde(default)]
    pub pid: Option<u32>,
    /// How it ended, if it did.
    #[serde(default)]
    pub ended: Option<String>,
    /// The last lines it wrote.
    #[serde(default)]
    pub log: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Gpu {
    pub name: String,
    /// Memory in MiB.
    pub used: u64,
    pub total: u64,
    /// How busy it is, in percent.
    #[serde(default)]
    pub busy: Option<u8>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct GpuConsumer {
    pub pid: u32,
    pub name: String,
    /// Memory in MiB, where the system says it.
    #[serde(default)]
    pub used: Option<u64>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Ollama {
    #[serde(default)]
    pub version: Option<String>,
    /// Its models, or why they could not be listed, such as when its server does not run.
    pub models: Result<Vec<LocalModel>, String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LocalModel {
    pub name: String,
    /// As the program says it, such as `2.0 GB`.
    pub size: String,
    /// Where it runs while it is loaded, such as `100% GPU`.
    #[serde(default)]
    pub loaded: Option<String>,
}

/// A plugin of an agent, as the agent last said.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Plugin {
    pub name: String,
    /// How the agent's settings name it, such as `name@marketplace`.
    pub id: String,
    /// The user switched it off in Crucible, for the agent's sessions from then on.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub switched_off: bool,
}

/// An MCP server of an agent, as the agent last said.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Server {
    pub name: String,
    pub state: ServerState,
    /// The names of its tools, where the agent says them.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tools: Vec<String>,
    /// What went wrong, in the agent's words.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub problem: Option<String>,
    /// The user switched it off in Crucible, and agents of this account start without it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub switched_off: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ServerState {
    Ready,
    Starting,
    /// Somebody has to sign in first.
    SignIn,
    Failed,
    /// Switched off in the agent's settings.
    Off,
    #[serde(other)]
    Unknown,
}

/// The message that asks an agent to sum up the conversation so far, which frees most of its context.
pub const COMPACT: &str = "/compact";

/// What the notice says where an agent summed up the conversation. Nothing above it is in its memory any more.
pub const COMPACTED: &str = "The conversation was compacted.";

const COMPACTED_AFTER: (&str, &str) = ("The conversation was compacted after a rest of ", ".");

/// What it says where the user wanted that when they came back after so many minutes.
pub fn compacted_after(minutes: u64) -> String {
    format!("{}{}{}", COMPACTED_AFTER.0, rested(minutes), COMPACTED_AFTER.1)
}

/// Whether a notice says that the conversation was summed up, and after what rest if it says one.
pub fn compacted_in(notice: &str) -> Option<Option<&str>> {
    let rest = notice.strip_prefix(COMPACTED_AFTER.0).and_then(|it| it.strip_suffix(COMPACTED_AFTER.1));
    (notice == COMPACTED || rest.is_some()).then_some(rest)
}

/// So many minutes, such as `1h 5m`.
pub fn rested(minutes: u64) -> String {
    if minutes < 60 { format!("{minutes}m") } else { format!("{}h {}m", minutes / 60, minutes % 60) }
}

/// What it says first in a turn that sums up without a message, before the message that the user sent meanwhile.
pub const COMPACTS_FIRST: &str = "The conversation is compacted before the next message.";

/// The same where nobody sent anything.
pub const COMPACTS_IDLE: &str = "The conversation is compacted before the provider's cache expires.";

/// What the notice says where the middle of a conversation was left out when it was brought in.
pub fn omitted(messages: usize) -> String {
    format!("{messages}{OMITTED}")
}

/// How many messages such a notice speaks of.
pub fn omitted_in(notice: &str) -> Option<usize> {
    notice.strip_suffix(OMITTED)?.parse().ok()
}

/// What stands in a thread for a session of which the agent does not repeat what was said.
pub const UNTOLD: &str = "The agent has the earlier messages, but does not repeat them.";

const OMITTED: &str = " earlier messages were not imported.";

/// What the notice says where the agent cannot use an MCP server before the user signs in there.
pub fn sign_in_wanted(server: &str) -> String {
    format!("{SERVER}{server}{SIGN_IN}")
}

/// The server such a notice is about.
pub fn wants_sign_in(notice: &str) -> Option<&str> {
    notice.strip_prefix(SERVER)?.strip_suffix(SIGN_IN)
}

const SERVER: &str = "MCP server ";
const SIGN_IN: &str = " needs a sign-in";

/// What the notice says where a turn began in a new session, see [`Delivery::Fresh`].
pub const FRESH: &str = "New session";

/// What the notice says where the provider could not go on with its session, so that a new one was told what was said.
pub const LOST: &str = "The agent's session could not be continued. A new one was told what was said so far.";

/// What the notice says where the files could not be kept before a turn, so there is no way back to them.
pub const UNKEPT: &str = "The files as they were before this turn were not kept.";

/// The error of a turn that never began, because the command that makes its worktree ready failed.
pub const SETUP_FAILED: &str = "the setup of the worktree failed";

/// How much is done without anybody having asked for it: asking servers what is new, and looking at the agents.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Chores {
    /// What the rest was at first. With `Performance` a window counts also while nobody works in it.
    pub way: ChoresWay,
    /// After how many seconds a server is asked for new commits again, or never with 0.
    pub fetch: u32,
    /// Nothing is done while the computer is locked.
    pub locked: bool,
    /// Nor while it saves power.
    pub saving: bool,
    /// Nor while it runs on its battery.
    pub battery: bool,
}

impl Default for Chores {
    fn default() -> Self {
        ChoresWay::default().chores()
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ChoresWay {
    #[default]
    Balanced,
    Performance,
    Saver,
}

impl ChoresWay {
    pub const ALL: [Self; 3] = [Self::Balanced, Self::Performance, Self::Saver];

    pub fn chores(self) -> Chores {
        let usual = Chores { way: self, fetch: 30, locked: true, saving: true, battery: false };
        match self {
            Self::Balanced => usual,
            Self::Performance => Chores { fetch: 15, saving: false, ..usual },
            Self::Saver => Chores { fetch: 0, battery: true, ..usual },
        }
    }

    /// The [`Upkeep::every`] that goes with it.
    pub fn every(self) -> u32 {
        match self {
            Self::Balanced => 300,
            Self::Performance => 60,
            Self::Saver => 900,
        }
    }
}

/// What the daemon does on its own, and after how many days. Zero is never.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Terms {
    /// Without work, a thread counts as done.
    pub settle: u32,
    /// So does one whose pull request was merged. One whose pull request was closed always does.
    pub merged: bool,
    /// One with a pull request does not count as done only because nobody works in it.
    pub keep_pulls: bool,
    /// Once every thread in a worktree is done, its build folders are no longer needed.
    pub clean: u32,
    /// How files once were is forgotten.
    pub forget: u32,
    /// A thread that the limit of a subscription stopped goes on once that starts over. The user can say otherwise
    /// for each one, see [`Thread::resumes`].
    pub resume: bool,
    /// Until then it is out of sight.
    pub put_off: bool,
    /// A turn that ended with the daemon goes on with the next one.
    pub carry_on: bool,
    /// The computer does not go to sleep while an agent works.
    pub awake: bool,
    pub chores: Chores,
    pub idle: Idle,
}

/// When a conversation is summed up that fills much of the context and that nothing happened in for a while. The
/// provider has forgotten it by then, and reading all of it again costs a lot.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Idle {
    /// Before the next message, if the user does not want otherwise there.
    #[default]
    Returning,
    /// Shortly before the provider forgets it.
    Expiring,
    Never,
}

impl Idle {
    pub const ALL: [Self; 3] = [Self::Returning, Self::Expiring, Self::Never];
    /// How many tokens are worth it.
    pub const LEAST: u64 = 200_000;
}

impl Default for Terms {
    fn default() -> Self {
        Self {
            settle: 7,
            merged: true,
            keep_pulls: false,
            clean: 3,
            forget: 30,
            resume: false,
            put_off: false,
            carry_on: true,
            awake: true,
            chores: Chores::default(),
            idle: Idle::default(),
        }
    }
}

/// How much an agent may do without asking.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Mode {
    /// May change nothing.
    ReadOnly,
    /// Asks before commands and changes.
    #[default]
    Supervised,
    /// Changes files without asking, asks before commands.
    AcceptEdits,
    /// The provider decides what is risky.
    Automatic,
    /// Never asks.
    Full,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ThreadState {
    #[default]
    Active,
    /// Done: still readable and searchable, and active again with the next message.
    Settled,
    Archived,
}

/// What is known of a watched pull request.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Watching {
    /// What its agent was told already, such as `check:<name>:<commit>`.
    pub told: std::collections::BTreeSet<String>,
    /// Remarks up to then were there when watching began, or were told.
    pub since: Time,
}

/// A machine the user looks after, or a virtual one that runs on it, by their ids.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct WorkOn {
    pub machine: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub vm: Option<String>,
}

/// Where an agent asked to go on with its thread, by the ids of what this computer looks after. The user decides.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Onward {
    pub machine: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub vm: Option<String>,
    /// A new virtual machine from it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub template: Option<String>,
    /// To the computer that the thread came from, whatever the machine is.
    pub back: bool,
    /// What it needs there, for the user.
    pub why: String,
    /// What the agent there is told to do first.
    pub first: String,
}

/// A pull request or an issue that has to do with a thread.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Linked {
    /// The one it is shown in.
    pub project: ProjectId,
    /// As it was when somebody last looked.
    pub item: LinkedItem,
    /// When it was linked.
    #[serde(default)]
    pub at: Time,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LinkedItem {
    Pull(Box<Pull>),
    Issue(Box<Issue>),
}

/// What tells linked ones apart.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct LinkKey {
    pub project: ProjectId,
    pub issue: bool,
    pub number: u64,
}

impl Linked {
    pub fn key(&self) -> LinkKey {
        let (issue, number) = match &self.item {
            LinkedItem::Pull(it) => (false, it.number),
            LinkedItem::Issue(it) => (true, it.number),
        };
        LinkKey { project: self.project, issue, number }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Thread {
    pub id: ThreadId,
    #[serde(default)]
    pub project: Option<ProjectId>,
    pub title: String,
    /// The provider account this thread runs with.
    pub account: String,
    #[serde(default)]
    pub model: Option<String>,
    #[serde(default)]
    pub effort: Option<String>,
    #[serde(default, skip_serializing_if = "Extras::is_empty")]
    pub extras: Extras,
    #[serde(default)]
    pub mode: Mode,
    pub workdir: String,
    /// The branch of the thread's own worktree, if it has one.
    #[serde(default)]
    pub branch: Option<String>,
    /// The branch that one starts at and is compared with. Without it, what the project is on.
    #[serde(default)]
    pub base: Option<String>,
    /// Whose files it started with, instead of those of a branch.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub origin: Option<Origin>,
    /// Whether it starts at what the server has, if that was said for this thread.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub remote: Option<bool>,
    #[serde(default)]
    pub state: ThreadState,
    #[serde(default)]
    pub pinned: bool,
    /// Its pull request is watched, and what fails or is said there goes to its agent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub watching: Option<Watching>,
    #[serde(default)]
    pub snoozed_until: Option<Time>,
    /// Whether it goes on once the limit starts over that stopped this turn, if the user said so for this one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub resumes: Option<(TurnId, bool)>,
    /// It never settles on its own.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub stays: bool,
    /// When the user last brought it back from the settled or archived ones.
    #[serde(default)]
    pub revived: Option<Time>,
    /// When it was settled or archived, unless that was undone.
    #[serde(default)]
    pub settled: Option<Time>,
    /// Its files went back to an earlier state, and the agent does not know yet.
    #[serde(default)]
    pub restored: bool,
    /// It works in another folder than before, and the agent does not know yet.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub moved: bool,
    /// The pull requests and issues it has to do with, besides the pull request of its branch.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub links: Vec<Linked>,
    /// Where the user wants its work done, unless that is here.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub work_on: Option<WorkOn>,
    /// It worked on a machine before, and its agent may still think of that.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub was_away: bool,
    /// Its agent asked to go on somewhere else, and the user did not decide yet.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub onward: Option<Onward>,
    /// Turns whose saved files the user wants to keep for good.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub kept: Vec<TurnId>,
    /// Finished since the user last looked.
    #[serde(default)]
    pub unread: bool,
    /// Messages waiting for the running turn to end.
    #[serde(default)]
    pub queue: Vec<Queued>,
    /// What the agent started and goes on without a turn. It ends with the session.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub background: Vec<Background>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub goal: Option<crate::Goal>,
    /// The provider's own session, to resume it.
    #[serde(default)]
    pub native: Option<String>,
    /// Where its next session branches off, as long as it has none of its own.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from: Option<Point>,
    /// The user went back to before this turn. It and all after it are gone once something is sent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rewound: Option<Rewound>,
    /// It began beside this thread, as a side chat that is shown there and not listed on its own.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub side: Option<ThreadId>,
    /// Its files may hold work from messages it does not know, and the agent was not told yet.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub ahead: bool,
    /// The provider could not go on with its session. The next one begins without it and is told what was said.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub lost: bool,
    /// What went on in the background when its session ended by itself. The agent does not know yet.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub dropped: Vec<Background>,
    /// It is handed over to another computer, or about to be. Nothing new happens in it here.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gone: Option<Gone>,
    /// It was handed over from another computer.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub came: Option<Came>,
    /// The thread it branched off from, unless it is a side chat of that one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub forked: Option<ThreadId>,
    /// What was brought back from threads that branched off here, and the agent was not told yet.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub merged: Vec<Merged>,
    /// The branch its folder was on when it last worked there, if it has none of its own.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ran_on: Option<String>,
    /// When it was brought in from the records of the agent's program, where it began.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub brought: Option<Time>,
    /// Counts provider sessions. Answers and events of an earlier one no longer apply.
    #[serde(default)]
    pub generation: u64,
    pub created: Time,
    pub updated: Time,
}

/// Where a thread went.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Gone {
    pub id: HandoverId,
    /// The computer it goes on at, once that confirmed it. Until then it is locked here and there.
    #[serde(default)]
    pub to: Option<String>,
}

/// Where a thread came from.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Came {
    pub id: HandoverId,
    pub from: String,
    /// Whether the computer it came from gave it up. Until then nothing happens in it.
    #[serde(default)]
    pub open: bool,
    /// What happened there, as the user confirmed it. The agent is told with the next message, then it is gone.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub story: Option<String>,
}

/// What happened in a thread since it branched off. The agent of the one it came from is told with the next message,
/// then it is gone.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Merged {
    pub from: ThreadId,
    pub title: String,
    pub story: String,
}

/// Everything another computer needs to go on with a thread. What Git ignores, secrets and sign-ins stay behind.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Parcel {
    /// Not `id`, which the answer it comes in has already.
    pub handover: HandoverId,
    pub thread: ThreadId,
    pub title: String,
    /// Where the repository is on a server, to find the same one there.
    #[serde(default)]
    pub remote: Option<String>,
    #[serde(default)]
    pub branch: Option<String>,
    /// The branch the thread started from.
    #[serde(default)]
    pub from: Option<String>,
    /// The commit the work began at, which the other side most likely has. Empty if the bundle has all history.
    pub base: String,
    pub head: String,
    /// The commits after `base`, as `git bundle`.
    pub bundle: Blob,
    /// What is not committed, as a binary patch against `head`.
    pub patch: Blob,
    pub commits: u32,
    pub files: Vec<String>,
    /// Of all that is moved, counted by Git.
    pub sum: String,
    /// What was said, the latest last, for the user to shorten before the agent there reads it.
    pub story: String,
    #[serde(default)]
    pub model: Option<String>,
    #[serde(default)]
    pub effort: Option<String>,
    #[serde(default, skip_serializing_if = "Extras::is_empty")]
    pub extras: Extras,
}

/// Runs in the daemon, also without a window, and ends with it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Terminal {
    pub id: TerminalId,
    pub place: TerminalPlace,
    /// As its program set it, or what it was opened with. Empty for the user's own shell.
    #[serde(default)]
    pub title: String,
    /// Its program could not really run. What it wrote can still be read.
    #[serde(default)]
    pub ended: bool,
    #[serde(default)]
    pub code: Option<u32>,
}

/// The program of an agent.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Install {
    pub provider: String,
    pub name: String,
    #[serde(default)]
    pub version: Option<String>,
    /// The one an update would bring, if that is known.
    #[serde(default)]
    pub newest: Option<String>,
    /// That one is newer than the installed one.
    #[serde(default)]
    pub outdated: bool,
    /// `None` if it is not installed.
    #[serde(default)]
    pub place: Option<String>,
    /// It is there and does not start, because npm left out a part of it. Installing it again helps.
    #[serde(default)]
    pub broken: bool,
    #[serde(default)]
    pub way: Way,
    /// Crucible can update it, or install it if it is missing.
    #[serde(default)]
    pub runs: bool,
    /// The command for that, or the one for the user where Crucible cannot.
    #[serde(default)]
    pub line: Option<String>,
    /// It is being installed. This is what the tool said last.
    #[serde(default)]
    pub running: Option<String>,
    /// Why that did not work the last time, in the words of the tool.
    #[serde(default)]
    pub problem: Option<String>,
}

/// How a program came to the computer.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Way {
    /// By the installer of its maker, and it updates itself.
    Own,
    Npm,
    Pnpm,
    Bun,
    Yarn,
    Volta,
    Homebrew,
    Mise,
    Winget,
    Chocolatey,
    MacPorts,
    Nix,
    #[default]
    #[serde(other)]
    Unknown,
}

/// Something that can run in a terminal instead of the user's own shell.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Program {
    pub id: String,
    pub name: String,
    /// An agent's own interface and no shell.
    #[serde(default)]
    pub agent: bool,
}

/// The folder a terminal starts in.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "in", rename_all = "snake_case")]
pub enum TerminalPlace {
    Thread {
        thread: ThreadId,
    },
    Project {
        project: ProjectId,
    },
    /// The user's own folder, outside of any project.
    Machine,
}

/// A command or an agent in the background.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Background {
    /// The provider's name for it.
    pub id: String,
    /// The call that began it, where that is known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub call: Option<String>,
    /// The file that a command writes to, where the daemon runs, if its call does not say what it writes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub file: Option<String>,
    pub title: String,
    #[serde(default)]
    pub class: ToolClass,
    /// When the daemon first heard of it.
    #[serde(default)]
    pub since: Time,
}

/// A program that an agent started and that listens for connections, such as a development server.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Listening {
    pub pid: u32,
    pub name: String,
    pub ports: Vec<u16>,
    pub since: Time,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Queued {
    pub turn: TurnId,
    pub text: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub attachments: Vec<Attachment>,
    /// Sent with [`Delivery::Fresh`].
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub fresh: bool,
}

/// The files in a folder.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Files {
    /// From the folder on, with `/` on every system.
    pub paths: Vec<String>,
    /// There are more.
    #[serde(default)]
    pub cut: bool,
}

/// Lines of files with what was looked for, file by file.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Found {
    pub lines: Vec<FoundLine>,
    /// There are more.
    #[serde(default)]
    pub cut: bool,
    /// Nothing was looked for, as the words are no regular expression.
    #[serde(default)]
    pub invalid: bool,
}

/// What counts as the same words. By default they may be capitalized in any way and be a part of others.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Strictly {
    pub case: bool,
    /// Not within a longer word.
    pub whole: bool,
    /// They are a regular expression.
    pub pattern: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FoundLine {
    /// As in [`Files`].
    pub path: String,
    /// Counted from 1.
    pub line: usize,
    /// Without the space around it. Of a long line only what is around the words.
    pub text: String,
    /// Where in this text the words are, in bytes.
    #[serde(default)]
    pub marks: Vec<Range<usize>>,
}

/// Messages and answers with what was looked for, the latest first.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Said {
    pub lines: Vec<SaidLine>,
    /// There are more.
    #[serde(default)]
    pub cut: bool,
}

/// What the agents used, one entry for each turn that says so, the oldest first.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Spent {
    pub turns: Vec<SpentTurn>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SpentTurn {
    pub thread: ThreadId,
    /// When the turn began.
    pub at: Time,
    /// In tokens. What was read from the cache and written to it is not part of `input`.
    pub input: u64,
    pub output: u64,
    /// The part of `output` that nobody reads, where the agent says so.
    #[serde(default)]
    pub thinking: u64,
    #[serde(default)]
    pub cache_read: u64,
    #[serde(default)]
    pub cache_write: u64,
    /// What the API would charge, in US dollars. Unknown if the provider does not say.
    #[serde(default)]
    pub cost: Option<f64>,
    /// What of it each kind of token cost, where the prices of the model are known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kinds: Option<KindCosts>,
    /// What of it was for answers that came faster, if any did.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub speeds: Option<SpeedCosts>,
    /// See [`Turn::using`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub using: Option<Using>,
    /// The model that its own counts as, where the user says so.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub counts_as: Option<String>,
    /// See [`Usage::limits`].
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub limits: Vec<Limit>,
}

/// A server the user added that says what is left of quotas. A window never hears of its token.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct QuotaSource {
    pub id: String,
    /// What the user calls it. May be empty.
    #[serde(default)]
    pub label: String,
    pub url: String,
    /// Where its token is read from, if that is not kept here.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub token_from: Option<crate::SecretReference>,
    /// What it said last, if it was asked since the daemon started.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub read: Option<QuotaReading>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct QuotaReading {
    pub at: Time,
    #[serde(default)]
    pub accounts: Vec<QuotaAccount>,
    /// It could not be read, or said something else.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub failed: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct QuotaAccount {
    pub name: String,
    pub windows: Vec<QuotaWindow>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct QuotaWindow {
    pub name: String,
    /// The part of it used, 1 being all of it.
    pub used: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub resets: Option<Time>,
}

/// What the user says models cost. Each is named as the agents name it.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Prices {
    pub own: BTreeMap<String, Price>,
    /// Models whose use counts as that of another one.
    pub counts_as: BTreeMap<String, String>,
}

/// In US dollars for a million tokens.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Price {
    pub input: f64,
    pub output: f64,
    /// As much as the input if nobody says so. The same goes for what is written to the cache.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cache_read: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cache_write: Option<f64>,
}

/// What tokens cost by their kind, in US dollars.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct KindCosts {
    pub input: f64,
    pub output: f64,
    pub cache_read: f64,
    pub cache_write: f64,
    /// How much more it would have been had nothing been read from the cache. Not part of the cost.
    pub saved: f64,
}

/// What answers that came faster cost, in US dollars.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SpeedCosts {
    pub fast: f64,
    pub ultrafast: f64,
    /// How much less both would have been at the usual speed, where the prices are known.
    pub premium: f64,
}

impl std::ops::AddAssign for SpeedCosts {
    fn add_assign(&mut self, other: Self) {
        self.fast += other.fast;
        self.ultrafast += other.ultrafast;
        self.premium += other.premium;
    }
}

/// What the agents used outside Crucible, as their own records say.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Elsewhere {
    pub records: Vec<Records>,
    /// The oldest first.
    pub uses: Vec<Use>,
}

/// The records of an account's own program.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Records {
    pub account: String,
    pub folders: Vec<String>,
    /// Whether they may be read, if the user decided. Until then they are not.
    #[serde(default)]
    pub allowed: Option<bool>,
}

/// What one model used in one folder within an hour.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Use {
    pub account: String,
    /// The time of the last answer.
    pub at: Time,
    pub model: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub effort: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub folder: Option<String>,
    /// How many messages of the user were answered. None if an earlier hour counts them.
    pub turns: u32,
    /// As in [`SpentTurn`].
    pub input: u64,
    pub output: u64,
    #[serde(default)]
    pub thinking: u64,
    pub cache_read: u64,
    pub cache_write: u64,
    /// At the prices of the API, in US dollars. Unknown for a model without a known price.
    #[serde(default)]
    pub cost: Option<f64>,
    /// As in [`SpentTurn`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kinds: Option<KindCosts>,
    /// As in [`SpentTurn`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub speeds: Option<SpeedCosts>,
    /// One number for each conversation it was in, only to count them.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sessions: Vec<u64>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SaidLine {
    pub thread: ThreadId,
    pub item: ItemId,
    /// The line with the first of the words, or of a long one what is around them.
    pub text: String,
    /// Whether the user wrote it, and not an agent.
    #[serde(default)]
    pub own: bool,
}

/// What is in a file.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "content", rename_all = "snake_case")]
pub enum Content {
    Text {
        text: String,
        /// Says whether the file is still the same.
        version: String,
    },
    Binary {
        bytes: u64,
        #[serde(default)]
        version: String,
    },
    /// Too large to be shown as text.
    Large {
        bytes: u64,
        #[serde(default)]
        version: String,
    },
}

/// Part of a file, for a window on another computer.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FilePart {
    pub data: Blob,
    /// How large all of the file is.
    pub bytes: u64,
    /// With another one, the parts do not belong together.
    pub version: String,
}

impl FilePart {
    /// No part is larger. What else the two computers have to say passes between the parts.
    pub const LARGEST: usize = 512 * 1024;
}

/// Something the user gave to a message.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Attachment {
    pub name: String,
    /// Where the daemon runs.
    pub path: String,
    /// The model sees it. Any other file is for the agent to read.
    #[serde(default)]
    pub image: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TurnState {
    Starting,
    Running,
    /// A request waits for the user.
    Waiting,
    Stopping,
    Finished,
    Stopped,
    /// The provider's process or the daemon went away.
    Interrupted,
    Failed,
}

impl TurnState {
    /// Still owned by a provider.
    pub fn is_active(self) -> bool {
        matches!(self, Self::Starting | Self::Running | Self::Waiting | Self::Stopping)
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Usage {
    #[serde(default)]
    pub input: u64,
    #[serde(default)]
    pub output: u64,
    /// The part of `output` that nobody reads, where the agent says so.
    #[serde(default)]
    pub thinking: u64,
    #[serde(default)]
    pub cache_read: u64,
    #[serde(default)]
    pub cache_write: u64,
    /// What the API would charge, in US dollars. Unknown if the provider does not say.
    #[serde(default)]
    pub cost: Option<f64>,
    /// How full the model's memory of the conversation was at the end.
    #[serde(default)]
    pub context: Option<Context>,
    /// Until when the provider has the conversation at hand, if it says so.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kept: Option<Time>,
    /// The limits of the subscription as the agent last reported them. Empty where it reports none.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub limits: Vec<Limit>,
    /// What the agent brings along into that memory before anyone said something, if the provider breaks it down.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub setup: Vec<Share>,
}

/// One window of a subscription's limits.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Limit {
    /// What the agent calls it, such as `five_hour` or `seven_day`. What follows a known name after `_` is what
    /// the window is for alone, such as a model: `seven_day_opus`.
    pub window: String,
    /// How long it lasts, in milliseconds, where the agent says so.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lasts: Option<Time>,
    /// The part of it used, 1 being all of it. Unknown if the agent did not say.
    #[serde(default)]
    pub used: Option<f64>,
    /// When it starts over. Unknown if the agent did not say.
    #[serde(default)]
    pub resets: Option<Time>,
    /// Past the point at which the provider warns.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub warned: bool,
    /// Used up until it starts over.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub reached: bool,
}

/// A part of the model's memory that does not come from the conversation.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Share {
    pub kind: ShareKind,
    pub tokens: u64,
    /// What it is made of, as far as the provider says so.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub pieces: Vec<Piece>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Piece {
    pub name: String,
    pub tokens: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ShareKind {
    /// The provider's own instructions.
    System,
    Tools,
    Mcp,
    /// Descriptions of the subagents it can start.
    Agents,
    /// Files such as `AGENTS.md` and `CLAUDE.md`.
    Rules,
    Skills,
    #[serde(other)]
    Other,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Context {
    /// In tokens.
    pub used: u64,
    /// How many fit, if the provider says so.
    #[serde(default)]
    pub size: Option<u64>,
    /// At how many the provider sums up what was said before by itself, if it says so.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub compacts: Option<u64>,
}

/// One message and everything the agent does about it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Turn {
    pub id: TurnId,
    pub thread: ThreadId,
    pub state: TurnState,
    pub started: Time,
    #[serde(default)]
    pub ended: Option<Time>,
    #[serde(default)]
    pub usage: Option<Usage>,
    #[serde(default)]
    pub error: Option<String>,
    /// The agent began it without a message from the user.
    #[serde(default)]
    pub on_its_own: bool,
    /// Another agent worked in the same folder meanwhile, so its changes cannot be told apart.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub shared: bool,
    /// Only sums up the conversation, see [`COMPACT`].
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub compacts: bool,
    /// Its session knows nothing of the turns before.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub fresh: bool,
    /// What the thread was set to when the turn began. Unknown for a turn from before this was kept.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub using: Option<Using>,
    /// Where the conversation stood with the provider when it ended, if it can go on from there again.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub at: Option<Point>,
}

impl Turn {
    /// The window of a subscription that stopped it. Of several, the one that starts over last.
    pub fn stopped_by(&self) -> Option<&Limit> {
        let limits = self.usage.as_ref().filter(|_| self.state == TurnState::Failed)?.limits.iter();
        limits.filter(|it| it.reached).max_by_key(|it| it.resets)
    }
}

/// A place in a conversation, as the provider knows it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Point {
    /// Its session.
    pub native: String,
    /// The last message or turn in it that still counts.
    pub at: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Rewound {
    pub turn: TurnId,
    /// What is left of the conversation ends here. `None` if nothing is left.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub to: Option<Point>,
}

/// The model, the effort and the speed a turn was asked with. `None` is what the agent takes by itself.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Using {
    #[serde(default)]
    pub model: Option<String>,
    #[serde(default)]
    pub effort: Option<String>,
    /// See [`Extra::Speed`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub speed: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Item {
    pub id: ItemId,
    pub thread: ThreadId,
    pub turn: TurnId,
    /// When it began and was done, for what takes time: tools, thoughts, and messages into a running turn until
    /// the agent has read them. Missing on others and on records of older versions.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub started: Option<Time>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ended: Option<Time>,
    #[serde(flatten)]
    pub kind: ItemKind,
}

impl Item {
    /// Whether it is a message into a running turn that the agent has not read yet.
    pub fn unread(&self) -> bool {
        matches!(self.kind, ItemKind::User { .. }) && self.started.is_some() && self.ended.is_none()
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ItemKind {
    User {
        text: String,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        attachments: Vec<Attachment>,
    },
    Text {
        text: String,
    },
    Thinking {
        text: String,
        #[serde(default)]
        done: bool,
    },
    Tool(Tool),
    /// What a subagent said. That goes to the agent that asked it, not to the user.
    Said {
        text: String,
        /// The call of the subagent.
        parent: String,
    },
    /// Something the user should know about the session, such as a compaction.
    Notice {
        text: String,
    },
    Page(HtmlPage),
    Retry(Retry),
    /// Goes on when its turn is over, for as long as the session lives.
    Flow(crate::Flow),
    #[serde(other)]
    Unknown,
}

/// The provider did not answer, and its agent asks again by itself.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Retry {
    /// Which try this is, counted from one.
    pub attempt: u32,
    /// After how many it gives up. `None` if it does not say so.
    #[serde(default)]
    pub most: Option<u32>,
    /// How many milliseconds it waits before.
    #[serde(default)]
    pub wait: Option<u64>,
    /// What went wrong, in the words of the provider.
    pub why: String,
    /// Whether the limit of the account is the reason.
    #[serde(default)]
    pub limited: bool,
    /// `Done` once the provider answered.
    pub state: ToolState,
}

/// A page of HTML that an agent drew for the conversation, such as a chart.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct HtmlPage {
    pub title: String,
    /// The file it is kept in, where the daemon runs.
    pub path: String,
    /// How high it was when the agent drew it.
    #[serde(default)]
    pub height: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ToolState {
    Running,
    Done,
    Failed,
    /// Refused by the user or cut off by a stop.
    Cancelled,
}

/// What a tool does, so that the interface can show it without knowing the provider's names.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ToolClass {
    Read,
    Search,
    Edit,
    Command,
    Web,
    Task,
    Todo,
    #[default]
    #[serde(other)]
    Other,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Tool {
    /// The provider's id for this call.
    pub call: String,
    pub name: String,
    #[serde(default)]
    pub class: ToolClass,
    /// One line: the file, the command or the search.
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub input: Value,
    #[serde(default)]
    pub output: String,
    /// The change as a unified diff, for edits.
    #[serde(default)]
    pub diff: Option<String>,
    pub state: ToolState,
    /// The call of the subagent this ran in.
    #[serde(default)]
    pub parent: Option<String>,
    /// What it gave back beside its words, such as a picture of a page.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub images: Vec<Attachment>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Request {
    pub id: RequestId,
    pub thread: ThreadId,
    pub turn: TurnId,
    /// The provider session that asked. An answer only counts for that one.
    pub generation: u64,
    /// The provider's id for this request.
    pub native: String,
    #[serde(flatten)]
    pub kind: RequestKind,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum RequestKind {
    Permission {
        tool: String,
        #[serde(default)]
        class: ToolClass,
        title: String,
        #[serde(default)]
        input: Value,
        /// Whether it can be given for as long as the agent's session lives.
        #[serde(default)]
        lasting: bool,
        /// One of Crucible's own tools, for which leave can be given for good in the project.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        always: Option<String>,
    },
    Question {
        questions: Vec<Question>,
    },
    Plan {
        plan: String,
    },
    /// Answered with [`Call::AnswerSecret`](crate::Call::AnswerSecret), or declined like the others.
    Secret(crate::SecretWish),
}

impl RequestKind {
    /// Whether the agent wants to be told something, and not only whether it may.
    pub fn wants_input(&self) -> bool {
        matches!(self, Self::Question { .. } | Self::Secret(_))
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Question {
    pub header: String,
    pub text: String,
    #[serde(default)]
    pub multiple: bool,
    #[serde(default)]
    pub options: Vec<Choice>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Choice {
    pub label: String,
    #[serde(default)]
    pub description: String,
}

/// Leave to use one of Crucible's own tools without asking, for the agents of an account in a project.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ToolLeave {
    pub project: ProjectId,
    pub account: String,
    pub tool: String,
}

/// The user's decision. It is valid once, for exactly the request it names.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "answer", rename_all = "snake_case")]
pub enum Answer {
    Allow,
    /// This and what is like it, for as long as the agent's session lives.
    AllowSession,
    /// This tool of Crucible for good in the project of the thread.
    AllowAlways,
    Deny {
        #[serde(default)]
        reason: String,
    },
    /// One entry per question, with the chosen labels or the user's own words.
    Choices {
        choices: Vec<Vec<String>>,
    },
    /// Where the daemon has put the values that were asked for, by the names of the fields.
    Saved {
        files: std::collections::BTreeMap<String, String>,
    },
}

/// How a message reaches a thread that is already working.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Delivery {
    /// After the running turn.
    #[default]
    Queue,
    /// Into the running turn, if the provider can.
    Steer,
    /// After the running turn, in a new session that knows nothing of what was said before.
    Fresh,
}

/// What a client asks the daemon to change.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "command", rename_all = "snake_case")]
pub enum Command {
    AddProject {
        id: ProjectId,
        name: String,
        root: String,
    },
    TrustProject {
        project: ProjectId,
        trusted: bool,
    },
    RemoveProject {
        project: ProjectId,
    },
    RenameProject {
        project: ProjectId,
        name: String,
    },
    /// Without one it is recognised by what is in its folder, or by its name.
    SetIcon {
        project: ProjectId,
        #[serde(default)]
        icon: Option<ProjectIcon>,
    },
    PinProject {
        project: ProjectId,
        pinned: bool,
    },
    ArchiveProject {
        project: ProjectId,
        archived: bool,
    },
    KeepBuilds {
        project: ProjectId,
        keep: bool,
    },
    /// Replaces all of [`Project::tracked`].
    TrackFolders {
        project: ProjectId,
        folders: Vec<TrackedFolder>,
    },
    /// All of them, in their order.
    SetActions {
        project: ProjectId,
        actions: Vec<ProjectAction>,
    },
    /// The project goes by the actions for all projects again.
    ShareActions {
        project: ProjectId,
    },
    /// Lets exactly this run in new worktrees of the project.
    AgreeToSetup {
        project: ProjectId,
        setup: WorktreeSetup,
    },
    SetTerms {
        terms: Terms,
    },
    /// All of them at once.
    SetDefaults {
        defaults: Box<Defaults>,
    },
    /// All of it at once. Where worktrees were before is only for the daemon to say.
    SetTrees {
        trees: Box<Trees>,
    },
    /// All of it at once.
    SetRepos {
        repos: Box<Repos>,
    },
    CreateThread {
        id: ThreadId,
        #[serde(default)]
        project: Option<ProjectId>,
        account: String,
        /// May be empty without a project. The daemon then makes a folder for this thread.
        workdir: String,
        /// Gives the thread a worktree of its own on this branch. The daemon then chooses the folder.
        #[serde(default)]
        branch: Option<String>,
        /// Where that branch starts, one of [`Repository::branches`]. Without it, at what the project is on.
        #[serde(default)]
        base: Option<String>,
        /// Starts that branch, with all files, where another thread was. Instead of `base`.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        origin: Option<Origin>,
        /// Shares the worktree and the branch of this thread, which is in the same project. Instead of all of these.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        beside: Option<ThreadId>,
        /// Whether that branch starts at what the server has. Without it, as it is set for the project.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        remote: Option<bool>,
        #[serde(default)]
        model: Option<String>,
        #[serde(default)]
        effort: Option<String>,
        #[serde(default)]
        mode: Mode,
    },
    Send {
        thread: ThreadId,
        text: String,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        attachments: Vec<Attachment>,
        #[serde(default)]
        delivery: Delivery,
    },
    /// Sums up the conversation without a message from the user. Nothing may be running.
    Compact {
        thread: ThreadId,
        /// Nobody sent anything, see [`Idle::Expiring`].
        #[serde(default)]
        idle: bool,
    },
    /// Takes back everything from this turn on, until it is undone with `None` or something is sent.
    GoBack {
        thread: ThreadId,
        #[serde(default)]
        turn: Option<TurnId>,
    },
    /// Starts a thread with what was said in another one before a turn, or with all of it.
    Fork {
        id: ThreadId,
        thread: ThreadId,
        #[serde(default)]
        before: Option<TurnId>,
        /// Gets a worktree of its own on this new branch, with the files from before that turn.
        #[serde(default)]
        branch: Option<String>,
        /// Whether it is a side chat of the other one.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        side: bool,
    },
    /// Tells the thread this one branched off from what was said and done here since then.
    MergeBack {
        thread: ThreadId,
    },
    Unqueue {
        thread: ThreadId,
        turn: TurnId,
    },
    /// Another text for a message that waits. It keeps its place.
    ChangeQueued {
        thread: ThreadId,
        turn: TurnId,
        text: String,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        attachments: Vec<Attachment>,
    },
    /// Puts a message that waits before another one, or last.
    MoveQueued {
        thread: ThreadId,
        turn: TurnId,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        before: Option<TurnId>,
    },
    Answer {
        thread: ThreadId,
        request: RequestId,
        answer: Answer,
    },
    Stop {
        thread: ThreadId,
    },
    /// Ends one thing in the background. The turn goes on.
    StopBackground {
        thread: ThreadId,
        id: String,
    },
    Rename {
        thread: ThreadId,
        title: String,
    },
    /// Takes effect with the next turn.
    Configure {
        thread: ThreadId,
        model: Option<String>,
        effort: Option<String>,
        mode: Mode,
    },
    /// Has its work done on a machine from now on, or here again.
    WorkOn {
        thread: ThreadId,
        on: Option<WorkOn>,
    },
    /// Its agent asks to go on somewhere else, or that was decided.
    Onward {
        thread: ThreadId,
        #[serde(default)]
        to: Option<Onward>,
    },
    /// The same for what its model can be told besides, all at once.
    SetExtras {
        thread: ThreadId,
        extras: Extras,
    },
    Pin {
        thread: ThreadId,
        pinned: bool,
    },
    /// Starts or stops watching the pull request of its branch. What was said there before is not told.
    Watch {
        thread: ThreadId,
        on: bool,
    },
    /// Notes what the agent of a watched thread was told, and the remarks it knows up to.
    Told {
        thread: ThreadId,
        told: Vec<String>,
        since: Time,
    },
    /// Saved files of a kept turn do not expire.
    KeepFiles {
        thread: ThreadId,
        turn: TurnId,
        keep: bool,
    },
    Snooze {
        thread: ThreadId,
        until: Option<Time>,
    },
    /// Whether the thread goes on once the limit starts over that stopped this turn.
    Resume {
        thread: ThreadId,
        turn: TurnId,
        resumes: bool,
    },
    SetState {
        thread: ThreadId,
        state: ThreadState,
    },
    MarkRead {
        thread: ThreadId,
    },
    /// As a reminder to come back to it.
    MarkUnread {
        thread: ThreadId,
    },
    /// Links a pull request or an issue to the thread, or says how a linked one is now.
    Link {
        thread: ThreadId,
        project: ProjectId,
        item: LinkedItem,
    },
    Unlink {
        thread: ThreadId,
        link: LinkKey,
    },
    /// Whether it may settle on its own, as [`Terms::settle`] says.
    SettleAlone {
        thread: ThreadId,
        on: bool,
    },
    /// Its session ends, and the next message begins one that goes on from there. Refused while it works.
    Restart {
        thread: ThreadId,
    },
    /// With all that was said there, for good. Refused while it works.
    DeleteThread {
        thread: ThreadId,
    },
}

/// A change that happened. Records are sent whole, so applying an event twice is harmless; only `Append`
/// depends on what was there before.
#[expect(clippy::large_enum_variant, reason = "there are never many of them at once")]
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "event", content = "data", rename_all = "snake_case")]
pub enum Event {
    Project(Project),
    ProjectRemoved(ProjectId),
    Terms(Terms),
    Defaults(Box<Defaults>),
    Trees(Box<Trees>),
    Repos(Box<Repos>),
    Thread(Thread),
    ThreadRemoved(ThreadId),
    Turn(Turn),
    Item(Item),
    /// More text for a text, a thought or a tool's output.
    Append {
        thread: ThreadId,
        item: ItemId,
        text: String,
    },
    /// The agent never read this message. It waits in the queue again.
    Unsaid {
        thread: ThreadId,
        item: ItemId,
    },
    /// This turn and all after it no longer belong to the conversation.
    Cut {
        thread: ThreadId,
        turn: TurnId,
    },
    RequestOpened(Request),
    RequestClosed {
        thread: ThreadId,
        request: RequestId,
    },
}

/// Everything a client needs for its overview. Conversations are loaded one by one.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Overview {
    pub projects: Vec<Project>,
    pub threads: Vec<Thread>,
    /// The latest turn of each thread.
    pub turns: Vec<Turn>,
    pub requests: Vec<Request>,
    #[serde(default)]
    pub terms: Terms,
    #[serde(default)]
    pub defaults: Box<Defaults>,
    #[serde(default)]
    pub trees: Box<Trees>,
    #[serde(default)]
    pub repos: Box<Repos>,
}

/// One conversation as of event `seq`.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Conversation {
    pub seq: u64,
    pub turns: Vec<Turn>,
    pub items: Vec<Item>,
    /// Of these tools only the end of what they gave back is here, and all of it is so many bytes long. Only for those
    /// who asked for a [`short`](crate::Call::Conversation::short) one. [`Call::Output`](crate::Call::Output) has the rest.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub left_out: BTreeMap<ItemId, u64>,
    /// There is more before the first of these items, and this is the place to ask for it with. Only for those who
    /// asked for [`parts`](crate::Call::Conversation::parts). A part that is not the end has no turns.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub earlier: Option<u64>,
}

/// A provider account as the user can choose it.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Account {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub version: Option<String>,
    /// Which agent it belongs to. Several accounts may share one.
    #[serde(default)]
    pub provider: String,
    /// Crucible keeps its login in a folder of its own, and the user can remove it.
    #[serde(default)]
    pub own: bool,
    /// Can be signed in from here, and there can be more of its kind.
    #[serde(default)]
    pub signs_in: bool,
    /// Its program keeps one login only, so there can be no other of its kind after all.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub only: bool,
    /// Set if Crucible was not checked with the installed version.
    #[serde(default)]
    pub unchecked: Option<Unchecked>,
    /// The agent's program is not installed.
    #[serde(default)]
    pub missing: bool,
    /// Why this account cannot be used right now.
    #[serde(default)]
    pub problem: Option<String>,
    /// The problem is only that nobody is signed in.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub signed_out: bool,
    /// Stands for whoever is signed in, only to tell whether two accounts are the same. It never leaves the daemon.
    #[serde(skip)]
    pub who: Option<u64>,
    /// Whose login it is, where the agent's program says so. For the user alone: agents never hear of it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub email: Option<String>,
    /// It can be signed out from here.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub signs_out: bool,
    /// What the login or its subscription is called, where the agent's program says so.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub plan: Option<String>,
    /// The host it asks instead of the maker's own. What is said about the login does not count for it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub endpoint: Option<String>,
    /// How the user set it up. `None` from a daemon that cannot do that.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub setup: Option<Box<AccountSetup>>,
    /// The account with the same login that comes before this one, which is then of no use.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub same_as: Option<String>,
    #[serde(default)]
    pub capabilities: Capabilities,
    #[serde(default)]
    pub models: Vec<Model>,
    /// The limits of the subscription as the agent's program said them outside a turn, such as when it was looked
    /// at. Empty where it was not asked or has none.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub limits: Vec<Limit>,
    /// When [`Account::limits`] were said.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub limits_at: Option<Time>,
    /// What can start the limits over before their time, where the agent's program says so.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub resets: Option<ResetCredits>,
}

/// Credits of a subscription, each of which starts its limits over once.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResetCredits {
    pub left: u32,
    /// When the first of them is lost.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expires: Option<Time>,
}

/// What came of using one of the [`ResetCredits`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LimitReset {
    Done,
    /// It was used, but the new limits could not be read yet.
    Unconfirmed,
    /// The limits are whole as they are.
    Nothing,
    NoCredit,
    /// This credit was used before.
    Again,
    #[serde(other)]
    Unknown,
}

impl Account {
    /// One of the agents that are named even where they are not installed.
    pub fn common(&self) -> bool {
        ["claude", "codex", "opencode"].contains(&self.provider.as_str())
    }

    /// The user does not want to use it.
    pub fn off(&self) -> bool {
        self.setup.as_ref().is_some_and(|it| it.off)
    }

    /// The same for what is done in `project`, which may say something else.
    pub fn off_in(&self, project: Option<ProjectId>) -> bool {
        self.setup.as_ref().is_some_and(|it| it.off_in(project))
    }

    /// It is off, and no project wants it nevertheless.
    pub fn unused(&self) -> bool {
        self.setup.as_ref().is_some_and(|it| it.unused())
    }

    /// The account as it is in `project`.
    pub fn within(mut self, project: Option<ProjectId>) -> Self {
        if let Some(setup) = &mut self.setup {
            setup.off = setup.off_in(project);
        }
        self
    }

    /// Whether it belongs where agents are chosen for `project`. The settings show all of them.
    pub fn expected(&self, project: Option<ProjectId>) -> bool {
        (self.common() || !self.missing) && !self.off_in(project)
    }
}

/// The name of a model in the prices of its maker. Claude Code calls the same one `opus`, `claude-opus-5-5[1m]` and
/// `claude-opus-5-5-20261001`.
pub fn priced_name<'a>(account: Option<&Account>, model: &'a str) -> Cow<'a, str> {
    let base = model.split('[').next().unwrap_or(model);
    if let Some((name, date)) = base.rsplit_once('-')
        && base.starts_with("claude-")
        && date.len() == 8
        && date.bytes().all(|it| it.is_ascii_digit())
    {
        return name.into();
    }
    if base.starts_with("claude-") || account.is_none_or(|it| it.provider != "claude") {
        return base.into();
    }
    // The list of the agent says which one a short name stands for, such as "Opus 5.5".
    let version = |name: &str| {
        let (family, version) = name.split_once(' ')?;
        let version = version.split(' ').next()?;
        let numbers = version.split('.').all(|it| !it.is_empty() && it.bytes().all(|it| it.is_ascii_digit()));
        numbers.then(|| format!("claude-{}-{}", family.to_lowercase(), version.replace('.', "-")))
    };
    let known = account.and_then(|it| it.models.iter().find(|it| it.id == model || it.id == base));
    known.and_then(|it| version(&it.name)).map_or(base.into(), Cow::Owned)
}

/// How the user wants an account to be, and its program to be started. What is empty is as usual.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct AccountSetup {
    /// Nothing starts with it, and nobody looks after its program.
    pub off: bool,
    /// The projects where that is different, and whether it is on there.
    pub projects: BTreeMap<ProjectId, bool>,
    /// The program: a path, or a name that is looked for.
    pub program: String,
    /// The folder with its settings and conversations. Only for the login that the program has by itself.
    pub home: String,
    /// A folder that keeps its login apart, while all else is shared with the one in `home`. Only for Codex.
    pub shadow: String,
    /// More arguments for its sessions, as they are written in a terminal.
    pub arguments: String,
    pub variables: Vec<Variable>,
    /// What tells it from the others, such as `#2563eb`.
    pub color: String,
    /// Models that the agent does not name itself.
    pub models: Vec<Model>,
    /// Those that are not offered.
    pub hidden: Vec<String>,
    pub starred: Vec<String>,
    /// The models as they are listed. Others come after these.
    pub order: Vec<String>,
    /// It sums up a conversation once that takes this many tokens, or empty for when it does so by itself.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub window: String,
    /// When its conversations are summed up that nothing happened in for a while, if not as set for all.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub idle: Option<Idle>,
}

impl AccountSetup {
    /// Whether [`AccountSetup::window`] is something Claude Code takes.
    pub fn window_fits(&self) -> bool {
        let digits = self.window.bytes().all(|it| it.is_ascii_digit());
        self.window.is_empty()
            || digits && self.window.parse().is_ok_and(|it: u32| (100_000..=1_000_000).contains(&it))
    }

    pub fn off_in(&self, project: Option<ProjectId>) -> bool {
        project.and_then(|it| self.projects.get(&it)).map_or(self.off, |on| !on)
    }

    pub fn unused(&self) -> bool {
        self.off && !self.projects.values().any(|on| *on)
    }

    /// Without where it is on, and without what is chosen about its models.
    pub fn plain(&self) -> Self {
        let none = Self::default();
        Self {
            models: none.models,
            hidden: none.hidden,
            starred: none.starred,
            order: none.order,
            projects: none.projects,
            ..self.clone()
        }
    }
}

/// One that a program finds in its environment.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Variable {
    pub name: String,
    /// Empty for a secret that the daemon told of. Told back like that, it stays what it was.
    #[serde(default)]
    pub value: String,
    #[serde(default)]
    pub secret: bool,
    /// Where it is read from. It has no value of its own then.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from: Option<crate::SecretReference>,
}

/// How the daemon looks after the programs of the agents by itself, while a window is open.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Upkeep {
    /// Looks at them again after this many seconds, or never with 0.
    pub every: u32,
    /// Asks their makers for newer versions.
    pub updates: bool,
    /// Installs those too, while no agent works. This one goes on without a window.
    pub installs: bool,
}

impl Default for Upkeep {
    fn default() -> Self {
        Self { every: 300, updates: true, installs: false }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Unchecked {
    /// The version it was checked with.
    pub checked: String,
    /// The installed one is newer than that.
    pub newer: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Capabilities {
    /// Takes messages into a running turn.
    #[serde(default)]
    pub steer: bool,
    /// Says when it has read one of them.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub reads: bool,
    /// Continues a session after its process ended.
    #[serde(default)]
    pub resume: bool,
    /// Goes on from an earlier place in a session.
    #[serde(default)]
    pub fork: bool,
    #[serde(default)]
    pub modes: Vec<Mode>,
    #[serde(default)]
    pub efforts: Vec<String>,
    /// Can be asked for a short text apart from any thread, such as a title.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub writes: bool,
    /// Can look into a folder for that and is sure to change nothing.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub studies: bool,
    /// Names the sessions it keeps itself, so that threads can go on with them.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub lists: bool,
    /// Deletes one of them.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub forgets: bool,
}

/// A session that an agent keeps itself.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentSession {
    /// The agent's own name for it.
    pub session: String,
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub changed: Option<Time>,
    /// There is a thread for it already.
    #[serde(default)]
    pub here: bool,
}

/// Some of them, as many as the agent names at once.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentSessions {
    pub sessions: Vec<AgentSession>,
    /// Asks for the ones after these, if there are any.
    #[serde(default)]
    pub next: Option<String>,
}

/// The files of a thread from before one of its turns.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Origin {
    pub thread: ThreadId,
    pub turn: TurnId,
}

/// A state of a thread's files that the daemon kept.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kept", rename_all = "snake_case")]
pub enum Kept {
    /// Before this turn changed anything.
    Before { turn: TurnId },
    /// Before files were brought back to another state at this time.
    Restored { at: Time },
    /// The last commit. Only single files go back to it.
    Committed,
}

/// What changed in a folder.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Changes {
    /// As Git writes it.
    pub patch: String,
    /// There was more than is sent. The patch ends with a whole file.
    #[serde(default)]
    pub cut: bool,
    /// Folders with a repository of their own, which are neither in the patch nor brought back. Only told for
    /// the changes since a kept state.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub apart: Vec<String>,
}

/// A folder that Cargo made for its builds, or a package manager for what it installed. Without it, the next build
/// only takes longer.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BuildFolder {
    pub path: String,
    /// The project's folder or the worktree it is in.
    pub owner: String,
    /// `None` if the worktree is left over from a thread that is gone.
    #[serde(default)]
    pub project: Option<ProjectId>,
    /// Who works in `owner`.
    #[serde(default)]
    pub threads: Vec<ThreadId>,
    pub bytes: u64,
    /// When something in it was last written.
    #[serde(default)]
    pub used: Option<Time>,
    /// Somebody may have worked on the packages in it, which nobody could install again like that.
    #[serde(default)]
    pub changed: bool,
    /// Why it cannot be deleted right now.
    #[serde(default)]
    pub kept: Option<Failure>,
    /// What in it can go without the rest, if that is more than one. The largest first.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub parts: Vec<BuildPart>,
}

/// The folder of a profile in a build folder of Cargo, or a whole build folder that somebody put in there.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BuildPart {
    pub path: String,
    /// Whose commands built into it, as far as they tell. The latest first.
    #[serde(default)]
    pub threads: Vec<ThreadId>,
    pub bytes: u64,
    /// When something in it was last written.
    #[serde(default)]
    pub used: Option<Time>,
    /// Why it cannot be deleted right now.
    #[serde(default)]
    pub kept: Option<Failure>,
}

/// Lines in a row that differ, as a patch shows them.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Section {
    /// The number of its first line before and after the change. Without any there, of the line that follows.
    pub old: u32,
    pub new: u32,
    pub removed: Vec<String>,
    pub added: Vec<String>,
}

/// Why the daemon does not use its database. It takes no work then.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Broken {
    pub cause: BrokenBy,
    /// In English, for whoever looks into it.
    pub detail: String,
    /// When the copies were made that can take its place, the latest first.
    #[serde(default)]
    pub backups: Vec<Time>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BrokenBy {
    Damage,
    /// A newer version wrote it. Nothing is wrong with it.
    NewerVersion,
}

/// A worktree that Crucible made.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Worktree {
    pub path: String,
    #[serde(default)]
    pub project: Option<ProjectId>,
    /// Who works in it. Nobody if it is left over from threads that are gone.
    #[serde(default)]
    pub threads: Vec<ThreadId>,
    /// With its build folders. What Git keeps in the project itself is not in it.
    pub bytes: u64,
    /// When something in it was last written.
    #[serde(default)]
    pub used: Option<Time>,
}

/// What Crucible itself takes, apart from the worktrees.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct OwnData {
    pub database: u64,
    /// Copies of the database.
    pub backups: u64,
    pub attachments: u64,
    /// The folders of threads without a project.
    pub folders: u64,
    pub logs: u64,
}

/// What build folders and worktrees took at some time.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Measured {
    /// `None` if nothing was measured since the daemon started.
    #[serde(default)]
    pub at: Option<Time>,
    /// The largest first.
    pub folders: Vec<BuildFolder>,
    /// The largest first.
    #[serde(default)]
    pub worktrees: Vec<Worktree>,
    #[serde(default)]
    pub own: OwnData,
    /// How many bytes were free where the projects and worktrees are. With several drives, on the fullest.
    #[serde(default)]
    pub free: Option<u64>,
    /// What Crucible did on its own since the daemon started, the latest first.
    #[serde(default)]
    pub tidied: Vec<Tidied>,
    /// When it last looked for what nobody needs, and what came of it.
    #[serde(default)]
    pub cleared: Option<Box<Cleared>>,
    /// The states of the files that were saved for going back.
    #[serde(default)]
    pub states: SavedStates,
}

/// How many states of the files are kept in all repositories.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SavedStates {
    pub count: usize,
    pub oldest: Option<Time>,
    /// Those that never expire, since the user wants to keep them.
    #[serde(default)]
    pub kept: usize,
    /// About how much would be free without them, where Git can tell.
    #[serde(default)]
    pub bytes: u64,
}

/// What came of looking for folders that nobody needs any more.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Cleared {
    pub at: Time,
    pub removed: usize,
    pub kept: usize,
    /// How much became free.
    pub bytes: u64,
}

/// A folder that nobody needed any more.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Tidied {
    pub at: Time,
    pub path: String,
    /// How much became free.
    #[serde(default)]
    pub bytes: u64,
    /// Why it is still there.
    #[serde(default)]
    pub kept: Option<Failure>,
}

/// Which of a thread's changes are meant.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Span {
    #[default]
    All,
    /// From the start of a turn to its end, or until now if it is still running.
    Turn {
        turn: TurnId,
    },
    /// Since the last commit.
    Uncommitted,
    Commit {
        id: String,
    },
}

/// What a thread's changes are compared to, and what of them can be looked at by itself.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Compared {
    /// The branch that is checked out.
    #[serde(default)]
    pub head: Option<String>,
    /// The branch it is compared to. `None` if the changes are those since the last commit.
    #[serde(default)]
    pub base: Option<String>,
    /// What the first has beyond the second, the newest first.
    #[serde(default)]
    pub commits: Vec<Logged>,
    /// There are older ones that are not told.
    #[serde(default)]
    pub more: bool,
    /// The turns whose changes were kept, in no order.
    #[serde(default)]
    pub turns: Vec<TurnId>,
}

/// What has not left a folder yet.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Outgoing {
    #[serde(default)]
    pub branch: Option<String>,
    /// Files differ from the last commit, new ones included.
    #[serde(default)]
    pub uncommitted: bool,
    /// Commits that are not on the server as far as it is known here, the newest first.
    #[serde(default)]
    pub commits: Vec<Commit>,
    /// Where they would go. `None` without a branch or a server.
    #[serde(default)]
    pub remote: Option<String>,
    /// The branch on the server that this one follows, such as `origin/main`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub upstream: Option<String>,
    /// How many commits that one has beyond this, as far as it is known here.
    #[serde(default)]
    pub behind: usize,
    /// The branch on the server that this one is meant for. `None` if it is that branch itself.
    #[serde(default)]
    pub onto: Option<String>,
    /// Commits that `onto` does not have, on the server or not, the newest first.
    #[serde(default)]
    pub beyond: Vec<Commit>,
    /// Files that a commit would take and that servers warn about or refuse, the largest first.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub large: Vec<LargeFile>,
    /// The same in commits that are not on the server yet.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub pushed_large: Vec<LargeFile>,
    /// What the forge guards the branch with, as far as it says. `None` when it does not, or nothing is known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub guarded: Option<Guard>,
    /// The project is on GitHub.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub github: bool,
    /// The repository has no commit at all yet.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub fresh: bool,
}

/// What a commit or a push of a thread is at. All of it is empty while Git itself works.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Underway {
    /// The message is being written.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub writing: bool,
    /// The user's hook that runs, such as `pre-commit`, and since when.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hook: Option<(String, Time)>,
    /// The line said last.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub said: Option<String>,
}

/// A file that differs from the last commit.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Touched {
    /// From the top of the repository.
    pub path: String,
    /// The lines that came and went. `None` if it is no text.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lines: Option<(u32, u32)>,
}

/// What somebody did on GitHub, day by day.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct GithubYear {
    pub login: String,
    /// Of the whole year, as GitHub counts it.
    pub total: u64,
    /// The first day, such as `2025-12-21`. The others follow without a gap.
    pub first: String,
    /// How much it was on each day.
    pub days: Vec<u64>,
}

/// A server that a repository can be put on.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ForgeHost {
    pub kind: HostKind,
    /// Such as `github.com`. Empty if nothing is known about it.
    #[serde(default)]
    pub name: String,
    /// Who is signed in there, which may be empty. `None` if nobody is.
    #[serde(default)]
    pub account: Option<String>,
}

/// How a repository is put on a server that it is not on yet.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Publish {
    pub host: ForgeHost,
    /// With its owner, such as `team/app`.
    pub repository: String,
    /// Only those who are invited see it.
    pub private: bool,
    /// What the server is called in the repository.
    pub remote: String,
    /// Git goes there with a key instead of a password.
    #[serde(default)]
    pub ssh: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Published {
    /// With its owner.
    pub name: String,
    /// Its address in a browser.
    #[serde(default)]
    pub page: String,
    pub remote: String,
    pub branch: String,
    /// Why the branch is not there yet, although the repository is.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub problem: Option<crate::Failure>,
}

/// A branch on the forge that does not take every push.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Guard {
    /// Changes come in only through a pull request, so a push is refused.
    pub pulls_only: bool,
}

/// A commit in the history of a project.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Logged {
    pub id: String,
    pub title: String,
    #[serde(default)]
    pub author: String,
    pub at: Time,
    /// The branches and tags that point at it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub refs: Vec<String>,
    /// Which of these are tags. A daemon that is older does not say so.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tags: Vec<String>,
    /// The commits it follows on, the first one first.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub parents: Vec<String>,
}

/// A branch, and how it stands to the usual one. What lies too far back to be counted is left out.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Branched {
    /// As it is known here, such as `main`, or `origin/main` for one of a server.
    pub name: String,
    /// Its last commit, and when that was made.
    pub tip: String,
    #[serde(default)]
    pub at: Time,
    /// It is one of a server, and none here is at the same commit.
    #[serde(default)]
    pub server: bool,
    /// It is checked out in the project's folder.
    #[serde(default)]
    pub here: bool,
    /// It is the one that the others are compared to. It comes first.
    #[serde(default)]
    pub usual: bool,
    /// The newest commit that the usual one has too.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base: Option<String>,
    /// How many commits it has that the usual one lacks, and the other way round.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ahead: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub behind: Option<usize>,
    /// The lines that its changes since `base` add and remove, if they were asked for.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub added: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub removed: Option<usize>,
}

/// Lines in a row of a file that one commit last changed.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Blamed {
    pub commit: String,
    pub title: String,
    #[serde(default)]
    pub author: String,
    pub at: Time,
    /// The number of its first line, from 1.
    pub first: usize,
    pub lines: Vec<String>,
}

/// A step of a project's branch that can be undone.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Step {
    /// The commit the branch goes back to when it is undone.
    pub before: String,
    /// What Git says it was, such as `commit: Fix the logger`.
    pub what: String,
    pub at: Time,
}

/// A file that GitHub warns about from 50 MiB on and refuses from 100 MiB on.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LargeFile {
    pub path: String,
    pub bytes: u64,
}

impl LargeFile {
    pub const WARNED: u64 = 50 * 1024 * 1024;
    pub const REFUSED: u64 = 100 * 1024 * 1024;

    pub fn refused(&self) -> bool {
        self.bytes >= Self::REFUSED
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Commit {
    pub id: String,
    pub title: String,
    /// Names an agent as its author or co-author, so it is not pushed like this.
    #[serde(default)]
    pub credits_agent: bool,
}

/// How the branch a project's folder has checked out stands to its branch on the server.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Tracking {
    pub branch: String,
    /// Such as `origin/main`. `None` while the branch is not on a server.
    #[serde(default)]
    pub upstream: Option<String>,
    /// Commits here that the server does not have.
    #[serde(default)]
    pub ahead: usize,
    /// Commits on the server that are not here.
    #[serde(default)]
    pub behind: usize,
}

/// A notification of the forge for the user, about something in any repository.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Notice {
    /// The forge's own, to act on it.
    pub id: String,
    #[serde(default)]
    pub unread: bool,
    #[serde(default)]
    pub why: NoticeWhy,
    #[serde(default)]
    pub kind: NoticeKind,
    pub title: String,
    /// Such as `owner/name`.
    #[serde(default)]
    pub repository: String,
    /// The project here that is a copy of that repository, if there is one.
    #[serde(default)]
    pub project: Option<ProjectId>,
    /// Of the issue or pull request it is about.
    #[serde(default)]
    pub number: Option<u64>,
    #[serde(default)]
    pub updated: Option<Time>,
    /// Where it can be seen on the web.
    #[serde(default)]
    pub url: String,
}

/// Why the user hears of it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NoticeWhy {
    ReviewRequested,
    Mention,
    Assigned,
    Author,
    Comment,
    StateChange,
    Checks,
    #[default]
    #[serde(other)]
    Watching,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NoticeKind {
    Issue,
    PullRequest,
    Release,
    Discussion,
    Commit,
    #[default]
    #[serde(other)]
    Other,
}

/// Something to do with a notification.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NoticeAct {
    Read,
    /// Gone from the inbox until something new happens there.
    Done,
    /// No more about it.
    Unsubscribe,
}

/// An issue of a project, as its forge lists it.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Issue {
    pub number: u64,
    pub title: String,
    #[serde(default)]
    pub closed: bool,
    /// Closed without being done.
    #[serde(default)]
    pub not_planned: bool,
    /// Closed because there is another one about the same.
    #[serde(default)]
    pub duplicate: bool,
    #[serde(default)]
    pub author: String,
    #[serde(default)]
    pub labels: Vec<String>,
    /// The same labels with their colours, where the forge has some.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tags: Vec<Label>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub assignees: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub created: Option<Time>,
    /// When it was closed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ended: Option<Time>,
    #[serde(default)]
    pub comments: u32,
    #[serde(default)]
    pub updated: Option<Time>,
    #[serde(default)]
    pub url: String,
    /// Pinned to the top of the repository's issues.
    #[serde(default)]
    pub pinned: bool,
}

impl Issue {
    /// `#12`.
    pub fn called(&self) -> String {
        format!("#{}", self.number)
    }
}

/// What an issue says, and what was said about it, the oldest first.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct IssueDetail {
    /// The issue itself, for one that is not in the list at hand.
    #[serde(default)]
    pub issue: Option<Box<Issue>>,
    #[serde(default)]
    pub body: String,
    #[serde(default)]
    pub remarks: Vec<Remark>,
    /// Its type, where the repository has types for issues, such as `Bug`.
    #[serde(default)]
    pub kind: Option<String>,
    /// The issue it is a part of.
    #[serde(default)]
    pub parent: Option<IssueLink>,
    /// The issues it is made of.
    #[serde(default)]
    pub parts: Vec<IssueLink>,
    /// What must be done before it.
    #[serde(default)]
    pub blocked_by: Vec<IssueLink>,
    /// What waits for it.
    #[serde(default)]
    pub blocking: Vec<IssueLink>,
    /// What there is to know about its description apart from what it says, such as its reactions.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub about: Option<Box<Remark>>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub pulls: Vec<IssuePull>,
    /// The oldest first.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub events: Vec<IssueEvent>,
    #[serde(default)]
    pub can: IssueCan,
}

/// Another issue one is linked with, maybe in another repository.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct IssueLink {
    pub number: u64,
    pub title: String,
    #[serde(default)]
    pub closed: bool,
    /// Such as `owner/name`, or nothing for one in the same place.
    #[serde(default)]
    pub repository: String,
    /// Its page, where it is not the usual one of GitHub.
    #[serde(default)]
    pub url: String,
}

impl IssueLink {
    /// `#12` or `owner/name#12`.
    pub fn called(&self) -> String {
        format!("{}#{}", self.repository, self.number)
    }
}

/// A template for new issues, from the repository's `.github/ISSUE_TEMPLATE`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct IssueTemplate {
    pub name: String,
    #[serde(default)]
    pub about: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub body: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub labels: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub assignees: Vec<String>,
}

/// Something to do with an issue.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "act", rename_all = "snake_case")]
pub enum IssueAct {
    Comment {
        body: String,
    },
    /// Done, or with `not_planned` not to be done.
    Close {
        #[serde(default)]
        not_planned: bool,
        /// There is another one about the same.
        #[serde(default)]
        duplicate: bool,
    },
    Reopen,
    Rename {
        title: String,
    },
    Describe {
        body: String,
    },
    /// Answers a remark or the description without words.
    React {
        remark: String,
        kind: ReactionKind,
        on: bool,
    },
    /// Gives it a label or somebody to work on it, or takes that away.
    Give {
        change: PullEdit,
    },
}

/// A release of a project, as its forge lists it.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Release {
    pub tag: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub draft: bool,
    #[serde(default)]
    pub prerelease: bool,
    /// The one the forge shows as the newest.
    #[serde(default)]
    pub latest: bool,
    /// When it was published, or made while it is a draft.
    #[serde(default)]
    pub at: Option<Time>,
}

/// What a release says, beyond what a list shows.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReleaseDetail {
    #[serde(default)]
    pub body: String,
    #[serde(default)]
    pub url: String,
    #[serde(default)]
    pub author: String,
    /// The branch or commit its tag is made from, if the tag does not exist yet.
    #[serde(default)]
    pub target: String,
}

/// A release as it should be. A tag that does not exist yet is made from `target`, or from the usual branch.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReleaseDraft {
    pub tag: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub body: String,
    #[serde(default)]
    pub draft: bool,
    #[serde(default)]
    pub prerelease: bool,
    #[serde(default)]
    pub target: String,
}

/// A label of a pull request.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Label {
    pub name: String,
    /// The colour it has on the forge, as `0xRRGGBB`.
    #[serde(default)]
    pub color: Option<u32>,
    #[serde(default)]
    pub about: String,
}

/// The pull request of a branch, as its forge tells it.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Pull {
    pub number: u64,
    pub title: String,
    pub url: String,
    pub state: PullState,
    #[serde(default)]
    pub checks: Checks,
    /// When it was merged or closed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ended: Option<Time>,
    /// The branch it goes into.
    #[serde(default)]
    pub base: String,
    /// Its last commit. A merge names it, so that nothing is merged that nobody saw.
    #[serde(default)]
    pub head: String,
    /// It cannot be merged before somebody resolves them.
    #[serde(default)]
    pub conflicts: bool,
    /// The branch it comes from.
    #[serde(default)]
    pub branch: String,
    #[serde(default)]
    pub author: String,
    #[serde(default)]
    pub updated: Time,
    #[serde(default)]
    pub added: u64,
    #[serde(default)]
    pub removed: u64,
    /// What the reviews come to, if the forge asks for any.
    #[serde(default)]
    pub review: Option<Reviewed>,
    #[serde(default)]
    pub created: Time,
    #[serde(default)]
    pub labels: Vec<Label>,
    /// Whoever is signed in to the forge opened it. Only lists say so, and what follows.
    #[serde(default)]
    pub mine: bool,
    /// Their review is asked for, or that of a team of theirs.
    #[serde(default)]
    pub asked: bool,
    /// Only some see its repository.
    #[serde(default)]
    pub private: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Reviewed {
    Approved,
    /// Somebody wants changes first.
    Refused,
    /// Nobody has decided yet, but somebody must.
    Needed,
}

/// A run of a workflow of GitHub Actions.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Run {
    pub id: u64,
    /// The name of the workflow.
    pub workflow: String,
    /// What GitHub shows for it, mostly the title of the commit or pull request.
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub branch: String,
    /// What started it, such as `push` or `pull_request`.
    #[serde(default)]
    pub event: String,
    pub state: RunState,
    #[serde(default)]
    pub at: Option<Time>,
    #[serde(default)]
    pub url: String,
}

/// How a run, a job or a step of one stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum RunState {
    Failed,
    Running,
    /// Queued, or waiting for somebody to let it go on.
    Waiting,
    Passed,
    Cancelled,
    /// Not run, because it was not needed.
    Skipped,
}

/// The jobs of a run, in the order of the workflow.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RunDetail {
    #[serde(default)]
    pub jobs: Vec<Job>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Job {
    pub name: String,
    pub state: RunState,
    /// Its address, which leads to its log.
    #[serde(default)]
    pub url: String,
    #[serde(default)]
    pub steps: Vec<(String, RunState)>,
}

/// What the user does with a run.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum RunAct {
    /// Starts again the jobs that failed, and those that need them.
    RerunFailed,
    Rerun,
    Cancel,
}

/// What a pull request says beyond its line in a list.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PullDetail {
    /// The pull request itself, for one that is not in a list at hand.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pull: Option<Box<Pull>>,
    #[serde(default)]
    pub body: String,
    /// Those that failed first.
    #[serde(default)]
    pub checks: Vec<Check>,
    /// Comments and reviews, the oldest first.
    #[serde(default)]
    pub remarks: Vec<Remark>,
    /// The talks on lines of the changes, in the order of the files.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub discussions: Vec<Discussion>,
    /// The files that the user marked as viewed. `None` if the forge does not keep that.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub viewed: Option<Vec<String>>,
    /// Who is asked for a review and has not given one yet.
    #[serde(default)]
    pub reviewers: Vec<String>,
    #[serde(default)]
    pub assignees: Vec<String>,
    #[serde(default)]
    pub labels: Vec<String>,
    #[serde(default)]
    pub milestone: Option<String>,
    /// What stands between it and its merge, once the forge says.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub merge: Option<Box<MergeBox>>,
    /// How many files it changes, or none if the forge does not say.
    #[serde(default)]
    pub files: u64,
    /// The oldest first.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub commits: Vec<PullCommit>,
    #[serde(default)]
    pub can: PullCan,
    /// The user's name there, where it is known which review is theirs.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub me: String,
}

/// A commit of a pull request.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PullCommit {
    pub id: String,
    pub title: String,
    #[serde(default)]
    pub author: String,
    #[serde(default)]
    pub at: Time,
    #[serde(default)]
    pub added: u64,
    #[serde(default)]
    pub removed: u64,
}

/// What the user may do with a pull request beside merging it. A daemon that does not know says no to all of it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct PullCan {
    pub comment: bool,
    /// Give it another title or description.
    pub edit: bool,
    pub close: bool,
    pub reopen: bool,
    /// Make a draft of it.
    pub draft: bool,
    /// Let the job of a check run again.
    pub rerun: bool,
    /// Delete its branch, which still is there.
    pub delete_branch: bool,
    /// See what one of its commits changes.
    pub commits: bool,
    /// A pull request that takes its changes back.
    #[serde(default)]
    pub revert: bool,
    /// Runs of its checks wait until somebody of the repository allows them.
    #[serde(default)]
    pub allow_runs: bool,
    /// An approval of theirs is seen, but it does not count.
    #[serde(default)]
    pub only_advises: bool,
    /// See what was put beside it, such as reports of its checks.
    #[serde(default)]
    pub artifacts: bool,
    /// Whether those of the repository may push to its branch, where the user may say so.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub maintainers: Option<bool>,
}

/// Something that was put beside a pull request, such as a report about its newest commit.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PullArtifact {
    pub number: u64,
    pub name: String,
    /// Who changed it last.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub author: String,
    /// The commit that it is about.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub commit: String,
    /// `None` if it is too long, or of a kind that is only read on the server.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub body: Option<ArtifactBody>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ArtifactBody {
    Markdown(String),
    Html(String),
}

/// One page of them.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PullArtifacts {
    #[serde(default)]
    pub all: Vec<PullArtifact>,
    /// There is another page after it.
    #[serde(default)]
    pub more: bool,
}

/// What is done with a pull request from its page, apart from merging it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum PullAct {
    Comment {
        body: String,
    },
    /// Closes it without a merge, and says something before if there is something to say.
    Close {
        #[serde(default)]
        body: String,
    },
    Reopen {
        #[serde(default)]
        body: String,
    },
    Ready,
    Draft,
    Rename {
        title: String,
    },
    Describe {
        body: String,
    },
    /// Changes what a remark says.
    Reword {
        remark: String,
        body: String,
    },
    React {
        remark: String,
        kind: ReactionKind,
        on: bool,
    },
    /// Runs the job at the address of a check again.
    Rerun {
        url: String,
    },
    DeleteBranch,
    /// Opens another one that takes its changes back.
    Revert,
    /// Lets the runs of its checks begin that wait for somebody of the repository.
    AllowRuns,
    /// Marks a file of its changes as viewed, or as not viewed.
    Seen {
        path: String,
        seen: bool,
    },
    /// Says whether those of the repository may push to its branch.
    Maintainers {
        may: bool,
    },
}

/// What people can answer without words.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum ReactionKind {
    ThumbsUp,
    ThumbsDown,
    Laugh,
    Hooray,
    Confused,
    Heart,
    Rocket,
    Eyes,
}

impl ReactionKind {
    pub const ALL: [Self; 8] = [
        Self::ThumbsUp,
        Self::ThumbsDown,
        Self::Laugh,
        Self::Hooray,
        Self::Confused,
        Self::Heart,
        Self::Rocket,
        Self::Eyes,
    ];
}

/// How many answered a remark in this way.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Reaction {
    pub kind: ReactionKind,
    pub count: u32,
    /// The user is one of them.
    #[serde(default)]
    pub mine: bool,
}

/// What stands between a pull request and its merge, and how it can be merged.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct MergeBox {
    pub state: MergeState,
    /// The ways the repository allows, the user's usual one first.
    #[serde(default)]
    pub ways: Vec<Merging>,
    /// It is merged by itself once nothing stands in the way any more, in this way.
    #[serde(default)]
    pub auto: Option<Merging>,
    /// The user may let it be merged by itself.
    #[serde(default)]
    pub can_auto: bool,
    /// The user may bring its branch up to date with the base.
    #[serde(default)]
    pub can_update: bool,
    /// How many commits of the base its branch lacks, where the forge says so.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub behind: Option<u64>,
    /// It can be brought up to date by putting its commits onto the base, too.
    #[serde(default)]
    pub can_rebase: bool,
    /// It waits in the merge queue.
    #[serde(default)]
    pub queued: bool,
    /// When the merge queue last dropped it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dropped: Option<Dropped>,
    /// The forge deletes its branch by itself after the merge.
    #[serde(default)]
    pub deletes_branch: bool,
    /// Its branch is in another repository, so it is not deleted from here.
    #[serde(default)]
    pub foreign: bool,
}

/// A pull request left the merge queue without being merged.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Dropped {
    pub id: String,
    pub at: Time,
    /// In the words of the forge, or empty.
    #[serde(default)]
    pub why: String,
}

/// Whether a pull request can be merged now, or why not.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum MergeState {
    /// The forge is still working it out.
    #[default]
    Unknown,
    Clean,
    /// Checks failed or still run, but nothing requires them.
    Unstable,
    /// Required reviews or checks are missing.
    Blocked,
    /// Its branch is behind the base, which the base requires to be otherwise.
    Behind,
    Conflicts,
    Draft,
}

/// What is done about the merge of a pull request from its page.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum MergeAct {
    /// Merges it now, and deletes its branch afterwards if asked.
    Merge {
        how: Merging,
        delete: bool,
    },
    /// Lets it be merged by itself once nothing stands in the way.
    Auto(Merging),
    StopAuto,
    /// Merges the base into its branch.
    Update,
    /// Puts its commits onto the newest one of the base.
    UpdateByRebase,
}

/// What a pull request of a repository can be given.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PullOptions {
    /// Those who may be asked for a review or be assigned.
    #[serde(default)]
    pub people: Vec<String>,
    #[serde(default)]
    pub labels: Vec<String>,
    /// The open ones.
    #[serde(default)]
    pub milestones: Vec<String>,
    /// The same labels with their colours.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tags: Vec<Label>,
}

/// What the forge is searched for while the user writes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Suggest {
    /// Who can be mentioned.
    People,
    Labels,
    /// What a text refers to by its number after this sign, `#` or the `!` of GitLab.
    References(char),
}

/// What the forge found, the best first.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Suggested {
    pub people: Vec<Person>,
    pub labels: Vec<Label>,
    pub references: Vec<Reference>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Person {
    pub login: String,
    /// What they call themselves, if that is something else.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub name: String,
}

/// An issue or a pull request that a text can refer to.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Reference {
    pub number: u64,
    pub title: String,
    pub pull: bool,
    /// An issue is open or closed.
    pub state: PullState,
}

/// What of a pull request is changed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum PullFacet {
    Reviewers,
    Assignees,
    Labels,
    Milestone,
}

/// Gives a pull request a reviewer, an assignee, a label or a milestone, or with `on` false takes it away.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PullEdit {
    pub facet: PullFacet,
    pub name: String,
    pub on: bool,
}

/// A talk about lines of what a pull request changes: a remark and the answers to it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Discussion {
    /// How GitHub knows it, to answer it or settle it.
    pub id: String,
    pub path: String,
    /// The line in the changes, or where it was when they have moved on since.
    pub line: u32,
    /// The line was removed, so its number is that from before.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub removed: bool,
    /// Somebody said that nothing more is to be done about it.
    #[serde(default)]
    pub settled: bool,
    /// The lines changed after it was written.
    #[serde(default)]
    pub outdated: bool,
    /// The first and the answers to it, the oldest first.
    pub remarks: Vec<Remark>,
}

/// What the user does with a discussion on a pull request.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Discussing {
    Answer(String),
    Settle,
    Reopen,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Check {
    pub name: String,
    pub state: CheckState,
    #[serde(default)]
    pub url: Option<String>,
    /// How it stands, where that says more than the state.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub exact: Option<CheckEnd>,
}

/// How a check stands that neither just passed nor just failed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum CheckEnd {
    Skipped,
    Cancelled,
    Neutral,
    /// Somebody has to do something before it goes on.
    Waits,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum CheckState {
    Failed,
    Pending,
    Passed,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Remark {
    pub author: String,
    #[serde(default)]
    pub at: Time,
    #[serde(default)]
    pub body: String,
    #[serde(default)]
    pub review: Option<Reviewed>,
    /// The file and line it is about, for a remark on lines of the changes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub on: Option<(String, u32)>,
    /// How the forge knows it, to change it or to react to it.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    /// It came with a review.
    #[serde(default)]
    pub reviews: bool,
    /// It is a review that somebody set aside.
    #[serde(default)]
    pub dismissed: bool,
    /// A program wrote it.
    #[serde(default)]
    pub bot: bool,
    #[serde(default)]
    pub can_edit: bool,
    #[serde(default)]
    pub can_react: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub reactions: Vec<Reaction>,
}

/// What a review says of a pull request as a whole.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Verdict {
    #[default]
    Comment,
    Approve,
    RequestChanges,
}

/// A remark on lines of what a pull request changes.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LineRemark {
    pub path: String,
    /// The lines were removed, so their numbers are those from before.
    pub removed: bool,
    pub from: u32,
    pub to: u32,
    pub text: String,
}

/// How the commits of a pull request get into its base.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Merging {
    /// As a single one.
    #[default]
    Squash,
    Merge,
    Rebase,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum PullState {
    #[default]
    Open,
    Draft,
    Merged,
    Closed,
}

/// How the checks of a pull request's last commit went.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Checks {
    pub passed: u32,
    pub failed: u32,
    /// Waiting or under way.
    pub pending: u32,
}

/// A project that is being cloned.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Cloning {
    pub project: ProjectId,
    pub name: String,
    pub folder: String,
    /// How far it is.
    #[serde(default)]
    pub percent: u8,
}

/// A branch or tag of a project, which its files can be looked at as of.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Named {
    pub name: String,
    pub kind: NameKind,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NameKind {
    Branch,
    /// A branch as a server has it.
    Remote,
    Tag,
}

/// The Git repository a project is in.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Repository {
    /// `None` while no branch is checked out.
    #[serde(default)]
    pub branch: Option<String>,
    /// The branches here and those last seen on servers, such as `origin/main`. The ones with the latest
    /// commits come first, and old ones may be missing.
    #[serde(default)]
    pub branches: Vec<String>,
    /// The servers some of them were seen on, such as `origin`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub servers: Vec<String>,
    /// The branch that `origin` has as its usual one, such as `main`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub usual: Option<String>,
    /// Where its pages are, such as `github.com/owner/name`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub home: Option<String>,
    /// The folder of the project in it, with `/` between its parts. It is empty if the project is all of it, and
    /// `None` from a daemon that does not say it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub within: Option<String>,
    /// What another computer can clone it from, without any login that was in it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub address: Option<String>,
}

/// A file of a project that Git ignores, such as `.env`. What is in it is only read if the user wants a copy.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct IgnoredFile {
    /// Within the project, with `/`.
    pub path: String,
    pub bytes: u64,
}

impl IgnoredFile {
    /// Larger ones are not taken to another computer.
    pub const LARGEST: u64 = 1024 * 1024;
    /// So many are listed at most, and taken along.
    pub const MOST: usize = 200;
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Model {
    pub id: String,
    pub name: String,
    /// It cannot see images.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub blind: bool,
    /// How hard it can be told to think, where that differs from model to model. Empty means as the account says.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub efforts: Vec<String>,
    /// It thinks as hard as it always does, whatever the account says.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub steady: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub offers: Vec<Offer>,
    /// The user added it. The agent does not name it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub custom: bool,
}

impl Model {
    pub fn new(id: impl Into<String>, name: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            blind: false,
            efforts: Vec::new(),
            steady: false,
            offers: Vec::new(),
            custom: false,
        }
    }

    /// What it offers in this account.
    pub fn efforts_in<'a>(&'a self, account: &'a Account) -> &'a [String] {
        match (self.steady, self.efforts.is_empty()) {
            (true, _) => &[],
            (false, true) => &account.capabilities.efforts,
            (false, false) => &self.efforts,
        }
    }

    /// What of these it can be told.
    pub fn takes(&self, mut extras: Extras) -> Extras {
        extras.retain(|extra, chosen| {
            let offer = self.offers.iter().find(|it| it.extra == *extra);
            offer.is_some_and(|it| it.choices.iter().any(|it| it.id == *chosen))
        });
        extras
    }
}

/// What some models can be told besides how hard to think.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Extra {
    /// How fast it answers. Faster costs more.
    Speed,
    /// Whether it thinks before it answers.
    Thinking,
    /// How much it can keep in mind.
    Window,
    /// A kind this version does not know.
    #[serde(other)]
    Unknown,
}

/// What was chosen of that, by its id. What is missing is up to the agent.
pub type Extras = BTreeMap<Extra, String>;

/// One of these, with what can be chosen.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Offer {
    pub extra: Extra,
    pub choices: Vec<Pick>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Pick {
    pub id: String,
    /// As the agent calls it.
    pub name: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub detail: String,
}

/// What a model is good for. Templates and tasks name a class, not a model.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ModelClass {
    Strong,
    Medium,
    Cheap,
    Local,
}

impl ModelClass {
    pub const ALL: [Self; 4] = [Self::Strong, Self::Medium, Self::Cheap, Self::Local];
}

/// A model of an account in a class. The models of a class are tried in the order they are listed.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClassModel {
    pub account: String,
    pub model: String,
    pub class: ModelClass,
}

/// The user's own token for a server of GitHub, in place of the sign-in of its program.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct HostKey {
    /// Tells several apart. It was called a site once.
    #[serde(alias = "site")]
    pub host: String,
    /// Empty where it is read from somewhere else.
    #[serde(default)]
    pub token: String,
    /// Where the token is read from, so that it is not kept here.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub token_from: Option<crate::SecretReference>,
}

/// A server the daemon has a token for, which it keeps to itself.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SignedIn {
    pub host: String,
    /// What the server calls whoever the token belongs to. Empty if it does not say.
    #[serde(default)]
    pub name: String,
    /// Where the token is read from, if that is not kept here.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub token_from: Option<crate::SecretReference>,
}

/// An MCP server set up in Crucible, for the sessions of one project or, without one, of all.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct McpSetup {
    pub name: String,
    #[serde(default)]
    pub project: Option<ProjectId>,
    /// The program that serves it, empty for one over HTTP.
    #[serde(default)]
    pub command: String,
    #[serde(default)]
    pub args: Vec<String>,
    #[serde(default)]
    pub env: Vec<(String, String)>,
    /// Where it answers over HTTP, instead of a program.
    #[serde(default)]
    pub url: Option<String>,
    /// How one over HTTP knows who asks: sent as `Authorization: Bearer` with every request. The daemon keeps it as
    /// one of the headers.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub token: Option<String>,
    /// What goes along with every request to one over HTTP.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub headers: Vec<(String, String)>,
    /// The variables and headers whose values the daemon keeps to itself. A window gets them empty, and what it sends
    /// back empty stays as it is.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub secrets: Vec<String>,
    /// It is kept, but no agent gets it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub off: bool,
    /// Who Crucible is to the server that signs the user in, if it cannot introduce itself there.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub client: Option<McpClient>,
}

/// A client that the user registered by themselves.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct McpClient {
    pub id: String,
    /// Empty where a window gets it. What it sends back empty stays as it is while `kept` is set.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub secret: String,
    /// There is a secret.
    #[serde(default)]
    pub kept: bool,
    /// Who signs the user in, if it is not the server itself.
    #[serde(default)]
    pub issuer: String,
    /// Where tokens come from, if it is another server than the issuer.
    #[serde(default)]
    pub tokens: String,
}

/// How the user stands with an MCP server over HTTP.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum McpSign {
    In,
    Out,
    /// It asks for no sign-in, or has a token of its own.
    Fine,
    Unreachable,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct McpState {
    pub name: String,
    pub project: Option<ProjectId>,
    pub sign: McpSign,
}

impl McpSetup {
    /// All headers, with the one for the token.
    pub fn sent(&self) -> Vec<(String, String)> {
        let token = self.token.iter().map(|it| ("Authorization".to_owned(), format!("Bearer {it}")));
        self.headers.iter().cloned().chain(token).collect()
    }
}

/// An MCP server that agents load from their own settings. Its secrets are named, their values are empty.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct McpFound {
    pub setup: McpSetup,
    /// Whether it speaks in a way Crucible cannot give to the others.
    #[serde(default)]
    pub unsupported: bool,
    /// What else is set there that Crucible has no place for.
    #[serde(default)]
    pub dropped: Vec<String>,
    pub from: Vec<McpSource>,
}

/// An MCP server that does not work for an agent, as the last session of it said.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct McpTrouble {
    pub name: String,
    pub account: String,
    #[serde(default)]
    pub project: Option<ProjectId>,
    /// Where the agent said so.
    pub thread: ThreadId,
    /// Somebody has to sign in first. Otherwise it did not start.
    #[serde(default)]
    pub signs_in: bool,
    /// What went wrong, in the agent's words.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub problem: Option<String>,
    /// Whether the agent goes without it when it is told to.
    #[serde(default)]
    pub can_go: bool,
}

/// Where a server is named.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct McpSource {
    /// The provider whose agent it is.
    pub agent: String,
    pub file: String,
    /// The folder of the only project it is for there.
    #[serde(default)]
    pub project: Option<String>,
    /// Whether the agent itself does not use it.
    #[serde(default)]
    pub off: bool,
}

/// How a thread works as a team: it gives parts to workers and asks an advisor. Each template has its own
/// classes of model for the workers.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Team {
    /// Workers cheap or local.
    Frugal,
    /// Workers cheap, hard parts medium.
    Balanced,
    /// Workers medium, the advisor of another provider.
    Thorough,
}

impl Team {
    pub const ALL: [Self; 3] = [Self::Frugal, Self::Balanced, Self::Thorough];
}

/// A template of the user's own, made from one of the [`Team`]s with other classes of model.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TeamTemplate {
    pub name: String,
    /// `None` for every project.
    #[serde(default)]
    pub project: Option<ProjectId>,
    /// How the thread leads its team.
    pub base: Team,
    /// The class the workers get first for search, light, normal and hard tasks.
    pub workers: [ModelClass; 4],
    /// The advisor comes from another provider first.
    #[serde(default)]
    pub advisor_elsewhere: bool,
}
