//! Other computers: how one is added, and which threads and projects belong to which.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, PoisonError};

use crucible_client::ssh::{Found, Host, Keys, Trouble, program_for};
use crucible_client::{Route, Update};
use crucible_core::State;
use crucible_kit::{Look, button, working};
use crucible_proto::{
    Account, Event, Failure, Folder, Overview, ProjectId, Terminal, TerminalId, TerminalPlace, Thread,
    ThreadId,
};
use crucible_theme::{font, icons, size};
use rune::{Cursor, El, ScrollSpec, TextEdit, Tx, col, icon, row, spacer, text};
use rune_kit::Dialog;

use crate::app::App;
use crate::environments::join;
use crate::reason;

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
    /// The user does not want it now.
    Off,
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
    pub removing: Option<Arc<str>>,
    /// The computer to shut down, and whether it starts again.
    pub powering: Option<(Arc<str>, bool)>,
}

/// A computer that is being added.
#[derive(Default)]
pub struct Joining {
    /// Its name, or a whole address.
    pub said: TextEdit,
    pub user: TextEdit,
    pub port: TextEdit,
    pub step: Step,
    /// The names the user's own SSH knows.
    pub names: Vec<String>,
}

impl Joining {
    /// What the three fields say together. What the name says itself counts more.
    pub fn address(&self) -> String {
        let said = self.said.text.trim();
        let (way, last) = said.rsplit_once(',').map_or(("", said), |(way, last)| (way, last.trim()));
        let user = Some(self.user.text.trim()).filter(|it| !it.is_empty() && !last.contains('@'));
        let port = Some(self.port.text.trim()).filter(|it| !it.is_empty() && !last.contains(':'));
        let mut address = if way.is_empty() { String::new() } else { format!("{way},") };
        address.extend(user.map(|it| format!("{it}@")));
        address.push_str(last);
        address.extend(port.map(|it| format!(":{it}")));
        address
    }
}

#[derive(Default)]
pub enum Step {
    /// The user writes its address.
    #[default]
    Asking,
    /// What was written is none.
    Wrong,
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
    pub fn get(&self, address: &str) -> Option<&Other> {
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
        let off = self.is_off(&address);
        if let Some(link) = self.link.as_ref().filter(|_| !off) {
            link.join(&address, route);
        }
        let reach = if off { Reach::Off } else { Reach::default() };
        self.others.all.push(Other { address, reach, accounts: Vec::new(), version: None, load: None });
    }

    pub fn reconnect(&mut self, address: &str) {
        let Some(other) = self.others.get_mut(address).filter(|it| it.reach == Reach::Off) else { return };
        other.reach = Reach::Connecting;
        let Some((link, host)) = self.link.as_ref().zip(Host::parse(address)) else { return };
        link.join(&other.address.clone(), host.route(link.known_hosts()));
    }

    pub fn leave_machine(&mut self) {
        let Some(address) = self.others.removing.take() else { return };
        self.disconnect(&address);
        self.others.all.retain(|it| it.address != address);
        // Added again it begins anew.
        self.change_own(&Some(address), |it| *it = Default::default());
    }

    /// Ends the connection. What is there leaves the window and goes on there.
    pub fn disconnect(&mut self, address: &Arc<str>) {
        if let Some(link) = &self.link {
            link.leave(address);
        }
        self.take_over(Some(address), Overview::default());
        self.terminals_of(Some(address), Vec::new());
        self.others.homes.forget(address);
        self.heard_terminals.remove(&Some(address.clone()));
        self.vms.known.remove(&Some(address.clone()));
        if let Some(other) = self.others.get_mut(address) {
            other.reach = Reach::Off;
        }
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
            // The rules of this one are those the user sees and sets.
            next.terms = old.terms;
            next.defaults = old.defaults;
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
        self.heard_terminals.insert(of.cloned());
        self.terminals_changed(all);
    }

    /// What another computer's daemon says.
    pub fn hear_other(&mut self, address: &Arc<str>, update: Update) {
        // What was on its way when it was switched off comes too late.
        let Some(other) = self.others.get_mut(address).filter(|it| it.reach != Reach::Off) else { return };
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
                    // Its rules are its own.
                    Event::Terms(_) | Event::Defaults(_) => return,
                    Event::Project(it) => self.others.homes.put(Thing::Project(it.id), address),
                    Event::Thread(it) => self.others.homes.put(Thing::Thread(it.id), address),
                    _ => {}
                }
                self.happened(seq, event);
            }
        }
    }

    fn ask_accounts_of(&mut self, address: &str) {
        self.ask_spent_of(Some(address));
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

    pub fn power(&mut self) {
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
        self.weighed(&Some(address.into()), load.as_ref());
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

    pub fn add_machine(&mut self, tx: &mut Tx) {
        self.join_written(String::new(), tx);
    }

    /// Opens the question for the address with `said` written in it already.
    pub fn join_written(&mut self, said: String, tx: &mut Tx) {
        let field = if said.is_empty() { join::NAME } else { join::USER };
        self.page = Some(crate::settings::Page::Environments);
        let names = crucible_client::ssh::names();
        self.others.joining = Some(Joining { said: TextEdit::new(said), names, ..Joining::default() });
        tx.focus_when_shown(field, false);
    }

    /// The address that is being added, as long as nobody changed their mind.
    fn joins(&self) -> Option<Host> {
        Host::parse(&self.others.joining.as_ref()?.address())
    }

    pub fn look_at_machine(&mut self) {
        let host = self.joins();
        let (Some(joining), Some(link)) = (&mut self.others.joining, &self.link) else { return };
        joining.step = match host {
            Some(host) => {
                link.look(host);
                Step::Looking
            }
            None => Step::Wrong,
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

    pub fn join_now(&mut self) {
        if let Some(host) = self.joins() {
            self.others.joining = None;
            self.join(vec![host.to_string()]);
        }
    }

    /// The key is the one the user compared. What the computer brings along comes next.
    pub fn trust_machine(&mut self) {
        let (Some(host), Some(link)) = (self.joins(), &self.link) else { return };
        let Some(joining) = &mut self.others.joining else { return };
        if let Step::Unknown(keys) = std::mem::replace(&mut joining.step, Step::Looking) {
            link.trust(host, keys);
        }
    }

    pub fn install_there(&mut self) {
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

/// The folders of another computer.
pub fn browse(name: &str, browsing: &Browsing, look: &Look, layer: &mut Vec<El>) {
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
    Dialog::new("browse", texts.project_on.replacen("{}", name, 1))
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
    fn the_fields_say_one_address() {
        let of = |said: &str, user: &str, port: &str| {
            let [said, user, port] = [said, user, port].map(TextEdit::new);
            Joining { said, user, port, ..Joining::default() }.address()
        };
        assert_eq!(of("server", "", ""), "server");
        assert_eq!(of(" server ", "anna", "2222"), "anna@server:2222");
        assert_eq!(of("anna@server:22", "ben", "2222"), "anna@server:22");
        assert_eq!(of("server,192.168.122.5", "dev", ""), "server,dev@192.168.122.5");
    }

    #[test]
    fn paths_are_written_as_the_other_computer_does() {
        assert_eq!(below("/srv", "code"), "/srv/code");
        assert_eq!(below("/", "srv"), "/srv");
        assert_eq!(below(r"C:\", "code"), r"C:\code");
        assert_eq!(below(r"C:\code", "app"), r"C:\code\app");
    }
}
