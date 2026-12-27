//! Servers that the user looks after from one of their computers over SSH: whether they are on, what they use, and their
//! virtual machines. The daemon of that computer asks them, the window only shows it and passes orders on.

use std::collections::{BTreeMap, HashMap};
use std::time::Duration;

use crucible_proto::machine::{Answers, Doing, Machine, MachineAct, MachineNow, MachineSeen};
use crucible_proto::{Call, Failure, Reply, Time};
use rune::Tx;
use rune_kit::MenuState;

use crate::app::App;
use crate::handing::Home;
use crate::others::Reach;
use crate::settings::Page;

mod aside;
mod copies;
mod draft;
mod editor;
pub mod overview;
mod page;
mod templates;
mod used;
mod within;

pub use aside::{changing, popover};
pub use copies::Making;
pub use draft::{At, Draft, Field, Inside, ScreenAt, Tested, VmDraft, VmField};
pub use page::{dialogs, page};

/// How often the daemon is asked while its machines are on show. It says at once what it knows.
const WATCHED: Time = 2_000;
/// The same while something starts or stops there, which the sidebar says.
const CHANGING: Time = 3_000;
/// The same while nothing is on show but whether any is on.
const KNOWN: Time = 30_000;

/// What a call to the daemon was for.
#[derive(Clone, Debug, PartialEq)]
pub enum Asked {
    Look,
    /// Something was pressed for on this machine, or as `machine/vm` on one of its virtual ones.
    Act(String),
    Save,
    Remove,
    Test,
}

#[derive(Default)]
pub struct Hosts {
    /// What each computer looks after.
    pub known: BTreeMap<Home, Vec<MachineNow>>,
    /// What was pressed for and is not answered yet.
    busy: BTreeMap<(Home, String), MachineAct>,
    pub editing: Option<Draft>,
    /// What waits for a yes, and on which machine.
    pub asking: Option<(Home, String, MachineAct)>,
    /// What that is about: folders with work that was not pushed, or who gives up how much memory.
    left: Vec<String>,
    /// A copy that is about to be made or gets another size.
    pub making: Option<Making>,
    /// The machine that is to be forgotten, before the user says yes.
    pub removing: Option<(Home, String)>,
    menus: HashMap<String, MenuState>,
    /// Whether they are on show above the sidebar's button.
    pub shown: bool,
    pub(crate) asked: Option<Time>,
}

impl Hosts {
    /// As if something had been pressed for, for the scenes and tests.
    pub fn pressed(&mut self, home: Home, place: &str, act: MachineAct) {
        self.busy.insert((home, place.to_owned()), act);
    }

    /// Opens the menu of a machine, for the scenes.
    pub fn open_menu(&mut self, home: Home, id: &str) {
        self.menus.entry(format!("{}:{id}", home.as_deref().unwrap_or_default())).or_default().open();
    }
}

/// How a machine or one of its virtual ones is told apart from all others.
fn place(id: &str, vm: Option<&str>) -> String {
    vm.map_or_else(|| id.to_owned(), |vm| format!("{id}/{vm}"))
}

/// What a machine is doing, in one word.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum State {
    Doing(Doing),
    Online,
    /// It does not answer, but can be woken.
    Asleep,
    Offline,
    /// It is there, but does not let the daemon in.
    Failed,
    Unknown,
}

impl State {
    pub fn of(machine: &Machine, seen: Option<&MachineSeen>, doing: Option<Doing>) -> Self {
        match (doing, seen) {
            (Some(doing), _) => Self::Doing(doing),
            (None, None) => Self::Unknown,
            (None, Some(seen)) => Self::of_answer(seen, machine.wake.is_some()),
        }
    }

    /// One that is silent sleeps only if there is a way to wake it.
    pub fn of_answer(seen: &MachineSeen, wakes: bool) -> Self {
        match seen.answers {
            Answers::Yes => Self::Online,
            Answers::Badly => Self::Failed,
            Answers::No if wakes => Self::Asleep,
            Answers::No => Self::Offline,
        }
    }
}

/// Whether it will soon be another one. The daemon looks at a machine only once it was asked for it.
fn changes(now: &MachineNow) -> bool {
    now.seen.is_none() || now.doing.is_some() || !now.vms_doing.is_empty()
}

impl App {
    /// Asks this computer and every other that answers for the machines it looks after.
    pub fn ask_hosts(&mut self) {
        self.hosts.asked = Some((self.clock)());
        let others = self.others.all.iter().filter(|it| it.reach == Reach::Connected);
        for home in std::iter::once(None).chain(others.map(|it| Some(&*it.address))) {
            self.ask_hosts_of(home);
        }
    }

    pub fn ask_hosts_of(&self, home: Option<&str>) {
        let watched = self.hosts_on_show();
        if let Some(link) = &self.link {
            link.hosts(home, Call::Machines { watched }, Asked::Look);
        }
    }

    fn hosts_on_show(&self) -> bool {
        self.page == Some(Page::Machines) || self.hosts.shown
    }

    /// Whether the user may be choosing where a thread goes on, or waits for it.
    fn offers_goals(&self) -> bool {
        !self.fetching.is_empty() || self.handing.is_some() || self.list.menu.is_some()
    }

    /// Asks again and again while there are any, and more often while they are on show.
    pub fn watch_hosts(&mut self, now: Time, tx: &mut Tx) {
        let mut known = self.hosts.known.values().flatten().peekable();
        let pace = if self.hosts_on_show() {
            WATCHED
        } else if known.peek().is_none() {
            return;
        } else if self.offers_goals() || known.any(changes) {
            CHANGING
        } else {
            KNOWN
        };
        if self.hosts.asked.is_none_or(|it| now.saturating_sub(it) >= pace) {
            self.ask_hosts();
        }
        let next = (self.hosts.asked.unwrap_or(now) + pace).saturating_sub(now).max(1);
        tx.wake_after(Duration::from_millis(next));
    }

    pub fn hosts_said(&mut self, home: Home, asked: Asked, said: Result<Reply, Failure>) {
        let act = match &asked {
            Asked::Act(place) => self.hosts.busy.remove(&(home.clone(), place.clone())),
            _ => None,
        };
        match said {
            Ok(Reply::Machines { machines }) => {
                self.hosts.known.insert(home.clone(), machines);
                if home.is_none() {
                    self.leave_gone();
                }
                if asked == Asked::Save && self.hosts.editing.as_ref().is_some_and(|it| it.home == home) {
                    self.hosts.editing = None;
                }
            }
            Ok(Reply::MachineSeen(seen)) => self.tested(false, Tested::Seen(seen)),
            Ok(_) => {}
            Err(failure) => match asked {
                // An older daemon does not know what that is.
                Asked::Look => {
                    self.hosts.known.entry(home).or_default();
                }
                Asked::Save | Asked::Test => self.tested(asked == Asked::Save, Tested::Failed(failure)),
                Asked::Act(place) if self.copy_stays(&home, &place, &failure) => {}
                Asked::Act(place) if self.asks_to_share(&home, &place, act, &failure) => {}
                Asked::Act(place) => {
                    let failure = self.told_who_needs(&home, &place, failure);
                    if home.is_some() || !self.fetch_failed(&place, &failure) {
                        self.problem = Some(failure);
                    }
                }
                Asked::Remove => self.problem = Some(failure),
            },
        }
    }

    pub fn act_on_host(&mut self, home: Home, id: &str, act: MachineAct) {
        let Some(link) = &self.link else { return };
        let place = match &act {
            MachineAct::Vm { vm, .. } | MachineAct::Resize { vm, .. } | MachineAct::Delete { vm, .. } => {
                place(id, Some(vm))
            }
            // It takes a while and keeps nobody from anything else. No virtual machine has this id.
            MachineAct::Copy { .. } => place(id, Some("+")),
            _ => place(id, None),
        };
        link.hosts(
            home.as_deref(),
            Call::MachineAct { machine: id.to_owned(), act: act.clone() },
            Asked::Act(place.clone()),
        );
        self.hosts.busy.insert((home, place), act);
    }

    fn act_as_asked(&mut self) {
        self.hosts.left.clear();
        if let Some((home, id, act)) = self.hosts.asking.take() {
            self.act_on_host(home, &id, act);
        }
    }

    fn forget_host(&mut self) {
        let Some((home, id)) = self.hosts.removing.take() else { return };
        if let Some(known) = self.hosts.known.get_mut(&home) {
            known.retain(|it| it.machine.id != id);
        }
        if let Some(link) = &self.link {
            link.hosts(home.as_deref(), Call::RemoveMachine { machine: id }, Asked::Remove);
        }
    }

    pub fn is_host_busy(&self, home: &Home, id: &str, vm: Option<&str>) -> bool {
        self.hosts.busy.contains_key(&(home.clone(), place(id, vm)))
    }

    pub fn host(&self, home: &Home, id: &str) -> Option<&MachineNow> {
        self.hosts.known.get(home)?.iter().find(|it| it.machine.id == id)
    }
}
