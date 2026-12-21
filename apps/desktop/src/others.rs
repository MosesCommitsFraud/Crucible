//! Other computers: how one is added, and which threads and projects belong to which.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, PoisonError};

use crucible_client::ssh::{Found, Host, Keys, Trouble, program_for};
use crucible_client::{Route, Update};
use crucible_core::State;
use crucible_kit::{Look, Texts, button, icon_button, working};
use crucible_proto::{
    Account, Event, Failure, Folder, Overview, ProjectId, Terminal, TerminalId, TerminalPlace, Thread,
    ThreadId,
};
use crucible_theme::{font, icons, size};
use rune::{Cursor, El, ScrollSpec, TextEdit, Tx, col, el, icon, row, spacer, text};
use rune_kit::{Dialog, TextInput};

use crate::app::App;
use crate::confirm::Confirm;
use crate::reason;
use crate::settings::{group, led, line};
use crate::storage::bytes;

const FIELD: &str = "machine-address";

/// Something that belongs to one computer. Their ids are unique everywhere.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Thing {
    Project(ProjectId),
    Thread(ThreadId),
    Terminal(TerminalId),
}

impl Thing {
    pub fn at(place: TerminalPlace) -> Option<Self> {
        match place {
            TerminalPlace::Thread { thread } => Some(Self::Thread(thread)),
            TerminalPlace::Project { project } => Some(Self::Project(project)),
            TerminalPlace::Machine => None,
        }
    }
}

/// On which other computer something is, by that one's address. What is not in it is on this one.
#[derive(Clone, Default)]
pub struct Homes(Arc<Mutex<BTreeMap<Thing, Arc<str>>>>);

impl Homes {
    pub fn of(&self, thing: Thing) -> Option<Arc<str>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner).get(&thing).cloned()
    }

    pub fn put(&self, thing: Thing, address: &Arc<str>) {
        self.0.lock().unwrap_or_else(PoisonError::into_inner).insert(thing, address.clone());
    }

    fn forget(&self, address: &str) {
        self.0.lock().unwrap_or_else(PoisonError::into_inner).retain(|_, it| **it != *address);
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub enum Reach {
    #[default]
    Connecting,
    Connected,
    /// And what was said about it.
    Lost(String),
}

pub struct Other {
    pub address: Arc<str>,
    pub reach: Reach,
    pub accounts: Vec<Account>,
    pub version: Option<String>,
    /// How busy it is, as it said last. Kept while it cannot be reached, for the addresses that wake it.
    pub load: Option<crucible_proto::Load>,
}

#[derive(Default)]
pub struct Others {
    pub all: Vec<Other>,
    pub homes: Homes,
    pub joining: Option<Joining>,
    pub browsing: Option<Browsing>,
    removing: Option<Arc<str>>,
    /// The computer to shut down, and whether it starts again.
    pub powering: Option<(Arc<str>, bool)>,
    /// What this computer's daemon was told of them last.
    told: Option<Vec<crucible_proto::OtherMachine>>,
}

impl Others {
    pub fn forget_told(&mut self) {
        self.told = None;
    }
}

/// A computer that is being added.
pub struct Joining {
    pub said: TextEdit,
    pub step: Step,
}

pub enum Step {
    /// The user writes its address. With `true` that was none.
    Asking(bool),
    Looking,
    /// Its key has to be confirmed.
    Unknown(Keys),
    /// Something is missing there, or worth knowing before.
    Found(Found),
    Installing,
    Failed(Trouble),
}

/// The folders of another computer, to pick a project from.
pub struct Browsing {
    pub address: Arc<str>,
    pub asked: String,
    pub folder: Option<Result<Folder, Failure>>,
}

impl Others {
    fn get(&self, address: &str) -> Option<&Other> {
        self.all.iter().find(|it| *it.address == *address)
    }

    fn get_mut(&mut self, address: &str) -> Option<&mut Other> {
        self.all.iter_mut().find(|it| *it.address == *address)
    }
}

impl App {
    /// The other computer that what is in front of the user belongs to, if it is another one.
    pub fn elsewhere(&self) -> Option<&Other> {
        let thing = self.open.map(Thing::Thread).or_else(|| self.project().map(Thing::Project))?;
        self.others.get(&self.others.homes.of(thing)?)
    }

    /// The agents of the computer that what is in front of the user belongs to.
    pub fn accounts_here(&self) -> &[Account] {
        self.elsewhere().map_or(&self.accounts, |it| &it.accounts)
    }

    pub fn account_of(&self, thread: &Thread) -> Option<&Account> {
        let other = self.others.homes.of(Thing::Thread(thread.id)).and_then(|it| self.others.get(&it));
        let accounts = other.map_or(&self.accounts, |it| &it.accounts);
        accounts.iter().find(|it| it.id == thread.account)
    }

    /// The address of the other computer that something is on.
    pub fn machine_of(&self, thing: Thing) -> Option<&str> {
        self.others.get(&self.others.homes.of(thing)?).map(|it| &*it.address)
    }

    /// Connects to the computers of last time.
    /// Tells this computer's daemon about the other computers when that changed, so that its agents know them.
    pub fn tell_of_others(&mut self) {
        let Some(link) = &self.link else { return };
        let now: Vec<crucible_proto::OtherMachine> = self
            .others
            .all
            .iter()
            .map(|it| crucible_proto::OtherMachine {
                address: it.address.to_string(),
                connected: it.reach == Reach::Connected,
                system: it.load.as_ref().map(|it| it.system.clone()),
                version: it.version.clone(),
                trouble: match &it.reach {
                    Reach::Lost(said) => Some(said.clone()),
                    _ => None,
                },
            })
            .collect();
        if self.others.told.as_ref() != Some(&now) {
            link.other_machines(now.clone());
            self.others.told = Some(now);
        }
    }

    pub fn join(&mut self, addresses: Vec<String>) {
        for host in addresses.iter().filter_map(|it| Host::parse(it)) {
            let known = self.link.as_ref().map(|it| it.known_hosts().to_owned());
            self.join_by(&host.to_string(), host.route(&known.unwrap_or_default()));
        }
    }

    pub fn join_by(&mut self, address: &str, route: Route) {
        if self.others.get(address).is_some() {
            return;
        }
        let address: Arc<str> = address.into();
        if let Some(link) = &self.link {
            link.join(&address, route);
        }
        let (reach, accounts) = (Reach::default(), Vec::new());
        self.others.all.push(Other { address, reach, accounts, version: None, load: None });
    }

    fn leave_machine(&mut self) {
        let Some(address) = self.others.removing.take() else { return };
        if let Some(link) = &self.link {
            link.leave(&address);
        }
        self.take_over(Some(&address), Overview::default());
        self.terminals_of(Some(&address), Vec::new());
        self.others.homes.forget(&address);
        self.others.all.retain(|it| it.address != address);
        if self.open.is_some_and(|it| !self.state.threads.contains_key(&it)) {
            self.new_thread(None);
        }
    }

    /// Everything that belongs to a computer is replaced, `None` for this one. The rest stays.
    pub fn take_over(&mut self, of: Option<&Arc<str>>, overview: Overview) {
        let homes = &self.others.homes;
        let old = std::mem::take(&mut self.state);
        let mut next = State::new(overview);
        if let Some(address) = of {
            // How long things are kept is each computer's own.
            next.terms = old.terms;
            next.projects.keys().for_each(|it| homes.put(Thing::Project(*it), address));
            next.threads.keys().for_each(|it| homes.put(Thing::Thread(*it), address));
        }
        let stays = |it: Thing| homes.of(it).as_ref() != of;
        let of_thread = |it: ThreadId| stays(Thing::Thread(it));
        next.projects.extend(old.projects.into_iter().filter(|it| stays(Thing::Project(it.0))));
        next.threads.extend(old.threads.into_iter().filter(|it| of_thread(it.0)));
        next.turns.extend(old.turns.into_iter().filter(|it| of_thread(it.0)));
        next.requests.extend(old.requests.into_iter().filter(|it| of_thread(it.1.thread)));
        next.open_items.extend(old.open_items.into_iter().filter(|it| of_thread(it.1.thread)));
        self.state = next;
    }

    /// The list of one computer, which leaves those of the others as they are.
    pub fn terminals_of(&mut self, of: Option<&Arc<str>>, listed: Vec<Terminal>) {
        let homes = &self.others.homes;
        if let Some(address) = of {
            listed.iter().for_each(|it| homes.put(Thing::Terminal(it.id), address));
        }
        let others = self.terminals.iter().filter(|it| homes.of(Thing::Terminal(it.id)).as_ref() != of);
        let all = others.cloned().chain(listed).collect();
        self.terminals_changed(all);
    }

    /// What another computer's daemon says.
    pub fn hear_other(&mut self, address: &Arc<str>, update: Update) {
        let Some(other) = self.others.get_mut(address) else { return };
        match update {
            Update::Met { version, .. } => other.version = Some(version),
            Update::Broken(broken) => other.reach = Reach::Lost(broken.detail),
            Update::Disconnected { reason } => other.reach = Reach::Lost(reason),
            Update::Terminals { terminals } => self.terminals_of(Some(address), terminals),
            Update::Resumed => {
                other.reach = Reach::Connected;
                self.ask_accounts_of(address);
                self.resumed(Some(address));
            }
            Update::Snapshot { overview, .. } => {
                other.reach = Reach::Connected;
                self.take_over(Some(address), overview);
                self.ask_accounts_of(address);
                self.refreshed(Some(address));
            }
            Update::Event { seq, event } => {
                match &event {
                    // How long things are kept is each computer's own.
                    Event::Terms(_) => return,
                    Event::Project(it) => self.others.homes.put(Thing::Project(it.id), address),
                    Event::Thread(it) => self.others.homes.put(Thing::Thread(it.id), address),
                    _ => {}
                }
                self.happened(seq, event);
            }
        }
    }

    fn ask_accounts_of(&self, address: &str) {
        if let Some(link) = &self.link {
            link.accounts_of(address);
            link.load_of(address);
        }
    }

    /// Asks every computer that can be reached how busy it is.
    pub fn ask_loads(&self) {
        let reached = self.others.all.iter().filter(|it| it.reach == Reach::Connected);
        if let Some(link) = &self.link {
            reached.for_each(|it| link.load_of(&it.address));
        }
    }

    /// The addresses that wake the computer, if it cannot be reached.
    pub fn wakeable(other: &Other) -> Option<&[String]> {
        let cards = &other.load.as_ref()?.wake;
        (matches!(other.reach, Reach::Lost(_)) && !cards.is_empty()).then_some(cards.as_slice())
    }

    /// How many agents work on that computer now.
    pub fn working_on(&self, address: &str) -> usize {
        let threads = self.state.threads.values();
        let there =
            threads.filter(|it| self.others.homes.of(Thing::Thread(it.id)).as_deref() == Some(address));
        there
            .filter(|it| matches!(crate::overview::status(self, it), crate::overview::Status::Working(_)))
            .count()
    }

    fn power(&mut self) {
        let Some((address, restart)) = self.others.powering.take() else { return };
        if let Some(link) = &self.link {
            link.power(&address, restart);
        }
    }

    /// Shown as connecting at once. The connection says by itself when it is back, or that it is not.
    pub fn wake(&mut self, address: &str) {
        let Some(other) = self.others.get_mut(address) else { return };
        let Some(cards) = App::wakeable(other).map(<[String]>::to_vec) else { return };
        other.reach = Reach::Connecting;
        if let Some(link) = &self.link {
            link.wake(address, cards);
        }
    }

    pub fn load_known_of(&mut self, address: &str, load: Option<crucible_proto::Load>) {
        if let Some(other) = self.others.get_mut(address)
            && load.is_some()
        {
            other.load = load;
        }
    }

    pub fn accounts_known_of(&mut self, address: &str, accounts: Vec<Account>) {
        if let Some(other) = self.others.get_mut(address) {
            other.accounts = accounts;
        }
    }

    fn add_machine(&mut self, tx: &mut Tx) {
        self.join_written(String::new(), tx);
    }

    /// Opens the question for the address with `said` written in it already.
    pub fn join_written(&mut self, said: String, tx: &mut Tx) {
        self.page = Some(crate::settings::Page::Environments);
        self.others.joining = Some(Joining { said: TextEdit::new(said), step: Step::Asking(false) });
        tx.focus_when_shown(FIELD, false);
    }

    /// The address that is being added, as long as nobody changed their mind.
    fn joins(&self) -> Option<Host> {
        Host::parse(&self.others.joining.as_ref()?.said.text)
    }

    fn look_at_machine(&mut self) {
        let host = self.joins();
        let (Some(joining), Some(link)) = (&mut self.others.joining, &self.link) else { return };
        joining.step = match host {
            Some(host) => {
                link.look(host);
                Step::Looking
            }
            None => Step::Asking(true),
        };
    }

    pub fn looked(&mut self, host: &Host, result: Result<Found, Trouble>) {
        if self.joins().as_ref() != Some(host) {
            return;
        }
        let step = match result {
            Ok(found) if found.daemon.is_some() && !found.root && !found.ends => {
                return self.join_now();
            }
            Ok(found) => Step::Found(found),
            Err(Trouble::Unknown) => {
                if let Some(link) = &self.link {
                    link.keys(host.clone());
                }
                Step::Looking
            }
            Err(trouble) => Step::Failed(trouble),
        };
        self.join_goes_on(step);
    }

    pub fn keys_known(&mut self, host: &Host, result: Result<Keys, Trouble>) {
        if self.joins().as_ref() == Some(host) {
            self.join_goes_on(result.map_or_else(Step::Failed, Step::Unknown));
        }
    }

    fn join_goes_on(&mut self, step: Step) {
        if let Some(joining) = &mut self.others.joining {
            joining.step = step;
        }
    }

    fn join_now(&mut self) {
        if let Some(host) = self.joins() {
            self.others.joining = None;
            self.join(vec![host.to_string()]);
        }
    }

    /// The key is the one the user compared. What the computer brings along comes next.
    fn trust_machine(&mut self) {
        let (Some(host), Some(link)) = (self.joins(), &self.link) else { return };
        let Some(joining) = &mut self.others.joining else { return };
        if let Step::Unknown(keys) = std::mem::replace(&mut joining.step, Step::Looking) {
            link.trust(host, keys);
        }
    }

    fn install_there(&mut self) {
        let (Some(host), Some(link)) = (self.joins(), &self.link) else { return };
        let Some(joining) = &mut self.others.joining else { return };
        if let Step::Found(found) = &joining.step
            && let Some(program) = program_for(found)
        {
            link.install(host, program);
            joining.step = Step::Installing;
        }
    }

    pub fn browse(&mut self, address: Arc<str>, path: String) {
        if let Some(link) = &self.link {
            link.folder(&address, path.clone());
            let folder = self.others.browsing.take().and_then(|it| it.folder);
            self.others.browsing = Some(Browsing { address, asked: path, folder });
        }
    }

    pub fn folder_known(&mut self, path: &str, result: Result<Folder, Failure>) {
        if let Some(browsing) = self.others.browsing.as_mut().filter(|it| it.asked == path) {
            browsing.folder = Some(result);
        }
    }

    fn take_folder(&mut self) {
        let Some(Browsing { address, folder: Some(Ok(folder)), .. }) = self.others.browsing.take() else {
            return;
        };
        self.add_project_at(&folder.path, Some(&address));
    }
}

/// Whether a computer answers, in a few words.
fn reached(other: &Other, texts: &Texts) -> String {
    match &other.reach {
        Reach::Connecting => texts.machine_connecting.to_owned(),
        Reach::Connected => match &other.version {
            Some(version) => format!("{} · {} {version}", texts.connected, texts.version),
            None => texts.connected.to_owned(),
        },
        Reach::Lost(why) => format!("{}: {}", texts.machine_lost, why.lines().last().unwrap_or_default()),
    }
}

/// Says that what is in front of the user cannot go on at the moment.
pub fn missing(app: &App, texts: &Texts) -> Option<String> {
    let other = app.elsewhere().filter(|it| it.reach != Reach::Connected)?;
    Some(format!("{}: {}", other.address, reached(other, texts)))
}

pub fn settings(app: &App, look: &Look) -> El {
    let (theme, texts) = (&look.theme, look.texts);
    let known = app.others.all.iter().enumerate().map(|(at, it)| {
        let address = it.address.clone();
        let remove = icon_button(look, &icons::X, texts.remove_machine).key("remove").on_press(
            move |app: &mut App| {
                app.others.removing = Some(address.clone());
            },
        );
        let color = if it.reach == Reach::Connected { theme.accent } else { theme.muted };
        let sign = icon(&icons::SERVER, 18.0).key("sign").color(color).a11y_hidden();
        let about = line(look, &it.address, Some(&reached(it, texts)));
        let busy = (it.reach == Reach::Connecting).then(|| working(look, theme.muted));
        let wake = App::wakeable(it).map(|_| {
            let address = it.address.clone();
            button(look, texts.wake_machine, false, true, move |app: &mut App| app.wake(&address))
                .key("wake")
                .help(texts.wake_machine_detail)
        });
        let power = |sign: &'static rune::Icon, says: &'static str, restart: bool| {
            let address = it.address.clone();
            icon_button(look, sign, says)
                .key(if restart { "restart" } else { "shut-down" })
                .on_press(move |app: &mut App| app.others.powering = Some((address.clone(), restart)))
        };
        let powers = (it.reach == Reach::Connected).then(|| {
            [
                power(&icons::REFRESH, texts.restart_machine, true),
                power(&icons::POWER, texts.shut_down_machine, false),
            ]
        });
        let row = led(
            sign,
            about.children(busy).children(wake).children(powers.into_iter().flatten()).child(remove),
        )
        .key(format!("machine-{at}"));
        // How busy it was is no longer true while it cannot be reached. How it is woken still is.
        let load = it.load.as_ref().and_then(|load| {
            let below = el().key("none").size(18.0, 18.0);
            let about = match App::wakeable(it) {
                _ if it.reach == Reach::Connected => crate::machine::busy(load, look),
                Some(cards) => {
                    line(look, &load.system, Some(&texts.woken_by.replacen("{}", &cards.join(", "), 1)))
                }
                None => return None,
            };
            Some(led(below, about).key(format!("load-{at}")))
        });
        std::iter::once(row).chain(load)
    });
    let add = button(look, texts.add, false, app.link.is_some(), App::add_machine).key("more");
    let add = line(look, texts.add_machine, Some(texts.add_machine_detail)).key("add").child(add);
    group(look, "others", Some(texts.other_machines), known.flatten().chain([add]).collect())
}

pub fn dialogs(app: &App, look: &Look, layer: &mut Vec<El>) {
    let texts = look.texts;
    if let Some(joining) = &app.others.joining {
        join(joining, look, layer);
    }
    if let Some(browsing) = &app.others.browsing {
        browse(browsing, look, layer);
    }
    if let Some((address, restart)) = &app.others.powering {
        let working = app.working_on(address);
        let warning = (working > 0).then(|| {
            text((texts.turns_broken_off)(working))
                .key("working")
                .font(font::UI)
                .color(look.theme.error)
                .wrap()
        });
        let says = if *restart { texts.restart_machine } else { texts.shut_down_machine };
        Confirm {
            key: "power-machine",
            title: &format!("{says}: {address}"),
            why: if *restart { texts.restart_why } else { texts.shut_down_why },
            lines: warning.into_iter().collect(),
            cancel: (texts.cancel, |app: &mut App| app.others.powering = None),
            act: Some((says, App::power)),
            harmless: working == 0,
        }
        .show(look, layer);
    }
    if let Some(address) = &app.others.removing {
        Confirm {
            key: "remove-machine",
            title: &format!("{}: {address}", texts.remove_machine),
            why: texts.remove_machine_why,
            lines: Vec::new(),
            cancel: (texts.cancel, |app: &mut App| app.others.removing = None),
            act: Some((texts.remove, App::leave_machine)),
            harmless: true,
        }
        .show(look, layer);
    }
}

/// What a button says and does.
type Act = (&'static str, fn(&mut App));

/// What is said about the step, and what can be done now.
fn step(step: &Step, look: &Look) -> (Vec<El>, Option<Act>) {
    let (theme, texts) = (&look.theme, look.texts);
    let said = |key: &str, it: &str| text(it.to_owned()).key(key).font(font::UI).color(theme.muted).wrap();
    let busy = |it: &str| {
        let wheel = working(look, theme.muted);
        row()
            .key("busy")
            .gap(8.0)
            .center_y()
            .child(wheel)
            .child(said("said", it))
            .live_region(rune::LiveRegion::Polite)
    };
    let again: Option<Act> = Some((texts.check_again, App::look_at_machine));
    match step {
        Step::Asking(wrong) => {
            let wrong = wrong.then(|| said("wrong", texts.machine_address_wrong).color(theme.error));
            let how = said("how", texts.machine_how);
            (vec![how].into_iter().chain(wrong).collect(), Some((texts.connect, App::look_at_machine)))
        }
        Step::Looking => (vec![busy(texts.machine_looking)], None),
        Step::Installing => (vec![busy(texts.machine_installing)], None),
        Step::Unknown(keys) => {
            let prints = keys.prints.iter().enumerate().map(|(at, it)| {
                let print = text(it.clone()).key(format!("print-{at}")).font(font::CODE).color(theme.text);
                print.wrap().wrap_anywhere().selectable(true)
            });
            let all = vec![said("why", texts.machine_key_why)].into_iter().chain(prints).collect();
            (all, Some((texts.machine_trust, App::trust_machine)))
        }
        Step::Found(found) => {
            let free = found.free.map(|it| texts.machine_free.replacen("{}", &bytes(it, texts), 1));
            let about = format!("{} {}", found.system, found.machine);
            let about = std::iter::once(about).chain(free).collect::<Vec<_>>().join(" · ");
            let mut all = vec![said("about", &about).color(theme.text)];
            all.extend(found.root.then(|| said("root", texts.machine_root).color(theme.attention)));
            all.extend(found.ends.then(|| said("ends", texts.machine_ends).color(theme.attention)));
            if found.daemon.is_some() {
                return (all, Some((texts.connect, App::join_now)));
            }
            if program_for(found).is_some() {
                all.push(said("install", texts.machine_install_why));
                return (all, Some((texts.machine_install, App::install_there)));
            }
            all.push(said("by-hand", texts.machine_by_hand));
            (all, again)
        }
        Step::Failed(trouble) => {
            let why = match trouble {
                Trouble::NoSsh => texts.machine_no_ssh,
                Trouble::Unknown => texts.machine_key_far,
                Trouble::Changed => texts.machine_key_changed,
                Trouble::Denied => texts.machine_denied,
                Trouble::Other(said) => said,
            };
            (vec![said("trouble", why).color(theme.text).wrap_anywhere().role("alert")], again)
        }
    }
}

fn join(joining: &Joining, look: &Look, layer: &mut Vec<El>) {
    let texts = look.texts;
    let close = |app: &mut App| app.others.joining = None;
    let field = TextInput::new(&joining.said)
        .label(texts.machine_address)
        .placeholder(texts.machine_address)
        .width(None)
        .on_edit(|app: &mut App| match &mut app.others.joining {
            Some(joining) => {
                // What was found out is about another address.
                joining.step = Step::Asking(false);
                &mut joining.said
            }
            None => &mut app.list.search,
        })
        .on_submit(|app: &mut App, _| app.look_at_machine())
        .build(&look.theme.kit)
        .key(FIELD);
    let (said, act) = step(&joining.step, look);
    let ready = !joining.said.text.trim().is_empty();
    let buttons = row()
        .key("buttons")
        .w_full()
        .gap(8.0)
        .child(spacer())
        .child(button(look, texts.cancel, false, true, close).key("cancel"))
        .children(act.map(|(name, act)| button(look, name, true, ready, act).key("act")));
    Dialog::new("join", texts.add_machine)
        .layer_margin(size::DIALOG_MARGIN)
        .open(true)
        .width(480.0)
        .fit()
        .body_padded(true)
        .on_close(close)
        .child(
            col()
                .w_full()
                .gap(16.0)
                .child(field)
                .child(col().key("step").w_full().gap(8.0).children(said))
                .child(buttons),
        )
        .build(&look.theme.kit, layer);
}

fn browse(browsing: &Browsing, look: &Look, layer: &mut Vec<El>) {
    let (theme, texts) = (&look.theme, look.texts);
    let close = |app: &mut App| app.others.browsing = None;
    let entry = |key: String, sign, name: &str, path: String| {
        let address = browsing.address.clone();
        row()
            .key(key)
            .w_full()
            .h(size::ROW)
            .px(10.0)
            .gap(8.0)
            .center_y()
            .radius(size::CONTROL_RADIUS)
            .hover(theme.raised)
            .cursor(Cursor::Pointer)
            .role("button")
            .label(name.to_owned())
            .focusable(true)
            .child(icon(sign, size::ICON).color(theme.muted).a11y_hidden())
            .child(text(name.to_owned()).font(font::UI).color(theme.text).truncate().shrink())
            .on_press(move |app: &mut App| app.browse(address.clone(), path.clone()))
    };
    let said = |it: &str| text(it.to_owned()).key("said").font(font::UI).color(theme.muted).wrap().px(10.0);
    let (path, rows) = match &browsing.folder {
        None => ("", vec![row().key("busy").px(10.0).child(working(look, theme.muted))]),
        Some(Err(failure)) => ("", vec![said(&reason::said(failure, texts))]),
        Some(Ok(folder)) => {
            let up = folder
                .above
                .iter()
                .map(|it| entry("above".into(), &icons::ARROW_UP, texts.folder_above, it.clone()));
            let inside =
                folder.folders.iter().enumerate().map(|(at, it)| {
                    entry(format!("folder-{at}"), &icons::FOLDER, it, below(&folder.path, it))
                });
            let none = folder.folders.is_empty().then(|| said(texts.no_folders));
            (folder.path.as_str(), up.chain(inside).chain(none).collect())
        }
    };
    let there = !path.is_empty();
    let buttons = row()
        .key("buttons")
        .w_full()
        .gap(8.0)
        .child(spacer())
        .child(button(look, texts.cancel, false, true, close).key("cancel"))
        .child(button(look, texts.add, true, there, App::take_folder).key("act"));
    let place =
        text(path.to_owned()).key("path").font(font::UI_MEDIUM).color(theme.text).wrap().wrap_anywhere();
    let list = col().key("folders").w_full().h(300.0).gap(1.0).scroll(ScrollSpec::default()).children(rows);
    Dialog::new("browse", texts.project_on.replacen("{}", &browsing.address, 1))
        .layer_margin(size::DIALOG_MARGIN)
        .open(true)
        .width(480.0)
        .fit()
        .body_padded(true)
        .on_close(close)
        .child(col().w_full().gap(12.0).child(place).child(list).child(buttons))
        .build(&theme.kit, layer);
}

/// As the other computer writes paths, which may be of another system.
fn below(path: &str, name: &str) -> String {
    let sign = if path.contains('\\') { '\\' } else { '/' };
    format!("{}{sign}{name}", path.trim_end_matches(sign))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paths_are_written_as_the_other_computer_does() {
        assert_eq!(below("/srv", "code"), "/srv/code");
        assert_eq!(below("/", "srv"), "/srv");
        assert_eq!(below(r"C:\", "code"), r"C:\code");
        assert_eq!(below(r"C:\code", "app"), r"C:\code\app");
    }
}
