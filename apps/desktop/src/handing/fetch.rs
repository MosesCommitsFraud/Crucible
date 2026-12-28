//! A thread can also go to a machine that is off, to one of its virtual machines, or into a new one made from a
//! template. That is woken, made and started first, which takes a minute or two. Meanwhile the thread goes on here.

use std::time::Duration;

use crucible_client::ssh::{Found, Host, Trouble, program_for};
use crucible_kit::{Look, Texts};
use crucible_proto::machine::{Answers, MachineAct, MachineNow, MachineVm, VmPower, VmRuns};
use crucible_proto::{Failure, ThreadId, Time};
use crucible_theme::icons;
use rune::Icon;

use super::Home;
use crate::app::App;
use crate::banner::{Note, act, plain, warning};
use crate::environments::join::said_trouble;
use crate::environments::renew::Renewal;
use crate::others::{Reach, Thing};
use crate::reason::said;
use crate::toasts::Tone;

/// How long a system may take from its start until its SSH server lets somebody in.
const STARTING: Duration = Duration::from_secs(120);
/// How long its daemon may then take to answer, in milliseconds. An update of it does not count.
const JOINING: Time = 3 * 60 * 1000;

/// Something that this computer looks after, by the ids in the settings.
#[derive(Clone, Debug, PartialEq)]
pub enum Place {
    Machine(String),
    Vm(String, String),
    /// A new virtual machine from it.
    Template(String, String),
}

impl Place {
    fn machine(&self) -> &str {
        match self {
            Self::Machine(id) | Self::Vm(id, _) | Self::Template(id, _) => id,
        }
    }
}

/// Where a thread can go on.
#[derive(Clone, Debug, PartialEq)]
pub enum Goal {
    /// It answers already.
    Ready(Home),
    Fetch(Place),
}

/// One of them, as it is shown.
pub struct Shown {
    pub goal: Goal,
    pub name: String,
    /// What has to happen before, in a few words.
    pub first: Option<&'static str>,
    pub picture: &'static Icon,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Stage {
    /// Nothing was asked for yet.
    Begun,
    Waking,
    /// Made from the template. Those that were there before are others.
    Making {
        before: Vec<String>,
    },
    Starting,
    /// Its SSH server is asked what is there.
    Looking,
    Installing,
    Joining,
    /// It answers, and waits until the user is at the thread.
    Ready,
    Failed(String),
}

/// A place that is made ready for a thread.
#[derive(Clone, Debug)]
pub struct Fetching {
    pub thread: ThreadId,
    pub place: Place,
    pub stage: Stage,
    /// Since when it is at that.
    since: Time,
}

impl Fetching {
    pub fn new(thread: ThreadId, place: Place, stage: Stage) -> Self {
        Self { thread, place, stage, since: 0 }
    }
}

impl App {
    /// All places where a thread from `from` could go on: first those that answer.
    pub fn goals(&self, from: &Home) -> Vec<Shown> {
        let texts = self.settings.texts(self.language.as_deref());
        let ready = self.reachable(from).into_iter().map(|home| Shown {
            name: self.name_of(&home),
            picture: self.picture_of(&home),
            first: None,
            goal: Goal::Ready(home),
        });
        let mut all: Vec<_> = ready.collect();
        for now in self.hosts.known.get(&None).into_iter().flatten() {
            let id = &now.machine.id;
            let on = now.seen.as_ref().is_some_and(|it| it.answers == Answers::Yes);
            if !on && now.machine.wake.is_none() {
                continue;
            }
            let new = |place: &Place| {
                let home = Some(self.address_of(place).into());
                home != *from && self.reach_of(&home) != Reach::Connected
            };
            let itself = Place::Machine(id.clone());
            if new(&itself) {
                all.push(Shown {
                    name: now.machine.name.clone(),
                    first: (!on).then_some(texts.fetch_wakes),
                    picture: &icons::SERVER,
                    goal: Goal::Fetch(itself),
                });
            }
            for vm in now.machine.vms.iter().filter(|it| can_be_entered(it)) {
                let place = Place::Vm(id.clone(), vm.id.clone());
                if new(&place) {
                    let runs = on && runs(now, &vm.id) == VmRuns::Running;
                    all.push(Shown {
                        name: vm.name.clone(),
                        first: (!runs).then_some(texts.fetch_starts),
                        picture: &icons::MONITOR,
                        goal: Goal::Fetch(place),
                    });
                }
            }
            all.extend(now.machine.templates.iter().map(|it| Shown {
                name: texts.copy_new.replacen("{}", &it.name, 1),
                first: Some(texts.fetch_makes),
                picture: &icons::PLUS,
                goal: Goal::Fetch(Place::Template(id.clone(), it.id.clone())),
            }));
        }
        all
    }

    /// What the user chose from [`Self::goals`].
    pub fn continue_on(&mut self, thread: ThreadId, goal: Goal) {
        match goal {
            Goal::Ready(home) => self.hand_over_to(thread, home),
            Goal::Fetch(place) => {
                self.stop_fetching(thread);
                self.fetching.push(Fetching::new(thread, place, Stage::Begun));
                self.fetch_on();
            }
        }
    }

    pub fn stop_fetching(&mut self, thread: ThreadId) {
        self.fetching.retain(|it| it.thread != thread);
    }

    /// The address of a place as an environment. The user may have added the machine by the name that SSH uses.
    pub(super) fn address_of(&self, place: &Place) -> String {
        match place {
            Place::Machine(id) => {
                let ssh = self.host(&None, id).map(|it| &it.machine.ssh);
                let own = ssh.map(|it| match it.port {
                    Some(port) => format!("{}:{port}", it.target),
                    None => it.target.clone(),
                });
                own.filter(|it| self.others.get(it).is_some())
                    .unwrap_or_else(|| Host::machine(id, None).to_string())
            }
            Place::Vm(id, vm) => Host::machine(id, Some(vm)).to_string(),
            // It has no address before it is made.
            Place::Template(id, _) => Host::machine(id, None).to_string(),
        }
    }

    pub(super) fn name_of_place(&self, place: &Place, texts: &Texts) -> String {
        let machine = self.host(&None, place.machine()).map(|it| &it.machine);
        match place {
            Place::Machine(id) => machine.map_or_else(|| id.clone(), |it| it.name.clone()),
            Place::Vm(_, vm) => {
                let known = machine.and_then(|it| it.vms.iter().find(|it| it.id == *vm));
                known.map_or_else(|| vm.clone(), |it| it.name.clone())
            }
            Place::Template(_, id) => {
                let known = machine.and_then(|it| it.templates.iter().find(|it| it.id == *id));
                texts.copy_new.replacen("{}", known.map_or(id, |it| &it.name), 1)
            }
        }
    }

    /// Does what comes next for every place, after anything was heard. What was asked for is not asked again.
    pub fn fetch_on(&mut self) {
        for at in (0..self.fetching.len()).rev() {
            let it = self.fetching[at].clone();
            let Some(thread) = self.state.threads.get(&it.thread) else {
                self.fetching.remove(at);
                continue;
            };
            if thread.gone.is_some() {
                self.fetching.remove(at);
                continue;
            }
            let (place, stage) = self.fetch_step(&it);
            if stage == Stage::Ready && self.open == Some(it.thread) && self.handing.is_none() {
                self.fetching.remove(at);
                self.hand_over_to(it.thread, Some(self.address_of(&place).into()));
                continue;
            }
            if stage == Stage::Ready && it.stage != Stage::Ready && self.open != Some(it.thread) {
                let texts = self.texts(self.language.as_deref());
                let name = self.name_of_place(&place, texts);
                let title = self.state.threads.get(&it.thread).map(|it| it.title.clone());
                self.say(texts.fetch_ready.replacen("{}", &name, 1), title, Tone::Good);
            }
            let now = (self.clock)();
            let renews = || self.others.get(&self.address_of(&place)).is_some_and(|it| it.renewal.is_some());
            let begins = stage != it.stage || (stage == Stage::Joining && renews());
            if let Some(kept) = self.fetching.get_mut(at) {
                kept.since = if begins { now } else { kept.since };
                (kept.place, kept.stage) = (place, stage);
            }
        }
    }

    fn fetch_step(&mut self, it: &Fetching) -> (Place, Stage) {
        let texts = self.texts(self.language.as_deref());
        let stays = (it.place.clone(), it.stage.clone());
        let id = it.place.machine().to_owned();
        if matches!(it.stage, Stage::Ready | Stage::Failed(_) | Stage::Looking | Stage::Installing) {
            return stays;
        }
        if it.stage == Stage::Joining {
            let stage = self.joined(&self.address_of(&it.place));
            let over = (self.clock)().saturating_sub(it.since) >= JOINING;
            let renews = self.others.get(&self.address_of(&it.place)).is_some_and(|it| it.renewal.is_some());
            if stage == Stage::Joining && over && !renews {
                return (it.place.clone(), Stage::Failed(texts.fetch_silent.into()));
            }
            return (it.place.clone(), stage);
        }
        let failed = |why: &str| (it.place.clone(), Stage::Failed(why.to_owned()));
        let Some(now) = self.host(&None, &id) else { return failed(texts.fetch_gone) };
        // Something else may be going on there, and then this waits for its end.
        if now.doing.is_some() || self.is_host_busy(&None, &id, None) {
            return stays;
        }
        let Some(seen) = &now.seen else { return stays };
        if seen.answers != Answers::Yes {
            if it.stage != Stage::Begun {
                return stays;
            }
            if now.machine.wake.is_none() {
                return failed(texts.host_offline);
            }
            self.act_on_host(None, &id, MachineAct::Wake);
            return (it.place.clone(), Stage::Waking);
        }
        match (&it.place, &it.stage) {
            (Place::Template(_, template), Stage::Making { before }) => {
                if self.is_host_busy(&None, &id, Some("+")) || self.hosts.asking.is_some() {
                    return stays;
                }
                let of = |vm: &&MachineVm| {
                    vm.copy.as_ref().is_some_and(|it| it.template == *template) && !before.contains(&vm.id)
                };
                let Some(vm) = now.machine.vms.iter().find(|it| of(it)).map(|it| it.id.clone()) else {
                    return failed(texts.fetch_none);
                };
                let place = Place::Vm(id, vm);
                self.look_at_place(&place);
                (place, Stage::Looking)
            }
            (Place::Template(_, template), _) => {
                // Two at once could not be told apart afterwards.
                if self.is_host_busy(&None, &id, Some("+")) {
                    return stays;
                }
                let before = now.machine.vms.iter().map(|it| it.id.clone()).collect();
                let (name, memory, cpus) = (None, None, None);
                let copy = MachineAct::Copy { template: template.clone(), name, memory, cpus, share: false };
                self.act_on_host(None, &id, copy);
                (it.place.clone(), Stage::Making { before })
            }
            (Place::Vm(_, vm), stage) => {
                let busy = now.vms_doing.contains_key(vm) || self.is_host_busy(&None, &id, Some(vm));
                if busy || self.hosts.asking.is_some() {
                    return stays;
                }
                if !now.machine.vms.iter().any(|it| it.id == *vm) {
                    return failed(texts.fetch_gone);
                }
                match runs(now, vm) {
                    VmRuns::Running => {
                        self.look_at_place(&it.place);
                        (it.place.clone(), Stage::Looking)
                    }
                    VmRuns::Unknown | VmRuns::Stopping => stays,
                    // The daemon counts it as starting until it is up, so it went off again.
                    _ if *stage == Stage::Starting => failed(texts.fetch_went_off),
                    _ => {
                        let start = MachineAct::Vm { vm: vm.clone(), act: VmPower::Start };
                        self.act_on_host(None, &id, start);
                        (it.place.clone(), Stage::Starting)
                    }
                }
            }
            (Place::Machine(_), _) => {
                self.look_at_place(&it.place);
                (it.place.clone(), Stage::Looking)
            }
        }
    }

    fn look_at_place(&self, place: &Place) {
        if let Some((link, host)) = self.link.as_ref().zip(Host::parse(&self.address_of(place))) {
            link.look(host, STARTING);
        }
    }

    /// How far an environment is that was just added. Nothing works in it yet, so an old daemon is replaced first.
    fn joined(&mut self, address: &str) -> Stage {
        let texts = self.texts(self.language.as_deref());
        let Some(other) = self.others.get(address) else {
            return Stage::Failed(texts.fetch_gone.into());
        };
        match &other.renewal {
            Some(Renewal::Failed(why)) => return Stage::Failed(why.clone()),
            Some(_) => return Stage::Joining,
            None => {}
        }
        if other.reach != Reach::Connected || other.accounts.is_empty() {
            return Stage::Joining;
        }
        let key = other.address.clone();
        if self.behind(address).is_some() && self.working_on(address) + self.terminals_on(address) == 0 {
            self.renew_at(&key);
            return Stage::Joining;
        }
        Stage::Ready
    }

    fn fetches(&mut self, address: &str) -> Option<&mut Fetching> {
        let at = self.fetching.iter().position(|it| {
            matches!(it.stage, Stage::Looking | Stage::Installing) && self.address_of(&it.place) == address
        })?;
        self.fetching.get_mut(at)
    }

    /// What was found where a thread is to go. `false` if nobody waits for it.
    pub(crate) fn place_looked(&mut self, host: &Host, result: &Result<Found, Trouble>) -> bool {
        let texts = self.texts(self.language.as_deref());
        let (address, now) = (host.to_string(), (self.clock)());
        if self.fetches(&address).is_none() {
            return false;
        }
        let stage = match result {
            Err(trouble) => Stage::Failed(said_trouble(trouble, texts).to_owned()),
            Ok(found) if found.daemon.is_some() => {
                match self.others.get(&address).map(|it| (it.reach.clone(), it.address.clone())) {
                    None => {
                        self.first_within(host);
                        self.join(vec![address.clone()]);
                    }
                    Some((Reach::Connected, _)) => {}
                    // It would only be tried again after a while.
                    Some((_, known)) => {
                        self.switch_environment(&known, false);
                        self.switch_environment(&known, true);
                    }
                }
                Stage::Joining
            }
            Ok(found) => match (program_for(found), &self.link) {
                (Some(program), Some(link)) => {
                    link.install(host.clone(), program);
                    Stage::Installing
                }
                _ => Stage::Failed(texts.machine_by_hand.into()),
            },
        };
        if let Some(it) = self.fetches(&address) {
            (it.stage, it.since) = (stage, now);
        }
        true
    }

    /// Something that was pressed for a thread did not work. `false` if nobody waits for it.
    pub(crate) fn fetch_failed(&mut self, at: &str, failure: &Failure) -> bool {
        let why = said(failure, self.texts(self.language.as_deref()));
        let (machine, vm) = at.split_once('/').map_or((at, None), |(it, vm)| (it, Some(vm)));
        let asked = |it: &Fetching| {
            it.place.machine() == machine
                && match (&it.stage, &it.place) {
                    (Stage::Waking, _) => vm.is_none(),
                    (Stage::Making { .. }, _) => vm == Some("+"),
                    (Stage::Starting, Place::Vm(_, own)) => vm == Some(own.as_str()),
                    _ => false,
                }
        };
        let mut any = false;
        for it in self.fetching.iter_mut().filter(|it| asked(it)) {
            (it.stage, any) = (Stage::Failed(why.clone()), true);
        }
        any
    }

    fn fetch_again(&mut self, thread: ThreadId) {
        if let Some(it) = self.fetching.iter_mut().find(|it| it.thread == thread) {
            it.stage = Stage::Begun;
        }
        self.fetch_on();
    }
}

/// Whether somebody could sign in there at all.
fn can_be_entered(vm: &MachineVm) -> bool {
    vm.guest.is_some() && vm.copy.as_ref().is_none_or(|it| it.ready)
}

fn runs(now: &MachineNow, vm: &str) -> VmRuns {
    let seen = now.seen.iter().flat_map(|it| &it.vms).find(|it| it.id.as_deref() == Some(vm));
    seen.map(|it| it.runs).unwrap_or_default()
}

/// How far the place is that the open thread is to go to.
pub(super) fn note(app: &App, look: &Look) -> Option<Note> {
    let (thread, texts) = (app.open?, look.texts);
    let it = app.fetching.iter().find(|it| it.thread == thread)?;
    let words = match &it.stage {
        Stage::Begun | Stage::Starting => texts.fetch_starting,
        Stage::Waking => texts.fetch_waking,
        Stage::Making { .. } => texts.fetch_making,
        Stage::Looking | Stage::Joining => texts.fetch_joining,
        Stage::Installing => texts.fetch_installing,
        Stage::Ready => texts.fetch_ready,
        Stage::Failed(_) => texts.fetch_failed,
    };
    // Until it is woken, all else waits for the machine.
    let place = match &it.stage {
        Stage::Waking => Place::Machine(it.place.machine().to_owned()),
        _ => it.place.clone(),
    };
    let said = words.replacen("{}", &app.name_of_place(&place, texts), 1);
    let stop =
        act(look, "stop-fetching", texts.cancel).on_press(move |app: &mut App| app.stop_fetching(thread));
    Some(match &it.stage {
        Stage::Failed(why) => {
            let again = act(look, "fetch-again", texts.try_again)
                .on_press(move |app: &mut App| app.fetch_again(thread));
            Note::new("fetching", warning(look), said).detail(why.clone()).acts(vec![stop, again])
        }
        _ => Note::new("fetching", plain(look, &icons::HAND_OVER), said)
            .detail(texts.fetch_meanwhile)
            .acts(vec![stop]),
    })
}

/// Where a thread is now.
pub(super) fn from(app: &App, thread: ThreadId) -> Home {
    app.home_of(Thing::Thread(thread))
}
