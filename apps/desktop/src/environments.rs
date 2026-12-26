//! The computers that threads work on, as the user sees them: what each is called, its picture, and whether it is in
//! use. How they are reached is in [`crate::others`].

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::Arc;

use crucible_kit::Texts;
use crucible_proto::Shape;
use crucible_theme::icons;
use rune::{Icon, TextEdit, Tx};
use rune_kit::MenuState;
use serde::{Deserialize, Serialize};

use crate::app::{App, Connection};
use crate::handing::Home;
use crate::others::{Reach, Thing};

pub mod balance;
mod diagnosis;
pub mod join;
mod map;
mod page;
pub mod renew;
mod row;
mod shares;

pub use map::Node;
pub use page::{dialogs, page};
pub use row::more;

/// What the pictures of computers are, in the order they are offered.
pub const SHAPES: [Shape; 7] = [
    Shape::Server,
    Shape::Cloud,
    Shape::Linux,
    Shape::Desktop,
    Shape::Laptop,
    Shape::Small,
    Shape::Workstation,
];

/// What the user said about a computer. It belongs to this window.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Own {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub shape: Option<Shape>,
    /// Known, but not connected.
    pub off: bool,
    /// How gladly new threads start there.
    pub share: balance::Liking,
}

/// What the window remembers of them.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Kept {
    /// By address. This computer has none, so it is the empty one.
    pub own: BTreeMap<String, Own>,
    /// The page shows them as a list rather than on a map.
    pub listed: bool,
    /// New threads start on the computer with the most room.
    pub balanced: bool,
}

/// What of the page is open or chosen.
#[derive(Default)]
pub struct Environments {
    pub kept: Kept,
    pub picked: Option<map::Node>,
    pub sought: TextEdit,
    pub view: map::View,
    pub menus: HashMap<Home, MenuState>,
    /// The computer that gets another name.
    pub renaming: Option<(Home, TextEdit)>,
    /// The settings about how threads are spread are open.
    pub shares: bool,
    pub spread: balance::Spread,
    /// Those that would get a newer daemon, while the user is asked whether what runs there may end.
    pub renewing: Vec<Arc<str>>,
    /// Those that do not answer and whose details are open.
    pub diagnosed: BTreeSet<Arc<str>>,
    weighing: Option<balance::Weighing>,
}

const NAME: &str = "environment-name";

pub fn picture(shape: Shape) -> &'static Icon {
    match shape {
        Shape::Server | Shape::Other => &icons::SERVER,
        Shape::Cloud => &icons::CLOUD,
        Shape::Linux => &icons::LINUX,
        Shape::Desktop => &icons::MONITOR,
        Shape::Laptop => &icons::LAPTOP,
        Shape::Small => &icons::MINI_PC,
        Shape::Workstation => &icons::WORKSTATION,
    }
}

pub fn named(shape: Shape, texts: &Texts) -> &'static str {
    match shape {
        Shape::Server | Shape::Other => texts.shape_server,
        Shape::Cloud => texts.shape_cloud,
        Shape::Linux => texts.shape_linux,
        Shape::Desktop => texts.shape_desktop,
        Shape::Laptop => texts.shape_laptop,
        Shape::Small => texts.shape_small,
        Shape::Workstation => texts.shape_workstation,
    }
}

/// The name of the computer in an address such as `server,anna@192.168.122.5:2222`.
fn host_in(address: &str) -> &str {
    let last = address.rsplit(',').next().unwrap_or(address);
    let host = last.rsplit('@').next().unwrap_or(last);
    host.split_once(':').map_or(host, |it| it.0)
}

impl App {
    pub(crate) fn own_of(&self, home: &Home) -> Option<&Own> {
        self.environments.kept.own.get(home.as_deref().unwrap_or_default())
    }

    /// Changes what the user says about a computer. What says nothing is not kept.
    pub(crate) fn change_own(&mut self, home: &Home, change: impl FnOnce(&mut Own)) {
        let key = home.as_deref().unwrap_or_default().to_owned();
        let own = self.environments.kept.own.entry(key.clone()).or_default();
        change(own);
        if *own == Own::default() {
            self.environments.kept.own.remove(&key);
        }
    }

    /// What a computer is called: as the user says, else as it calls itself. Two with one name keep their address.
    pub fn name_of(&self, home: &Home) -> String {
        if let Some(name) = self.own_of(home).and_then(|it| it.name.clone()) {
            return name;
        }
        let Some(address) = home else { return self.here.clone() };
        if let Some(name) = self.name_within(address) {
            return name;
        }
        let host = host_in(address);
        let same = self.others.all.iter().filter(|it| host_in(&it.address) == host).count();
        if same > 1 { address.to_string() } else { host.to_owned() }
    }

    /// The name of the other computer that something is on.
    pub fn place_of(&self, thing: Thing) -> Option<String> {
        let address: Arc<str> = self.machine_of(thing)?.into();
        Some(self.name_of(&Some(address)))
    }

    fn found_shape(&self, home: &Home) -> Shape {
        let load = match home {
            None => self.machine.load.as_ref(),
            Some(address) => self.others.get(address).and_then(|it| it.load.as_ref()),
        };
        let usual = if home.is_some() { Shape::Server } else { Shape::Desktop };
        load.and_then(|it| it.shape).unwrap_or(usual)
    }

    pub fn shape_of(&self, home: &Home) -> Shape {
        self.own_of(home).and_then(|it| it.shape).unwrap_or_else(|| self.found_shape(home))
    }

    pub fn picture_of(&self, home: &Home) -> &'static Icon {
        picture(self.shape_of(home))
    }

    pub(crate) fn choose_shape(&mut self, home: &Home, shape: Shape) {
        let found = self.found_shape(home);
        self.change_own(home, |it| it.shape = (shape != found).then_some(shape));
    }

    pub fn is_off(&self, address: &str) -> bool {
        self.environments.kept.own.get(address).is_some_and(|it| it.off)
    }

    /// Off, a computer stays in the list, but nothing goes there and nothing of it is shown.
    pub fn switch_environment(&mut self, address: &Arc<str>, on: bool) {
        self.change_own(&Some(address.clone()), |it| it.off = !on);
        if on {
            self.reconnect(address);
        } else {
            self.disconnect(address);
        }
    }

    pub(crate) fn rename_environment(&mut self, home: Home, tx: &mut Tx) {
        let name = self.name_of(&home);
        self.environments.renaming = Some((home, TextEdit::new(name)));
        tx.focus_when_shown(NAME, tx.focus_visible());
    }

    pub(crate) fn environment_renamed(&mut self) {
        let Some((home, name)) = self.environments.renaming.take() else { return };
        self.change_own(&home, |it| it.name = None);
        let name = name.text.trim().to_owned();
        if !name.is_empty() && name != self.name_of(&home) {
            self.change_own(&home, |it| it.name = Some(name));
        }
    }

    /// How this computer stands to its daemon, as the others are said to.
    fn reach_here(&self) -> Reach {
        match self.connection {
            Connection::Connected => Reach::Connected,
            Connection::Connecting => Reach::Connecting,
            Connection::Broken | Connection::Lost => Reach::Lost(String::new()),
        }
    }

    pub(crate) fn reach_of(&self, home: &Home) -> Reach {
        match home {
            None => self.reach_here(),
            Some(address) => self.others.get(address).map_or(Reach::Off, |it| it.reach.clone()),
        }
    }

    /// This computer, and then the others in the order they were added.
    pub(crate) fn homes(&self) -> Vec<Home> {
        std::iter::once(None).chain(self.others.all.iter().map(|it| Some(it.address.clone()))).collect()
    }
}

/// Whether a computer answers, in a few words.
pub fn reached(reach: &Reach, texts: &Texts) -> String {
    match reach {
        Reach::Off => texts.environment_off.to_owned(),
        Reach::Connecting => texts.machine_connecting.to_owned(),
        Reach::Connected => texts.connected.to_owned(),
        Reach::Lost(why) => match why.lines().last().map(str::trim).filter(|it| !it.is_empty()) {
            Some(why) => format!("{}: {why}", texts.machine_lost),
            None => texts.machine_lost.to_owned(),
        },
    }
}

/// Says that what is in front of the user cannot go on at the moment.
pub fn missing(app: &App, texts: &Texts) -> Option<String> {
    let home = Some(app.elsewhere()?.address.clone());
    let reach = app.steady_reach(&home);
    (reach != Reach::Connected).then(|| format!("{}: {}", app.name_of(&home), reached(&reach, texts)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_address_says_the_name_of_the_computer() {
        for (address, host) in [
            ("server", "server"),
            ("anna@server", "server"),
            ("anna@server:2222", "server"),
            ("server,anna@192.168.122.5", "192.168.122.5"),
        ] {
            assert_eq!(host_in(address), host);
        }
    }
}
