//! What the daemon is to do with each account and its program, and how far an update is.

use std::borrow::Cow;

use crucible_proto::{
    Account, AccountSetup, Call, Install, ProjectId, SecretReference, Time, Upkeep, Variable,
};
use rune::{TextEdit, Tx};

use super::chosen;
use crate::app::App;
use crate::handing::Home;
use crate::settings::Page;
use crate::usage::known_name;

#[derive(Default)]
pub struct Care {
    /// The programs of the agents, once the daemon said them.
    pub installs: Vec<Install>,
    /// The agent whose program is about to be installed or updated.
    pub asking: Option<String>,
    /// The account whose update is shown, and whether from the list.
    pub shown: Option<(String, bool)>,
    /// `None` until the daemon said it.
    pub upkeep: Option<Upkeep>,
    /// When the programs were looked at last.
    pub checked: Option<Time>,
    pub every: rune_kit::NumberFieldState,
    pub fields: Fields,
}

/// A field about an account.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Part {
    Name,
    Program,
    Home,
    Shadow,
    Arguments,
    /// After how many tokens a conversation is summed up.
    Window,
    /// The name of a variable, and what it is.
    Variable(usize),
    Value(usize),
    /// Where it is read from.
    Place(usize),
}

impl Part {
    /// Of its field, the only one of its kind in the window.
    pub fn key(self) -> String {
        format!("account-{self:?}").to_lowercase()
    }
}

/// What is typed about the account on the page.
#[derive(Clone, Default)]
pub struct Fields {
    account: String,
    name: TextEdit,
    program: TextEdit,
    home: TextEdit,
    shadow: TextEdit,
    arguments: TextEdit,
    window: TextEdit,
    /// What stands there for it was not taken.
    pub rejected: bool,
    pub variables: Vec<Row>,
    /// Takes what is typed into a row that is gone.
    spare: TextEdit,
}

/// A variable, or one that is about to become one.
#[derive(Clone, Default)]
pub struct Row {
    pub name: TextEdit,
    pub value: TextEdit,
    pub secret: bool,
    /// The daemon has its value and does not tell it.
    pub kept: bool,
    /// The account of a password manager it is read from, and where it lies there.
    pub store: Option<String>,
    pub place: TextEdit,
}

impl Row {
    pub fn from(&self) -> Option<SecretReference> {
        let path = self.place.text.trim().to_owned();
        self.store.clone().map(|store| SecretReference { store, path })
    }

    pub fn misplaced(&self) -> bool {
        self.from().is_some_and(|it| !it.path.is_empty() && !it.is_fine())
    }

    /// Somebody began with it, but there is nothing to keep yet.
    fn unfinished(&self) -> bool {
        match self.from() {
            Some(from) => from.path.is_empty(),
            None => self.secret && !self.kept && self.value.text.is_empty(),
        }
    }

    /// Whether it cannot be kept as it is.
    pub fn wrong(&self) -> bool {
        let name = self.name.text.trim();
        let mut letters = name.chars();
        let first = letters.next().is_some_and(|it| it.is_ascii_alphabetic() || it == '_');
        let named = first && letters.all(|it| it.is_ascii_alphanumeric() || it == '_');
        !named && (self.kept || !name.is_empty() || !self.value.text.is_empty()) || self.misplaced()
    }
}

impl Fields {
    fn new(account: &Account) -> Self {
        // The usual name stands there by itself, in a fainter colour.
        let usual = !account.own && known_name(&account.provider) == Some(account.name.as_str());
        let setup = account.setup.as_deref().cloned().unwrap_or_default();
        let row = |it: Variable| Row {
            kept: it.secret && it.value.is_empty() && it.from.is_none(),
            place: TextEdit::new(it.from.as_ref().map(|it| it.path.clone()).unwrap_or_default()),
            store: it.from.map(|it| it.store),
            name: TextEdit::new(it.name),
            value: TextEdit::new(it.value),
            secret: it.secret,
        };
        Self {
            account: account.id.clone(),
            name: TextEdit::new(if usual { String::new() } else { account.name.clone() }),
            program: TextEdit::new(setup.program),
            home: TextEdit::new(setup.home),
            shadow: TextEdit::new(setup.shadow),
            arguments: TextEdit::new(setup.arguments),
            window: TextEdit::new(setup.window),
            rejected: false,
            variables: setup.variables.into_iter().map(row).collect(),
            spare: TextEdit::default(),
        }
    }

    pub fn get(&self, part: Part) -> &TextEdit {
        match part {
            Part::Name => &self.name,
            Part::Program => &self.program,
            Part::Home => &self.home,
            Part::Shadow => &self.shadow,
            Part::Arguments => &self.arguments,
            Part::Window => &self.window,
            Part::Variable(at) => self.variables.get(at).map_or(&self.spare, |it| &it.name),
            Part::Value(at) => self.variables.get(at).map_or(&self.spare, |it| &it.value),
            Part::Place(at) => self.variables.get(at).map_or(&self.spare, |it| &it.place),
        }
    }

    fn edit(&mut self, part: Part) -> &mut TextEdit {
        match part {
            Part::Name => &mut self.name,
            Part::Program => &mut self.program,
            Part::Home => &mut self.home,
            Part::Shadow => &mut self.shadow,
            Part::Arguments => &mut self.arguments,
            Part::Window => &mut self.window,
            Part::Variable(at) => self.variables.get_mut(at).map_or(&mut self.spare, |it| &mut it.name),
            Part::Value(at) => self.variables.get_mut(at).map_or(&mut self.spare, |it| &mut it.value),
            Part::Place(at) => self.variables.get_mut(at).map_or(&mut self.spare, |it| &mut it.place),
        }
    }

    fn focused(&self) -> bool {
        let rows = self.variables.iter().any(|it| it.name.focused || it.value.focused || it.place.focused);
        rows || [&self.name, &self.program, &self.home, &self.shadow, &self.arguments, &self.window]
            .iter()
            .any(|it| it.focused)
    }

    fn window_fits(&self) -> bool {
        AccountSetup { window: self.window.text.trim().to_owned(), ..Default::default() }.window_fits()
    }

    /// What the daemon is to know. While a variable is wrong, all of them stay what they are.
    fn setup(&self, known: &AccountSetup) -> AccountSetup {
        let said = |it: &TextEdit| it.text.trim().to_owned();
        let named = self.variables.iter().filter(|it| !it.name.text.trim().is_empty());
        let named = named.filter_map(|it| {
            let name = said(&it.name);
            if it.unfinished() {
                return known.variables.iter().find(|known| known.name == name).cloned();
            }
            let value = if it.store.is_some() { String::new() } else { it.value.text.clone() };
            Some(Variable { name, value, secret: it.secret, from: it.from() })
        });
        let wrong = self.variables.iter().any(Row::wrong);
        let window = if self.window_fits() { said(&self.window) } else { known.window.clone() };
        AccountSetup {
            program: said(&self.program),
            home: said(&self.home),
            shadow: said(&self.shadow),
            arguments: said(&self.arguments),
            window,
            variables: if wrong { known.variables.clone() } else { named.collect() },
            ..known.clone()
        }
    }
}

/// What is typed about this account, which may only just have been chosen.
pub fn fields<'a>(app: &'a App, account: &Account) -> Cow<'a, Fields> {
    let fields = &app.agents.care.fields;
    if fields.account == account.id { Cow::Borrowed(fields) } else { Cow::Owned(Fields::new(account)) }
}

/// What starts an agent where nobody said something else.
pub fn command(provider: &str) -> &str {
    match provider {
        "antigravity" => "agy",
        "kiro" => "kiro-cli",
        _ => provider,
    }
}

/// The program of an account, as far as the daemon looks after it. One that the user named is their own business.
pub fn install<'a>(app: &'a App, account: &Account) -> Option<&'a Install> {
    let own = account.setup.as_ref().is_some_and(|it| !it.program.is_empty());
    app.agents.care.installs.iter().find(|it| !own && it.provider == account.provider)
}

impl App {
    /// Shows everything about it on the page.
    pub fn list_account(&mut self, account: &str) {
        self.agents.listed = Some(account.to_owned());
        self.agents.step = true;
        self.agents.filter = TextEdit::new("");
        self.agents.placed.clear();
        self.agents.custom = super::models::Custom::default();
        (self.agents.email_shown, self.agents.coloring) = (false, None);
        self.agents.care.shown = None;
        self.fields_known();
        self.look_at_extensions();
    }

    /// Takes over what the daemon says about the account on the page, unless somebody types there.
    pub fn fields_known(&mut self) {
        let Some(account) = chosen(self) else { return };
        let old = &self.agents.care.fields;
        let same = old.account == account.id;
        if same && old.focused() {
            return;
        }
        let mut new = Fields::new(account);
        let drafts = old.variables.iter();
        let drafts = drafts.filter(|it| same && (it.wrong() || it.unfinished() || it.name.text.is_empty()));
        for draft in drafts {
            let named = |it: &&mut Row| !draft.name.text.is_empty() && it.name.text == draft.name.text;
            if draft.unfinished()
                && let Some(known) = new.variables.iter_mut().find(named)
            {
                known.clone_from(draft);
                continue;
            }
            let kept = |it: &&mut Row| draft.kept && it.kept && it.name.text == draft.name.text;
            if new.variables.iter_mut().find(kept).is_none() {
                new.variables.push(draft.clone());
            }
        }
        if same && old.rejected {
            (new.window, new.rejected) = (old.window.clone(), true);
        }
        self.agents.care.fields = new;
    }

    pub fn account_field(&mut self, part: Part) -> &mut TextEdit {
        if chosen(self).is_some_and(|it| it.id != self.agents.care.fields.account) {
            self.fields_known();
        }
        self.agents.care.fields.edit(part)
    }

    /// Sends what was typed, if it says something new.
    pub fn keep_account(&mut self) {
        let fields = &mut self.agents.care.fields;
        fields.rejected = !fields.window_fits();
        let Some(account) = self.accounts.iter().find(|it| it.id == fields.account) else { return };
        let id = account.id.clone();
        let name = fields.name.text.trim().to_owned();
        let shown = Fields::new(account).name.text.clone();
        let setup = account.setup.as_deref().map(|it| (fields.setup(it), it));
        let setup = setup.filter(|it| it.0 != *it.1).map(|it| it.0);
        if name != shown {
            // An account that was added has no usual name.
            if name.is_empty() && account.own {
                self.agents.care.fields.name = TextEdit::new(shown);
            } else if let Some(link) = &self.link {
                link.accounts(Call::RenameAccount { account: id.clone(), name });
            }
        }
        if let Some(setup) = setup {
            self.set_up_account(&id, setup);
        }
    }

    /// Shown at once.
    pub fn set_up_account(&mut self, account: &str, setup: AccountSetup) {
        let Some(found) = self.accounts.iter_mut().find(|it| it.id == account) else { return };
        let mut told = setup.clone();
        told.variables.iter_mut().filter(|it| it.secret).for_each(|it| it.value.clear());
        found.setup = Some(Box::new(told));
        let fields = &mut self.agents.care.fields;
        let secrets = fields.variables.iter_mut().filter(|it| it.secret && !it.wrong());
        // They were sent just now, so nothing has to keep them here.
        for row in secrets.filter(|it| fields.account == account && !it.value.text.is_empty()) {
            (row.kept, row.value) = (true, TextEdit::new(""));
        }
        if let Some(link) = &self.link {
            link.accounts(Call::SetUpAccount { account: account.to_owned(), setup });
        }
        self.fields_known();
    }

    pub fn switch_account(&mut self, account: &str) {
        let found = self.accounts.iter().find(|it| it.id == account);
        if let Some(setup) = found.and_then(|it| it.setup.as_deref()).cloned() {
            self.set_up_account(account, AccountSetup { off: !setup.off, ..setup });
        }
    }

    /// Switches it on or off in one project, or with `None` leaves that to what counts everywhere.
    pub fn switch_account_in(&mut self, project: ProjectId, account: &str, on: Option<bool>) {
        let found = self.accounts.iter().find(|it| it.id == account);
        let Some(mut setup) = found.and_then(|it| it.setup.as_deref()).cloned() else { return };
        match on {
            Some(on) => _ = setup.projects.insert(project, on),
            None => _ = setup.projects.remove(&project),
        }
        self.set_up_account(account, setup);
    }

    /// Everything as if nobody had set it, except whether it is on.
    pub fn reset_account(&mut self, account: &str) {
        let Some(found) = self.accounts.iter().find(|it| it.id == account) else { return };
        let known = found.setup.as_deref().cloned().unwrap_or_default();
        // What was chosen about its models is no part of how it starts.
        let AccountSetup { off, projects, models, hidden, starred, order, .. } = known;
        if let Some(link) = self.link.as_ref().filter(|_| !found.own) {
            link.accounts(Call::RenameAccount { account: account.to_owned(), name: String::new() });
        }
        self.agents.care.fields = Fields::default();
        self.set_up_account(
            account,
            AccountSetup { off, projects, models, hidden, starred, order, ..AccountSetup::default() },
        );
    }

    pub fn add_variable(&mut self, tx: &mut Tx) {
        self.account_field(Part::Name);
        let rows = &mut self.agents.care.fields.variables;
        rows.push(Row { secret: true, ..Row::default() });
        tx.focus_when_shown(Part::Variable(rows.len() - 1).key(), false);
    }

    pub fn remove_variable(&mut self, at: usize) {
        self.account_field(Part::Name);
        let rows = &mut self.agents.care.fields.variables;
        if at < rows.len() {
            rows.remove(at);
            self.keep_account();
        }
    }

    /// Reads it from there from now on, or with `None` takes what is typed.
    pub fn choose_secret_source(&mut self, at: usize, store: Option<String>, tx: &mut Tx) {
        self.account_field(Part::Name);
        let Some(row) = self.agents.care.fields.variables.get_mut(at) else { return };
        if row.store == store {
            return;
        }
        let place = if store.is_some() { Part::Place(at) } else { Part::Value(at) };
        (row.store, row.kept, row.value) = (store, false, TextEdit::default());
        tx.focus_when_shown(place.key(), false);
        self.keep_account();
    }

    /// Whether its value may be told again.
    pub fn hide_variable(&mut self, at: usize) {
        self.account_field(Part::Name);
        if let Some(row) = self.agents.care.fields.variables.get_mut(at) {
            row.secret = !row.secret;
            self.keep_account();
        }
    }

    /// Asks for all that the page shows besides the accounts. With `fresh`, their makers are asked as well.
    pub fn ask_care(&self, fresh: bool) {
        if let Some(link) =
            self.link.as_ref().filter(|_| self.page == Some(Page::Agents) || crate::start::shown(self))
        {
            link.installs(fresh);
            link.upkeep(None);
        }
    }

    /// The page about threads shows it as well.
    pub fn ask_upkeep(&self) {
        if let Some(link) = &self.link {
            link.upkeep(None);
        }
    }

    pub fn installing(&self) -> bool {
        self.agents.care.installs.iter().any(|it| it.running.is_some())
    }

    /// How far the updates are.
    pub fn watch_installs(&self) {
        if let Some(link) = self.link.as_ref().filter(|_| self.installing()) {
            link.installs(false);
        }
    }

    /// The user agreed to what it runs on their computer.
    pub fn install_program(&mut self) {
        let Some(provider) = self.agents.care.asking.take() else { return };
        self.install_on(&None, &provider);
    }

    pub fn install_on(&mut self, home: &Home, provider: &str) {
        let installs = match home {
            None => &mut self.agents.care.installs,
            Some(address) => match self.others.get_mut(address) {
                Some(other) => &mut other.installs,
                None => return,
            },
        };
        for it in installs.iter_mut().filter(|it| it.provider == provider) {
            (it.running, it.problem) = (Some(String::new()), None);
        }
        if let Some(link) = &self.link {
            link.install_program(home.as_deref(), provider.to_owned());
        }
    }

    pub fn set_upkeep(&mut self, change: impl FnOnce(&mut Upkeep)) {
        let Some(upkeep) = &mut self.agents.care.upkeep else { return };
        change(upkeep);
        if let Some(link) = &self.link {
            link.upkeep(Some(*upkeep));
        }
    }
}
