//! The agents' accounts: which there are, signing in, and more of the same agent. Their page is in the settings.

pub mod care;
pub mod coloring;
pub mod extensions;

use std::collections::HashMap;

use crucible_kit::{Look, button, icon_button};
use crucible_proto::{Account, Call, ModelClass, TerminalId, TerminalPlace, ThreadId};
use crucible_terminal::{Access, Pane, SCREEN};
use crucible_theme::{font, icons, size};
use rune::{El, TextEdit, Tx, col, icon, row, spacer, text};
use rune_kit::{Dialog, MenuState, TextInput};

use crate::app::App;
use crate::confirm::Confirm;
use crate::emblem;
use crate::settings::{led, line, provider_dialogs, setting};
use crate::terminals::TERMINAL;

const FIELD: &str = "account-name";
const KEY: &str = "sign-in-terminal";
/// The size of the terminal for signing in.
const ROOM: (u16, u16) = (80, 20);

const SIGN_IN: Access<App> = Access {
    key: KEY,
    read: |app| app.agents.signing.as_ref()?.pane.as_ref().map(|it| &it.1),
    write: |app| app.agents.signing.as_mut()?.pane.as_mut().map(|it| &mut it.1),
    // There is no message it could go into.
    quote: |_, _, _| {},
    ..TERMINAL
};

/// The agent's own instructions. Installing is up to the user.
pub fn guide(provider: &str) -> Option<&'static str> {
    match provider {
        "antigravity" => Some("https://antigravity.google/docs/getting-started"),
        "claude" => Some("https://code.claude.com/docs/en/setup"),
        "codex" => Some("https://developers.openai.com/codex/cli"),
        "fx" => Some("https://fx.sh"),
        "grok" => Some("https://x.ai/cli"),
        "kiro" => Some("https://kiro.dev/docs/cli/"),
        "muse" => Some("https://dev.meta.ai/docs/muse-code"),
        "opencode" => Some("https://opencode.ai/docs/"),
        "pi" => Some("https://pi.dev"),
        _ => None,
    }
}

/// What the user does with the accounts at the moment.
#[derive(Default)]
pub struct Agents {
    pub checking: bool,
    /// The agent that gets another account. Signing in starts as soon as that is there.
    pub adding: Option<String>,
    /// An added account, and what it will be called.
    pub renaming: Option<(String, TextEdit)>,
    /// The agent that is chosen in the dialog for another account.
    pub choosing: Option<String>,
    /// Whose details are shown.
    pub listed: Option<String>,
    /// What its models are looked through for.
    pub filter: TextEdit,
    /// Models that were just switched off or on, and whether they were hidden before. They keep their place until
    /// the list is opened again.
    pub placed: HashMap<(String, String), bool>,
    /// The list of classes of each model.
    pub classing: HashMap<(String, String), MenuState>,
    pub care: care::Care,
    pub coloring: Option<coloring::Coloring>,
    /// The mail address of the account on the page can be read.
    pub email_shown: bool,
    /// The account that is about to be signed out.
    pub leaving: Option<String>,
    /// The account that was added and then not signed in to. It goes again, unless it is signed in after all.
    pub given_up: Option<String>,
    /// The account that is about to be removed.
    pub removing: Option<String>,
    pub signing: Option<Signing>,
    /// How many subagents of each limited account may work at once, once the daemon said it.
    pub task_limits: Option<std::collections::BTreeMap<String, u32>>,
    /// Which models are in which class, once the daemon said it.
    pub classes: Option<Vec<crucible_proto::ClassModel>>,
}

/// The agent's own program signs the user in.
pub struct Signing {
    pub account: String,
    pub name: String,
    /// Whether the account was only added for this.
    pub fresh: bool,
    pub terminal: TerminalId,
    /// The MCP server it signs in at, instead of the account.
    pub server: Option<String>,
    /// Whether the agent is Claude Code, which signs in at servers only after `/mcp`.
    pub claude: bool,
    /// `None` until the terminal is there.
    pub pane: Option<(TerminalId, Pane)>,
}

impl App {
    pub fn accounts_known(&mut self, accounts: Vec<Account>) {
        let checked = std::mem::take(&mut self.agents.checking);
        if self.account.as_ref().is_some_and(|it| accounts.iter().all(|known| known.id != *it)) {
            self.account = None;
        }
        let before = std::mem::replace(&mut self.accounts, accounts);
        let added = self.agents.adding.as_ref().and_then(|provider| {
            let new = |it: &&Account| {
                it.own && it.provider == *provider && before.iter().all(|known| known.id != it.id)
            };
            self.accounts.iter().find(new).map(|it| it.id.clone())
        });
        if let Some(account) = added {
            self.agents.adding = None;
            // Its details are what the user looks at next.
            self.list_account(&account);
            self.sign_in(&account, true);
        }
        if checked && let Some(account) = self.agents.given_up.take() {
            let open = self.accounts.iter().any(|it| it.id == account && it.problem.is_some());
            if let Some(link) = self.link.as_ref().filter(|_| open) {
                link.accounts(Call::RemoveAccount { account });
            }
        }
        self.start_again();
        // Who writes short texts depends on who is signed in.
        self.ask_writing();
        self.fields_known();
        self.ask_care(false);
    }

    pub fn check_accounts(&mut self) {
        if let Some(link) = &self.link {
            self.agents.checking = true;
            link.accounts(Call::CheckAccounts);
        }
    }

    /// Its name can wait until after signing in.
    pub fn add_account(&mut self, provider: &str, tx: &mut Tx) {
        if let Some(link) = &self.link {
            link.accounts(Call::AddAccount { provider: provider.to_owned(), name: String::new() });
            self.agents.adding = Some(provider.to_owned());
            tx.focus_when_shown_in(KEY, SCREEN, false);
        }
    }

    fn rename_account(&mut self) {
        let Some((account, name)) = self.agents.renaming.take_if(|it| !it.1.text.trim().is_empty()) else {
            return;
        };
        if let Some(link) = &self.link {
            link.accounts(Call::RenameAccount { account, name: name.text.trim().to_owned() });
        }
    }

    fn remove_account(&mut self) {
        if let (Some(account), Some(link)) = (self.agents.removing.take(), &self.link) {
            link.accounts(Call::RemoveAccount { account });
        }
    }

    fn sign_out(&mut self) {
        if let (Some(account), Some(link)) = (self.agents.leaving.take(), &self.link) {
            self.agents.checking = true;
            link.accounts(Call::SignOutAccount { account });
        }
    }

    pub fn start_signing(&mut self, account: &str, tx: &mut Tx) {
        self.sign_in(account, false);
        tx.focus_when_shown_in(KEY, SCREEN, false);
    }

    fn sign_in(&mut self, account: &str, fresh: bool) {
        let Some(name) = self.accounts.iter().find(|it| it.id == account).map(|it| it.name.clone()) else {
            return;
        };
        let Some(link) = &self.link else { return };
        let terminal = TerminalId::new();
        link.open_terminal(terminal, TerminalPlace::Machine, ROOM, None, None, Some(account.to_owned()));
        self.agents.signing = Some(Signing {
            account: account.to_owned(),
            name,
            fresh,
            terminal,
            server: None,
            claude: false,
            pane: None,
        });
    }

    pub fn sign_in_server(&mut self, account: &str, server: &str) {
        let Some(found) = self.accounts.iter().find(|it| it.id == account) else { return };
        let claude = found.provider == "claude";
        let terminal = TerminalId::new();
        if let Some(link) = &self.link {
            link.sign_in_server(terminal, ROOM, account.to_owned(), server.to_owned());
        }
        self.agents.signing = Some(Signing {
            account: account.to_owned(),
            name: server.to_owned(),
            fresh: false,
            terminal,
            server: Some(server.to_owned()),
            claude,
            pane: None,
        });
    }

    /// Once the program is done, the terminal goes away by itself.
    pub fn look_at_signing(&mut self) {
        let Some(signing) = &self.agents.signing else { return };
        let (id, followed) = (signing.terminal, signing.pane.is_some());
        let there = self.terminals.iter().any(|it| it.id == id);
        if there && !followed {
            let pane = self.follow_terminal(id);
            if let Some(signing) = &mut self.agents.signing {
                signing.pane = Some((id, pane));
            }
        } else if followed && !there {
            self.agents.signing = None;
            self.check_accounts();
        }
    }

    /// Also if the user gave up. Only the program knows how far they got.
    pub fn end_signing(&mut self) {
        if let Some(signing) = self.agents.signing.take() {
            self.end_terminal(signing.terminal);
            self.agents.given_up = signing.fresh.then_some(signing.account);
            self.check_accounts();
        }
    }
}

/// The accounts on the page. An agent that was never here is only shown once it was chosen there.
pub fn listed(app: &App) -> Vec<&Account> {
    let set = |it: &Account| it.setup.as_deref().is_some_and(|it| *it != Default::default());
    let used = |it: &Account| app.state.threads.values().any(|thread| thread.account == it.id);
    let chosen = |it: &Account| app.agents.listed.as_ref() == Some(&it.id);
    let comes = |it: &Account| care::install(app, it).is_some_and(|it| it.running.is_some());
    let shown = |it: &&Account| !it.missing || it.own || chosen(it) || set(it) || used(it) || comes(it);
    app.accounts.iter().filter(shown).collect()
}

/// The account whose details are shown: the one that was pressed, or the first.
pub fn chosen(app: &App) -> Option<&Account> {
    let listed = listed(app);
    let pressed = listed.iter().find(|it| app.agents.listed.as_ref() == Some(&it.id));
    pressed.or_else(|| listed.first()).copied()
}

/// Which other account is signed in as the same person.
pub fn same_login(app: &App, account: &Account, look: &Look) -> String {
    let other = app.accounts.iter().find(|it| Some(&it.id) == account.same_as.as_ref());
    look.texts.same_login.replacen("{}", other.map_or("", |it| it.name.as_str()), 1)
}

impl App {
    /// What the daemon knows of the agent's servers and skills, everywhere it ran.
    pub fn look_at_extensions(&self) {
        let (Some(link), Some(account)) = (&self.link, chosen(self)) else { return };
        let places = std::iter::once(None).chain(self.state.projects.keys().copied().map(Some));
        for project in places {
            link.skills(account.id.clone(), project);
        }
        link.account_tasks(None);
        link.model_classes(None);
    }

    /// Puts the model into a class, at its end, or out of all. Shown at once.
    pub fn classify(&mut self, account: &str, model: &str, class: Option<ModelClass>) {
        if let Some(classes) = &mut self.agents.classes {
            classes.retain(|it| !(it.account == account && it.model == model));
            if let Some(class) = class {
                let (account, model) = (account.to_owned(), model.to_owned());
                classes.push(crucible_proto::ClassModel { account, model, class });
            }
        }
        if let Some(link) = &self.link {
            link.model_classes(Some((account.to_owned(), model.to_owned(), class)));
        }
    }

    /// Lets the thread work as a team with a template, or alone. A template of the user's own, named, leads
    /// as its base does. Shown at once.
    pub fn lead(&mut self, thread: ThreadId, team: Option<crucible_proto::Team>, template: Option<String>) {
        match team {
            Some(team) => self.teams.insert(thread, team),
            None => self.teams.remove(&thread),
        };
        match &template {
            Some(name) => self.templated.insert(thread, name.clone()),
            None => self.templated.remove(&thread),
        };
        if let Some(link) = &self.link {
            link.team(thread, team, template);
        }
    }

    /// Lets the agent of the thread ask an advisor, or no longer. Shown at once.
    pub fn advise(&mut self, thread: ThreadId, on: bool) {
        if let Some(advised) = &mut self.advised {
            if on {
                advised.insert(thread);
            } else {
                advised.remove(&thread);
            }
        }
        if let Some(link) = &self.link {
            link.advised(thread, on);
        }
    }

    /// For the account on the page. Shown at once.
    fn limit_tasks(&mut self, at: usize, _: &mut Tx) {
        let Some(account) = chosen(self).map(|it| it.id.clone()) else { return };
        let most = TASK_CHOICES.get(at).copied().flatten();
        if let Some(limits) = &mut self.agents.task_limits {
            match most {
                Some(most) => limits.insert(account.clone(), most),
                None => limits.remove(&account),
            };
        }
        if let Some(link) = &self.link {
            link.account_tasks(Some((account, most)));
        }
    }
}

/// What the user can choose for how many subagents of an account may work at once.
const TASK_CHOICES: [Option<u32>; 6] = [None, Some(1), Some(2), Some(3), Some(4), Some(6)];

/// The row that limits them.
pub fn tasks(app: &App, account: &Account, look: &Look) -> Option<El> {
    let texts = look.texts;
    let chosen = app.agents.task_limits.as_ref()?.get(&account.id).copied();
    let at = TASK_CHOICES.iter().position(|it| *it == chosen);
    let names = TASK_CHOICES.map(|it| it.map_or_else(|| texts.as_many.to_owned(), |it| it.to_string()));
    let names = names.each_ref().map(String::as_str);
    let about = Some(texts.account_tasks_detail);
    Some(setting(look, "limit", texts.account_tasks, about, &names, (at, Some(0)), App::limit_tasks))
}

/// An agent's program as the daemon found it, with one of its logins.
pub fn agent(app: &App, account: &Account, look: &Look) -> El {
    let (theme, texts) = (&look.theme, look.texts);
    let state = match (&account.problem, &account.version) {
        (Some(_), _) => None,
        (None, Some(version)) => Some(version.as_str()),
        (None, None) => Some(texts.ready),
    };
    let problem = account
        .problem
        .as_ref()
        .map(|_| icon(&icons::ALERT_TRIANGLE, size::ICON).color(theme.error).label(texts.failed));
    let first = app.accounts.iter().find(|it| !it.own && it.provider == account.provider);
    let of = first.filter(|_| account.own).map(|it| it.name.as_str());
    let unchecked = account.unchecked.as_ref().map(|it| {
        let how = if it.newer { texts.version_newer } else { texts.version_older };
        format!("{how} ({})", it.checked)
    });
    let about: Vec<&str> =
        of.into_iter().chain(account.problem.as_deref()).chain(unchecked.as_deref()).collect();
    let about = about.join(" · ");
    let id = account.id.clone();
    let sign_in = (account.signs_in && account.problem.is_some()).then(|| {
        let id = id.clone();
        button(look, texts.sign_in, false, app.link.is_some(), move |app: &mut App, tx: &mut Tx| {
            app.sign_in(&id, false);
            tx.focus_when_shown_in(KEY, SCREEN, false);
        })
        .key("sign-in")
    });
    let install = guide(&account.provider).filter(|_| account.missing).map(|guide| {
        button(look, texts.install, false, true, move |_: &mut App, tx: &mut Tx| drop(tx.open_url(guide)))
            .key("install")
            .help(guide)
    });
    let more = (account.signs_in && !account.own && !account.only).then(|| {
        let provider = account.provider.clone();
        icon_button(look, &icons::PLUS, texts.add_account)
            .key("more")
            .on_press(move |app: &mut App, tx: &mut Tx| app.add_account(&provider, tx))
    });
    let rename = account.own.then(|| {
        let (id, name) = (id.clone(), account.name.clone());
        icon_button(look, &icons::EDIT, texts.rename).key("rename").on_press(
            move |app: &mut App, tx: &mut Tx| {
                app.agents.renaming = Some((id.clone(), TextEdit::new(name.clone())));
                tx.focus_when_shown(FIELD, false);
            },
        )
    });
    let remove = account.own.then(|| {
        icon_button(look, &icons::X, texts.remove_account)
            .key("remove")
            .on_press(move |app: &mut App| app.agents.removing = Some(id.clone()))
    });
    let about = line(look, &account.name, Some(about.as_str()).filter(|it| !it.is_empty()))
        .children(state.map(|it| text(it.to_owned()).key("version").font(font::SMALL).color(theme.muted)))
        .children(problem)
        .children(install)
        .children(sign_in)
        .children(more)
        .children(rename)
        .children(remove);
    led(emblem::agent(&account.provider, look, 22.0), about).key(account.id.clone())
}

pub fn dialogs(app: &App, look: &Look, layer: &mut Vec<El>) {
    let texts = look.texts;
    provider_dialogs(app, look, layer);
    if let Some((_, name)) = &app.agents.renaming {
        naming(name, look, layer);
    }
    if let Some(signing) = &app.agents.signing {
        sign_in(app, signing, look, layer);
    }
    let removing = app.agents.removing.as_ref();
    if let Some(account) = removing.and_then(|id| app.accounts.iter().find(|it| it.id == *id)) {
        Confirm {
            key: "remove-account",
            title: &format!("{}: {}", texts.remove_account, account.name),
            why: texts.account_lost,
            lines: Vec::new(),
            cancel: (texts.cancel, |app: &mut App| app.agents.removing = None),
            act: Some((texts.remove_account, App::remove_account)),
            harmless: false,
        }
        .show(look, layer);
    }
    let leaving = app.agents.leaving.as_ref();
    if let Some(account) = leaving.and_then(|id| app.accounts.iter().find(|it| it.id == *id)) {
        Confirm {
            key: "sign-out",
            title: &texts.sign_out_of.replacen("{}", &account.name, 1),
            why: texts.sign_out_detail,
            lines: Vec::new(),
            cancel: (texts.cancel, |app: &mut App| app.agents.leaving = None),
            act: Some((texts.sign_out, App::sign_out)),
            harmless: false,
        }
        .show(look, layer);
    }
}

fn naming(name: &TextEdit, look: &Look, layer: &mut Vec<El>) {
    let (theme, texts) = (&look.theme, look.texts);
    let close = |app: &mut App| app.agents.renaming = None;
    let field = TextInput::new(name)
        .label(texts.account_name)
        .placeholder(texts.account_name)
        .width(None)
        .on_edit(|app: &mut App| match &mut app.agents.renaming {
            Some((_, name)) => name,
            None => &mut app.list.search,
        })
        .on_submit(|app: &mut App, _| app.rename_account())
        .build(&theme.kit)
        .key(FIELD);
    let ready = !name.text.trim().is_empty();
    let body = col().w_full().gap(16.0).child(field).child(
        row()
            .key("buttons")
            .w_full()
            .gap(8.0)
            .child(spacer())
            .child(button(look, texts.cancel, false, true, close).key("cancel"))
            .child(button(look, texts.rename, true, ready, App::rename_account).key("act")),
    );
    Dialog::new("rename-account", texts.account_name)
        .layer_margin(size::DIALOG_MARGIN)
        .open(true)
        .width(480.0)
        .fit()
        .body_padded(true)
        .on_close(close)
        .child(body)
        .build(&theme.kit, layer);
}

fn sign_in(app: &App, signing: &Signing, look: &Look, layer: &mut Vec<El>) {
    let (theme, texts) = (&look.theme, look.texts);
    let known = app.terminals.iter().find(|it| it.id == signing.terminal);
    let ended = known.filter(|it| it.ended).map(|it| it.code);
    let body = col()
        .w_full()
        .min_h(0.0)
        .shrink()
        .child({
            let why = match (&signing.server, signing.claude) {
                (Some(_), true) => texts.server_sign_in_claude,
                (Some(_), false) => texts.server_sign_in_detail,
                (None, _) => texts.sign_in_detail,
            };
            text(why).key("why").font(font::UI).color(theme.muted).wrap().px(18.0).pb(8.0)
        })
        .child(
            col()
                .key("screen-place")
                .w_full()
                .h(380.0)
                // Lower in a low window, where the dialog has less room than that.
                .min_h(120.0)
                .shrink()
                .child(crucible_terminal::terminal(app, look, SIGN_IN, ended)),
        );
    Dialog::new("sign-in-dialog", format!("{}: {}", texts.sign_in, signing.name))
        .layer_margin(size::DIALOG_MARGIN)
        .open(true)
        .width(700.0)
        .fit()
        .on_close(App::end_signing)
        .child(body)
        .build(&theme.kit, layer);
}
