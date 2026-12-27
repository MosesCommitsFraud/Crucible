//! Servers that the user looks after from here, over their own `ssh`: whether they are on, what they use, their virtual
//! machines and screens. Nothing is asked of a machine that the user did not describe, and nothing is started there
//! unless the user presses for it.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::net::{Ipv4Addr, UdpSocket};
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use crucible_client::Profile;
use crucible_proto::machine::{
    Answers, BROADCAST, CopyOf, Doing, FoundScreen, Machine, MachineAct, MachineNow, MachineSeen, MachineVm,
    Password, RenewStep, ScreenWay, VNC_PORT, VmPower, VmRuns, VmSeen, WAKE_PORT, WakeWay, mac,
};
use crucible_proto::{Failure, FailureKind, Reason};
use tokio::process::Child;
use tokio::task::JoinSet;

pub mod agents;
mod copies;
mod des;
mod desktop;
mod doing;
mod input;
mod note;
mod remote;
mod renew;
mod seen;
mod sight;
mod ssh;
mod vnc;
mod ways;

use doing::Begun;
pub use vnc::{ANSWERED, WELCOME};

use crate::secrets::{self, Secrets};

const FILE: &str = "machines.json";
/// How long after a look the next one starts, while a window asks for them.
const CHANGING: Duration = Duration::from_secs(3);
const WATCHED: Duration = Duration::from_secs(4);
const ONLINE: Duration = Duration::from_secs(30);
const OFFLINE: Duration = Duration::from_secs(10);
const LOOK: Duration = Duration::from_secs(20);
const LOOK_INSIDE: Duration = Duration::from_secs(12);
/// What a look prints is a few kilobytes.
const LOOK_SIZE: usize = 256 * 1024;
/// How long a machine may take to wake up.
const WAKING: Duration = Duration::from_secs(180);
const POWER: Duration = Duration::from_secs(ways::VMS_GO as u64 + 30);
const ACT: Duration = Duration::from_secs(60);
const SCREEN: Duration = Duration::from_secs(20);
/// How long after its last action an agent still counts as using a screen.
const USES: Duration = Duration::from_secs(10);

/// A screen: of a machine, and of which of its virtual machines.
pub type Spot = (String, Option<String>);

/// The machines, and what is known of each. All connections and agents share them.
#[derive(Clone)]
pub struct Machines {
    path: Option<PathBuf>,
    /// Where passwords are read that lie in a password manager.
    secrets: Option<Secrets>,
    inner: Arc<Mutex<Inner>>,
}

#[derive(Default)]
struct Inner {
    all: Vec<Machine>,
    /// By the id of the machine.
    known: HashMap<String, Known>,
    /// The screens whose mouse and keyboard users have, once for each window, and whether it is there over RDP.
    held: Vec<(Spot, bool)>,
    /// When agents last did something on a screen.
    used: BTreeMap<Spot, Instant>,
    /// The updates of templates, by the ids of the machine and the template.
    renewing: BTreeMap<(String, String), RenewStep>,
    /// The machines that were woken only for that.
    woken: HashSet<String>,
}

/// The user has the mouse and keyboard of a screen until this is dropped.
pub struct Held {
    machines: Machines,
    held: (Spot, bool),
}

impl Drop for Held {
    fn drop(&mut self) {
        let mut inner = self.machines.lock();
        if let Some(at) = inner.held.iter().position(|it| *it == self.held) {
            inner.held.swap_remove(at);
        }
    }
}

#[derive(Default)]
struct Known {
    seen: Option<MachineSeen>,
    begun: Option<Begun>,
    vms: HashMap<String, Begun>,
    looking: bool,
    looked: Option<Instant>,
    /// The VNC servers found on the machine, and by the id of a virtual machine in its guest.
    ports: Ports,
    /// When memory was last given back there.
    balanced: Option<Instant>,
}

type Ports = HashMap<Option<String>, Vec<u16>>;

/// Where a screen is.
struct Screen {
    machine: Machine,
    vm: Option<MachineVm>,
    seen: Option<VmSeen>,
    /// The port found on the machine itself.
    found: Option<u16>,
}

fn unreachable(said: &str) -> Failure {
    Failure::new(FailureKind::Conflict, seen::trouble(said))
}

fn no_ssh(error: &std::io::Error) -> Failure {
    Failure::new(FailureKind::NotFound, format!("ssh: {error}"))
}

impl Machines {
    pub fn open(profile: &Profile, secrets: Secrets) -> Self {
        let path = profile.data().join(FILE);
        let all: Vec<Machine> = crate::private::load(&path).unwrap_or_default();
        // The file may have been written by hand.
        let (all, wrong): (Vec<_>, Vec<_>) = all.into_iter().partition(|it| it.wrong().is_none());
        if !wrong.is_empty() {
            crate::private::unread(&path, "some machines are not described rightly");
        }
        let inner = Arc::new(Mutex::new(Inner { all, ..Inner::default() }));
        Self { path: Some(path), secrets: Some(secrets), inner }
    }

    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// What is known now. Starts a look at each machine whose turn it is, without waiting for it. `watched` says that
    /// the user sees the figures.
    pub fn all(&self, watched: bool) -> Vec<MachineNow> {
        let now = Instant::now();
        let mut inner = self.lock();
        let due: Vec<Machine> =
            inner.all.iter().filter(|it| inner.is_due(it, watched, now)).cloned().collect();
        for it in due {
            inner.known.entry(it.id.clone()).or_default().looking = true;
            let machines = self.clone();
            tokio::spawn(async move { machines.look(it).await });
        }
        inner.now(now)
    }

    /// Adds the machine or takes the place of the one with this id.
    pub fn save(&self, machine: Machine) -> Result<(), Failure> {
        let mut inner = self.lock();
        let at = inner.all.iter().position(|it| it.id == machine.id);
        let machine = machine.unveiled(at.map(|at| &inner.all[at]));
        if machine.wrong().is_some() {
            return Err(Reason::BadMachine.into());
        }
        let mut all = inner.all.clone();
        let id = machine.id.clone();
        match at {
            Some(at) => all[at] = machine,
            None => all.push(machine),
        }
        self.write(&all)?;
        inner.all = all;
        // What was found may be about another computer.
        inner.known.remove(&id);
        Ok(())
    }

    /// Only forgets it. Nothing happens on the machine.
    pub fn remove(&self, id: &str) -> Result<(), Failure> {
        let mut inner = self.lock();
        let all: Vec<_> = inner.all.iter().filter(|it| it.id != id).cloned().collect();
        self.write(&all)?;
        inner.all = all;
        inner.known.remove(id);
        Ok(())
    }

    fn write(&self, all: &[Machine]) -> Result<(), Failure> {
        let Some(path) = &self.path else { return Ok(()) };
        let write = || crate::private::write(path, &serde_json::to_vec_pretty(all)?);
        write().map_err(|error| Failure::new(FailureKind::Internal, error.to_string()))
    }

    /// A look at a machine that may not be saved yet.
    pub async fn try_out(&self, machine: Machine) -> Result<MachineSeen, Failure> {
        let machine = {
            let inner = self.lock();
            let before = inner.all.iter().find(|it| it.id == machine.id);
            machine.unveiled(before)
        };
        if machine.wrong().is_some() {
            return Err(Reason::BadMachine.into());
        }
        Ok(probe(&machine, &mut Ports::new()).await)
    }

    fn get(&self, id: &str) -> Result<Machine, Failure> {
        let inner = self.lock();
        inner.all.iter().find(|it| it.id == id).cloned().ok_or_else(|| Reason::NoMachine.into())
    }

    async fn look(&self, machine: Machine) -> MachineSeen {
        let began = Instant::now();
        let mut ports = {
            let mut inner = self.lock();
            let known = inner.known.entry(machine.id.clone()).or_default();
            known.looking = true;
            known.ports.clone()
        };
        let seen = probe(&machine, &mut ports).await;
        let mut inner = self.lock();
        // It may have been changed or removed meanwhile.
        if !inner.all.contains(&machine) {
            if let Some(known) = inner.known.get_mut(&machine.id) {
                known.looking = false;
            }
            return seen;
        }
        let known = inner.known.entry(machine.id.clone()).or_default();
        (known.looking, known.looked, known.ports) = (false, Some(Instant::now()), ports);
        known.begun = known.begun.take().filter(|it| it.machine_goes_on(&seen, began));
        known.vms.retain(|id, begun| {
            machine.vms.iter().find(|it| it.id == *id).is_some_and(|vm| begun.vm_goes_on(vm, &seen, began))
        });
        known.seen = Some(seen.clone());
        drop(inner);
        self.renew_due(&machine, &seen);
        self.balance_due(&machine, &seen);
        seen
    }

    fn begin(&self, id: &str, vm: Option<&str>, what: Option<Doing>) {
        let Some(what) = what else { return };
        let now = Instant::now();
        let mut inner = self.lock();
        let known = inner.known.entry(id.to_owned()).or_default();
        match vm {
            None => known.begun = Some(Begun::machine(what, now)),
            Some(vm) => drop(known.vms.insert(vm.to_owned(), Begun::vm(what, now))),
        }
    }

    /// Nothing came of what was begun.
    fn give_up(&self, id: &str, vm: Option<&str>) {
        if let Some(known) = self.lock().known.get_mut(id) {
            match vm {
                None => known.begun = None,
                Some(vm) => drop(known.vms.remove(vm)),
            }
        }
    }

    pub async fn act(&self, id: &str, act: MachineAct) -> Result<(), Failure> {
        self.act_for(id, act, false).await
    }

    /// An agent may not take memory from everybody.
    async fn act_for(&self, id: &str, act: MachineAct, by_agent: bool) -> Result<(), Failure> {
        let machine = self.get(id)?;
        match act {
            MachineAct::Look => drop(self.look(machine).await),
            MachineAct::Wake => self.wake(machine).await?,
            MachineAct::ShutDown | MachineAct::Restart => {
                let restart = act == MachineAct::Restart;
                let what = if restart { Doing::Restarting } else { Doing::Stopping };
                self.begin(id, None, Some(what));
                let done = power(&machine, restart).await;
                if done.is_err() {
                    self.give_up(id, None);
                }
                done?;
            }
            MachineAct::Vm { vm, act } => {
                let vm = machine.vms.iter().find(|it| it.id == vm).ok_or(Reason::NoMachine)?;
                let goes_up = !matches!(act, VmPower::ShutDown | VmPower::PowerOff);
                if goes_up && (machine.is_in_use(&vm.domain) || self.is_renewing(&machine, &vm.domain)) {
                    return Err(Reason::TemplateInUse.into());
                }
                let what = match act {
                    VmPower::Start | VmPower::StartSharing => Some(Doing::Starting),
                    // Without a way in, nobody can say when it is back.
                    VmPower::Reboot => vm.guest.is_some().then_some(Doing::Restarting),
                    VmPower::ShutDown | VmPower::PowerOff => Some(Doing::Stopping),
                };
                self.begin(id, Some(&vm.id), what);
                let done = match (act, &vm.copy) {
                    // It only starts if there is room for it.
                    (VmPower::Start | VmPower::StartSharing, Some(_)) => {
                        let share = act == VmPower::StartSharing;
                        let room = ways::Room::beside(&machine, Some(&vm.id), by_agent, share);
                        copies::order_beside(&machine, vm, "start", &room).await
                    }
                    _ => tell(&machine, &ways::act(&machine, vm, act), ACT).await.map(drop),
                };
                if done.is_err() {
                    self.give_up(id, Some(&vm.id));
                }
                done?;
                self.look(machine).await;
            }
            MachineAct::Copy { template, name, memory, cpus, share } => {
                let wanted = copies::Wanted { template, name, memory, cpus, share, by_agent };
                self.copy(id, wanted).await?;
            }
            MachineAct::Resize { vm, memory, cpus, least, now, reserved } => {
                let how = |it: &mut _| {
                    let old = std::mem::take(it);
                    *it = CopyOf { memory, cpus, least, now, reserved, ..old };
                };
                self.resize(id, &vm, how).await?;
            }
            MachineAct::Delete { vm, unsaved, moved } => {
                self.delete(id, &vm, unsaved, moved.as_ref()).await?;
            }
            MachineAct::Renew { template } => self.renew(id, &template)?,
        }
        Ok(())
    }

    /// Waits until the machine answers.
    async fn wake(&self, machine: Machine) -> Result<(), Failure> {
        let way = machine.wake.clone().ok_or(Reason::BadMachine)?;
        self.begin(&machine.id, None, Some(Doing::Starting));
        let call = || call(&way).map_err(|it| Failure::new(FailureKind::Conflict, it.to_string()));
        if let Err(failure) = call() {
            self.give_up(&machine.id, None);
            return Err(failure);
        }
        let end = Instant::now() + WAKING;
        while Instant::now() < end {
            tokio::time::sleep(Duration::from_secs(5)).await;
            if self.look(machine.clone()).await.answers == Answers::Yes {
                return Ok(());
            }
        }
        self.give_up(&machine.id, None);
        Err(Reason::StillAsleep.into())
    }

    pub fn hold(&self, spot: Spot, desktop: bool) -> Held {
        let held = (spot, desktop);
        self.lock().held.push(held.clone());
        Held { machines: self.clone(), held }
    }

    /// Windows shows its desktop only once. While a user is there over RDP, its own screen is locked.
    fn is_locked(&self, machine: &Machine, vm: &MachineVm) -> bool {
        let spot = (machine.id.clone(), Some(vm.id.clone()));
        vm.guest.as_ref().is_some_and(|it| it.windows) && self.lock().held.contains(&(spot, true))
    }

    /// Notes that an agent does something on a screen, unless the user has it.
    fn agent_uses(&self, spot: &Spot) -> Result<(), Failure> {
        let mut inner = self.lock();
        if inner.held.iter().any(|it| it.0 == *spot) {
            let said =
                "The user has taken control of this screen. Wait until they give it back, or ask them.";
            return Err(Failure::new(FailureKind::Conflict, said));
        }
        inner.used.insert(spot.clone(), Instant::now());
        Ok(())
    }

    async fn password(&self, password: Password) -> Result<Option<String>, Failure> {
        match (password, &self.secrets) {
            (Password::Is(it), _) => Ok(Some(it)),
            (Password::From(it), Some(secrets)) => {
                if !matches!(secrets.known(&it), secrets::Known::Is(_)) {
                    // It may only have been locked the last time.
                    secrets.check(&it).await?;
                }
                secrets.get(&it).await.map(Some)
            }
            _ => Ok(None),
        }
    }

    /// Nothing is read from that account of a password manager any more.
    pub fn forget_secrets(&self, store: &str) -> Result<(), Failure> {
        let mut inner = self.lock();
        if !inner.all.iter().any(|it| it.reads(store)) {
            return Ok(());
        }
        let mut all = inner.all.clone();
        all.iter_mut().for_each(|it| it.forget_secrets(store));
        self.write(&all)?;
        inner.all = all;
        Ok(())
    }

    /// What is known of a screen.
    fn spot(&self, id: &str, vm: Option<&str>) -> Result<Screen, Failure> {
        let machine = self.get(id)?;
        let inner = self.lock();
        let seen = inner.known.get(id).and_then(|it| it.seen.as_ref());
        let vm = match vm {
            Some(vm) => Some(machine.vms.iter().find(|it| it.id == vm).cloned().ok_or(Reason::NoMachine)?),
            None => None,
        };
        let inside = vm.as_ref().and_then(|vm| seen?.vms.iter().find(|it| it.id.as_ref() == Some(&vm.id)));
        let found = seen.and_then(|it| it.host.as_ref()?.screen);
        Ok(Screen { seen: inside.cloned(), vm, found, machine })
    }

    /// A connection to a screen, already signed in. The daemon opens no port for it.
    pub async fn screen(&self, id: &str, vm: Option<&str>) -> Result<Child, Failure> {
        let screen = self.spot(id, vm)?;
        let (way, host, port, password) = screen.place().await?;
        let password = self.password(password).await?;
        let mut child = ssh::through(&way, &host, port).map_err(|it| no_ssh(&it))?;
        let (Some(from), Some(to)) = (&mut child.stdout, &mut child.stdin) else {
            return Err(Reason::NoMachineScreen.into());
        };
        let signed = tokio::time::timeout(SCREEN, vnc::sign_in(from, to, password.as_deref())).await;
        match signed.unwrap_or_else(|_| Err("the screen did not answer".into())) {
            Ok(()) => Ok(child),
            Err(said) => Err(Failure::new(FailureKind::Conflict, said)),
        }
    }
}

impl Inner {
    fn is_due(&self, machine: &Machine, watched: bool, now: Instant) -> bool {
        let Some(known) = self.known.get(&machine.id) else { return true };
        let Some(looked) = known.looked.filter(|_| !known.looking) else { return !known.looking };
        let online = known.seen.as_ref().is_some_and(|it| it.answers == Answers::Yes);
        let changing = known.begun.iter().chain(known.vms.values()).any(|it| !it.is_over(now));
        let wait = match (changing, online, watched) {
            (true, ..) => CHANGING,
            (_, false, _) => OFFLINE,
            (_, _, true) => WATCHED,
            _ => ONLINE,
        };
        now.duration_since(looked) >= wait
    }

    fn now(&self, now: Instant) -> Vec<MachineNow> {
        let of = |machine: &Machine| {
            let known = self.known.get(&machine.id);
            let still = |it: &Begun| (!it.is_over(now)).then_some(it.what);
            let vms = known.into_iter().flat_map(|it| &it.vms);
            MachineNow {
                seen: known.and_then(|it| it.seen.clone()),
                doing: known.and_then(|it| still(it.begun.as_ref()?)),
                vms_doing: vms.filter_map(|(id, it)| Some((id.clone(), still(it)?))).collect(),
                renewing: self
                    .renewing
                    .iter()
                    .filter(|it| it.0.0 == machine.id)
                    .map(|it| (it.0.1.clone(), *it.1))
                    .collect(),
                agent_uses: self
                    .used
                    .iter()
                    .filter(|((id, _), at)| *id == machine.id && now.duration_since(**at) < USES)
                    .map(|((_, vm), _)| vm.clone())
                    .collect(),
                machine: machine.clone().veiled(),
            }
        };
        self.all.iter().map(of).collect()
    }
}

impl Screen {
    /// The way to it, where it listens as that end sees it, and its password.
    async fn place(&self) -> Result<(ways::Way, String, u16, Password), Failure> {
        let secret = |it: Option<&ScreenWay>| it.map(|it| it.password.clone()).unwrap_or_default();
        let here = || "127.0.0.1".to_owned();
        let to_machine = ways::machine(&self.machine, 10);
        let Some(vm) = &self.vm else {
            let own = self.machine.screen.as_ref();
            let port = own.and_then(|it| it.port).or(self.found).ok_or(Reason::NoMachineScreen)?;
            let host = own.and_then(|it| it.host.clone()).unwrap_or_else(here);
            return Ok((to_machine, host, port, secret(own)));
        };
        let own = vm.screen.as_ref();
        let password = secret(own.map(|it| &it.way));
        let host = own.and_then(|it| it.way.host.clone());
        let found = self.seen.as_ref().map(|it| it.screen).unwrap_or_default();
        if own.map_or(matches!(found, FoundScreen::Inside(_)), |it| it.inside) {
            let port = own.and_then(|it| it.way.port).unwrap_or(match found {
                FoundScreen::Inside(port) => port,
                _ => VNC_PORT,
            });
            if let Some(host) = host {
                return Ok((to_machine, host, port, password));
            }
            let address = self.seen.as_ref().and_then(|it| it.address.as_deref());
            let way = ways::guest(&self.machine, vm, address, 10).ok_or(Reason::NoMachineScreen)?;
            return Ok((way, here(), port, password));
        }
        if let Some(port) = own.and_then(|it| it.way.port) {
            return Ok((to_machine, host.unwrap_or_else(here), port, password));
        }
        // It may have another place since the last start.
        let said = tell(&self.machine, &ways::display(&self.machine, vm), SCREEN).await?;
        let (at, port) = seen::display(&said).ok_or(Reason::NoMachineScreen)?;
        Ok((to_machine, host.unwrap_or(at), port, password))
    }
}

/// Runs a line on the machine and gives what it printed.
async fn tell(machine: &Machine, line: &str, patience: Duration) -> Result<String, Failure> {
    let said = ssh::run(&ways::machine(machine, 10), line, None, patience, LOOK_SIZE).await;
    let said = said.map_err(|it| no_ssh(&it))?;
    match said.code {
        Some(0) => Ok(said.text()),
        Some(_) => Err(unreachable(&said.complaint())),
        None => Err(Reason::NoAnswer.into()),
    }
}

async fn power(machine: &Machine, restart: bool) -> Result<(), Failure> {
    let (way, script) = (ways::machine(machine, 10), ways::power(machine, restart));
    let said = ssh::run(&way, "sh -s", Some(script.as_bytes()), POWER, LOOK_SIZE).await;
    let said = said.map_err(|it| no_ssh(&it))?;
    // The machine may be gone before it could say that all went well.
    if said.code == Some(0) || (said.code == Some(ssh::NO_WAY) && said.text().contains(ways::GOING)) {
        return Ok(());
    }
    Err(if said.code.is_none() { Reason::NoAnswer.into() } else { unreachable(&said.complaint()) })
}

/// Calls the network card of a machine that sleeps.
fn call(way: &WakeWay) -> std::io::Result<()> {
    let wrong = || std::io::Error::new(std::io::ErrorKind::InvalidInput, "no address of a network card");
    let packet = crucible_client::wake::packet(mac(&way.mac).ok_or_else(wrong)?);
    let to: Ipv4Addr = way.broadcast.as_deref().unwrap_or(BROADCAST).parse().map_err(|_| wrong())?;
    let socket = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0))?;
    socket.set_broadcast(true)?;
    // One may get lost.
    for _ in 0..3 {
        socket.send_to(&packet, (to, way.port.unwrap_or(WAKE_PORT)))?;
    }
    Ok(())
}

/// Looks at a machine and into its guests. `ports` are the VNC servers that were found before.
async fn probe(machine: &Machine, ports: &mut Ports) -> MachineSeen {
    let known = ports.get(&None).cloned().unwrap_or_default();
    let script = ways::look(machine, &known);
    let said = ssh::run(&ways::machine(machine, 5), "sh -s", Some(script.as_bytes()), LOOK, LOOK_SIZE).await;
    let failed = |answers, why: String| MachineSeen {
        at: crate::engine::now(),
        answers,
        why: Some(why),
        vms: seen::described(machine, &mut Vec::new()),
        ..MachineSeen::default()
    };
    let said = match said {
        Ok(said) if said.code == Some(0) => said.text(),
        Ok(said) if said.code.is_none() => return failed(Answers::Badly, "it did not answer in time".into()),
        Ok(said) => {
            let complaint = said.complaint();
            let away = said.code == Some(ssh::NO_WAY) && seen::is_away(&complaint);
            return failed(if away { Answers::No } else { Answers::Badly }, seen::trouble(&complaint));
        }
        Err(error) => return failed(Answers::Badly, format!("ssh: {error}")),
    };
    ports.insert(None, seen::screens(&said));
    let read = seen::read(machine, &said);
    let mut vms = read.vms;
    let mut looks = JoinSet::new();
    for (at, vm) in machine.vms.iter().enumerate() {
        let Some(seen) = vms.get(at).filter(|it| it.runs == VmRuns::Running) else { continue };
        let Some(guest) = &vm.guest else { continue };
        // Until then it has the key of its template.
        if vm.copy.as_ref().is_some_and(|it| !it.ready) {
            continue;
        }
        let known = ports.get(&Some(vm.id.clone())).cloned().unwrap_or_default();
        let way = ways::guest(machine, vm, seen.address.as_deref(), 5);
        let windows = guest.windows;
        looks.spawn(async move { Some((at, inside(way?, windows, &known).await)) });
    }
    while let Some(look) = looks.join_next().await {
        let Ok(Some((at, said))) = look else { continue };
        let Some(vm) = vms.get_mut(at) else { continue };
        vm.let_in = Some(said.is_some());
        if let Some(said) = said {
            let found = seen::screens(&said);
            if let (FoundScreen::None, Some(port)) = (vm.screen, found.first()) {
                vm.screen = FoundScreen::Inside(*port);
            }
            ports.insert(vm.id.clone(), found);
            vm.used = together(std::mem::take(&mut vm.used), seen::used(&said));
        }
    }
    MachineSeen {
        at: crate::engine::now(),
        answers: Answers::Yes,
        why: None,
        host: Some(read.host),
        no_libvirt: read.no_libvirt,
        vms,
    }
}

/// What a guest says about itself, if it lets the daemon in.
async fn inside(way: ways::Way, windows: bool, known: &[u16]) -> Option<String> {
    let (line, script) = if windows {
        (ways::look_inside_windows(), None)
    } else {
        ("sh -s".to_owned(), Some(ways::look_inside(known)))
    };
    let input = script.as_ref().map(|it| it.as_bytes());
    let said = ssh::run(&way, &line, input, LOOK_INSIDE, LOOK_SIZE).await.ok()?;
    (said.code == Some(0)).then(|| said.text())
}

/// The guest knows better than its machine what it uses. How much memory it has, the machine knows: Windows goes on to
/// count what it gave up.
fn together(
    outside: crucible_proto::machine::Used,
    inside: crucible_proto::machine::Used,
) -> crucible_proto::machine::Used {
    crucible_proto::machine::Used {
        cpus: inside.cpus.or(outside.cpus),
        cpu: inside.cpu.or(outside.cpu),
        memory: outside.memory.or(inside.memory),
        memory_free: inside.memory_free.or(outside.memory_free),
        ..inside
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use crucible_proto::machine::SshWay;

    use super::*;

    fn machine(id: &str) -> Machine {
        Machine {
            id: id.into(),
            name: id.to_uppercase(),
            ssh: SshWay { target: id.into(), ..SshWay::default() },
            screen: Some(ScreenWay { password: Password::Is("secret".into()), ..ScreenWay::default() }),
            ..Machine::default()
        }
    }

    #[test]
    fn a_guest_that_gave_up_memory_does_not_have_it() {
        use crucible_proto::machine::Used;
        let used = |memory, memory_free| Used { memory, memory_free, ..Used::default() };
        let both = together(used(Some(8), Some(3)), used(Some(16), Some(2)));
        assert_eq!((both.memory, both.memory_free), (Some(8), Some(2)));
        let alone = together(used(None, None), used(Some(16), Some(2)));
        assert_eq!((alone.memory, alone.memory_free), (Some(16), Some(2)));
    }

    impl Machines {
        /// Machines that are not kept.
        pub fn in_memory() -> Self {
            Self { path: None, secrets: None, inner: Arc::default() }
        }
    }

    pub fn machines(folder: &std::path::Path) -> Machines {
        Machines { path: Some(folder.join(FILE)), secrets: None, inner: Arc::default() }
    }

    #[tokio::test]
    async fn a_password_is_read_where_it_lies_until_its_account_is_gone() {
        let folder = tempfile::tempdir().unwrap();
        let (secrets, _) = crate::secrets::tests::stand_in(folder.path());
        let all = Machines { secrets: Some(secrets), ..machines(folder.path()) };
        let way = |path: &str| ScreenWay {
            password: Password::From(crate::secrets::tests::at(path)),
            ..ScreenWay::default()
        };
        assert_eq!(all.password(way("key").password).await.unwrap().as_deref(), Some("s3cret"));
        assert_eq!(all.password(Password::None).await.unwrap(), None);
        assert_eq!(all.password(way("locked").password).await.unwrap_err().reason, Some(Reason::NoSecret));
        all.save(Machine { screen: Some(way("key")), ..machine("atlas") }).unwrap();
        // The place is no secret, the password never gets into the file.
        let seen = all.lock().now(Instant::now()).remove(0).machine;
        assert_eq!(seen.screen.unwrap(), way("key"));
        assert!(!std::fs::read_to_string(folder.path().join(FILE)).unwrap().contains("s3cret"));
        all.forget_secrets("work").unwrap();
        assert_eq!(all.get("atlas").unwrap().screen.unwrap().password, Password::None);
    }

    #[test]
    fn machines_are_kept_with_their_passwords_which_no_window_gets_back() {
        let folder = tempfile::tempdir().unwrap();
        let all = machines(folder.path());
        all.save(machine("atlas")).unwrap();
        let seen = all.lock().now(Instant::now()).remove(0).machine;
        assert_eq!(seen.screen.as_ref().unwrap().password, Password::Kept);
        // A window saves what it got, with another name.
        all.save(Machine { name: "Atlas".into(), ..seen }).unwrap();
        let kept = all.get("atlas").unwrap();
        assert_eq!((kept.name.as_str(), kept.screen), ("Atlas", machine("atlas").screen));
        let file = std::fs::read_to_string(folder.path().join(FILE)).unwrap();
        let read: Vec<Machine> = serde_json::from_str(&file).unwrap();
        assert_eq!(read, all.lock().all);
        let mut wrong = machine("bad");
        wrong.ssh.target = "-oProxyCommand=x".into();
        assert_eq!(all.save(wrong).unwrap_err().reason, Some(Reason::BadMachine));
        all.remove("atlas").unwrap();
        assert_eq!(all.get("atlas").unwrap_err().reason, Some(Reason::NoMachine));
        assert_eq!(std::fs::read_to_string(folder.path().join(FILE)).unwrap(), "[]");
    }

    #[test]
    fn a_machine_is_looked_at_more_often_while_someone_watches_or_something_changes() {
        let start = Instant::now();
        let it = machine("atlas");
        let mut inner = Inner { all: vec![it.clone()], ..Inner::default() };
        assert!(inner.is_due(&it, false, start));
        let known = inner.known.entry("atlas".into()).or_default();
        (known.looked, known.looking) = (Some(start), true);
        let after = |seconds| start + Duration::from_secs(seconds);
        assert!(!inner.is_due(&it, true, after(60)), "one look at a time");
        let known = inner.known.get_mut("atlas").unwrap();
        known.looking = false;
        known.seen = Some(MachineSeen { answers: Answers::Yes, ..MachineSeen::default() });
        assert!(!inner.is_due(&it, false, after(10)) && inner.is_due(&it, false, after(30)));
        assert!(!inner.is_due(&it, true, after(3)) && inner.is_due(&it, true, after(4)));
        inner.known.get_mut("atlas").unwrap().begun = Some(Begun::machine(Doing::Stopping, start));
        assert!(inner.is_due(&it, false, after(3)));
        assert_eq!(inner.now(after(3))[0].doing, Some(Doing::Stopping));
        assert_eq!(inner.now(after(600))[0].doing, None);
    }

    #[tokio::test]
    async fn a_screen_is_only_opened_where_one_is_known() {
        let folder = tempfile::tempdir().unwrap();
        let all = machines(folder.path());
        all.save(machine("atlas")).unwrap();
        let reason = |it: Result<Child, Failure>| it.unwrap_err().reason;
        assert_eq!(reason(all.screen("other", None).await), Some(Reason::NoMachine));
        assert_eq!(reason(all.screen("atlas", Some("vm")).await), Some(Reason::NoMachine));
        assert_eq!(reason(all.screen("atlas", None).await), Some(Reason::NoMachineScreen));
        let of = |screen: Option<crucible_proto::machine::VmScreen>, guest, seen| Screen {
            machine: machine("atlas"),
            vm: Some(MachineVm { screen, guest, ..MachineVm::default() }),
            seen,
            found: None,
        };
        let guest = crucible_proto::machine::Guest { address: Some("win".into()), ..Default::default() };
        let seen = VmSeen { screen: FoundScreen::Inside(5901), ..VmSeen::default() };
        let (way, host, port, _) = of(None, Some(guest), Some(seen)).place().await.unwrap();
        assert_eq!((way.target.as_str(), host.as_str(), port), ("win", "127.0.0.1", 5901));
        let own = crucible_proto::machine::VmScreen {
            inside: false,
            way: ScreenWay { port: Some(5907), password: Password::Is("a".into()), ..ScreenWay::default() },
        };
        let (way, _, port, password) = of(Some(own), None, None).place().await.unwrap();
        assert_eq!((way.target.as_str(), port, password), ("atlas", 5907, Password::Is("a".into())));
    }
}
