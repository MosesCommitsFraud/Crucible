//! What one update of everything would do, computer by computer, and what it leaves out and why.

use crucible_kit::Texts;
use crucible_proto::{Install, ThreadId};

use crate::app::{App, Connection};
use crate::daemon::{OWN, numbers};
use crate::environments::renew::Renewal;
use crate::handing::Home;
use crate::others::{Other, Reach, Thing};
use crate::updates::Stage;

/// How this app or a daemon comes to the new version.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    /// The window starts anew.
    App,
    /// The daemon of another computer is replaced.
    Daemon,
    /// The same, but the new one only comes with the new version of this app.
    DaemonAfter,
}

/// The program of an agent, by its provider and its name.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Program {
    pub provider: String,
    pub name: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Row {
    pub home: Home,
    pub name: String,
    pub part: Option<Part>,
    pub programs: Vec<Program>,
    /// The threads and the terminals that end with the old daemon.
    pub breaks: (usize, usize),
    /// What is left out there, in words.
    pub skipped: Vec<String>,
}

impl Row {
    pub fn updates(&self) -> bool {
        self.part.is_some() || !self.programs.is_empty()
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Plan {
    /// The new version of this app, if Crucible can put it in place itself.
    pub app: Option<String>,
    pub rows: Vec<Row>,
}

impl Plan {
    /// Whether there is more to update than this app alone.
    pub fn is_shared(&self) -> bool {
        self.rows.iter().any(|it| !it.programs.is_empty() || it.part.is_some_and(|it| it != Part::App))
    }

    pub fn programs(&self) -> usize {
        self.rows.iter().map(|it| it.programs.len()).sum()
    }

    fn daemons(&self) -> usize {
        self.rows.iter().filter(|it| it.part.is_some_and(|it| it != Part::App)).count()
    }

    /// The version the computers get.
    pub fn version(&self) -> Option<&str> {
        self.app.as_deref().or((self.daemons() > 0).then_some(OWN))
    }

    /// All of it in one line.
    pub fn summary(&self, texts: &Texts) -> String {
        let items = named(self.app.is_some(), self.daemons(), self.programs(), texts);
        texts.newer_all.replacen("{}", &items.unwrap_or_default(), 1)
    }
}

/// "This app, 2 machines, and 3 providers". `None` if there is nothing of it.
pub fn named(app: bool, daemons: usize, programs: usize, texts: &Texts) -> Option<String> {
    let app = app.then(|| texts.newer_all_app.to_owned());
    let daemons = (daemons > 0).then(|| (texts.newer_all_machines)(daemons));
    let programs = (programs > 0).then(|| (texts.newer_all_programs)(programs));
    let all: Vec<String> = [app, daemons, programs].into_iter().flatten().collect();
    match all.as_slice() {
        [] => None,
        [one] => Some(one.clone()),
        [one, two] => Some(format!("{one}{}{two}", texts.newer_all_and)),
        [most @ .., last] => Some(format!("{}{}{last}", most.join(", "), texts.newer_all_last_and)),
    }
}

/// The same with a capital at its start.
pub fn capital(words: &str) -> String {
    let mut all = words.chars();
    all.next().map(|it| it.to_uppercase().chain(all).collect()).unwrap_or_default()
}

fn is_older(version: &str, than: &str) -> bool {
    numbers(version).zip(numbers(than)).is_some_and(|(version, than)| version < than)
}

impl App {
    /// The version the window would start anew with.
    pub fn next_version(&self) -> Option<&str> {
        self.updates.offer().filter(|_| self.updates.by_itself()).map(|it| it.version.as_str())
    }

    pub fn installs_at(&self, home: &Home) -> &[Install] {
        match home {
            None => &self.agents.care.installs,
            Some(address) => self.others.get(address).map_or(&[], |it| &it.installs),
        }
    }

    /// Those of the programs there that are old and belong to an account that is in use.
    fn old_programs(&self, home: &Home) -> impl Iterator<Item = &Install> {
        let accounts = match home {
            None => self.accounts.as_slice(),
            Some(address) => self.others.get(address).map_or(&[][..], |it| &it.accounts),
        };
        let used = |provider: &str| {
            let own = |it: &&crucible_proto::Account| {
                !it.off() && it.setup.as_ref().is_none_or(|it| it.program.is_empty())
            };
            accounts.iter().filter(own).any(|it| it.provider == provider)
        };
        let old = self.installs_at(home).iter().filter(|it| it.outdated && it.running.is_none());
        old.filter(move |it| used(&it.provider))
    }

    /// The daemon does not replace a program that a thread works with.
    fn works_with(&self, home: &Home, provider: &str) -> bool {
        let busy = |id: ThreadId| {
            self.state.active_turn(id).is_some() || self.state.requests_of(id).next().is_some()
        };
        let mut there =
            self.state.threads.values().filter(|it| self.machine_of(Thing::Thread(it.id)) == home.as_deref());
        there.any(|it| self.account_of(it).is_some_and(|it| it.provider == provider) && busy(it.id))
    }

    fn row(&self, home: Home, part: Option<Part>, texts: &Texts) -> Row {
        let (mut programs, mut skipped) = (Vec::new(), Vec::new());
        for it in self.old_programs(&home) {
            if !it.runs {
                skipped.push(match &it.line {
                    Some(line) => {
                        texts.newer_all_command.replacen("{}", &it.name, 1).replacen("{command}", line, 1)
                    }
                    None => format!("{}: {}", it.name, texts.newer_all_by_hand),
                });
            } else if self.works_with(&home, &it.provider) {
                skipped.push(texts.newer_all_works.replacen("{}", &it.name, 1));
            } else {
                programs.push(Program { provider: it.provider.clone(), name: it.name.clone() });
            }
        }
        let restarts = home.as_ref().filter(|_| part.is_some());
        let breaks = restarts.map(|it| (self.working_on(it), self.terminals_on(it))).unwrap_or_default();
        Row { name: self.name_of(&home), home, part, programs, breaks, skipped }
    }

    fn row_of(&self, other: &Other, target: &str, texts: &Texts) -> Row {
        let home = Some(other.address.clone());
        let left_out = |why: &str| Row {
            name: self.name_of(&home),
            home: home.clone(),
            part: None,
            programs: Vec::new(),
            breaks: (0, 0),
            skipped: vec![why.to_owned()],
        };
        match &other.reach {
            Reach::Off => return left_out(texts.newer_all_off),
            Reach::Connecting | Reach::Lost(_) => return left_out(texts.newer_all_unreached),
            Reach::Connected => {}
        }
        if matches!(other.renewal, Some(Renewal::Loading | Renewal::Restarting { .. })) {
            return left_out(texts.newer_all_underway);
        }
        let old = other.version.as_deref().is_some_and(|it| is_older(it, target));
        let part = if self.next_version().is_some() { Part::DaemonAfter } else { Part::Daemon };
        self.row(home.clone(), old.then_some(part), texts)
    }

    pub fn plan(&self, texts: &Texts) -> Plan {
        let app = self.next_version().map(str::to_owned);
        let mut here = self.row(None, app.as_ref().map(|_| Part::App), texts);
        if self.connection != Connection::Connected {
            here.programs.clear();
        }
        if app.is_none() && matches!(self.updates.stage, Stage::Offered(_)) {
            here.skipped.insert(0, format!("Crucible: {}", texts.newer_all_by_hand));
        }
        let target = app.as_deref().unwrap_or(OWN);
        let others = self.others.all.iter().map(|it| self.row_of(it, target, texts));
        let rows = std::iter::once(here).chain(others);
        let rows = rows.filter(|it| it.updates() || !it.skipped.is_empty()).collect();
        Plan { app, rows }
    }
}
