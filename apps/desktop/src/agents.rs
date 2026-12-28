//! The agents' accounts: which there are, signing in, and more of the same agent. Their page is in the settings.

pub mod adding;
pub mod care;
pub mod coloring;
pub mod extensions;
pub mod models;
pub mod note;

use std::collections::{BTreeSet, HashMap};

use crucible_kit::Look;
use crucible_proto::{Account, Call, ModelClass, TerminalId, ThreadId};
use crucible_terminal::{Access, Pane, SCREEN};
use crucible_theme::{font, size};
use rune::{El, TextEdit, Tx, col, text};
use rune_kit::{Dialog, MenuState};

use crate::app::App;
use crate::confirm::Confirm;
use crate::settings::{provider_dialogs, setting};
use crate::terminals::TERMINAL;

const KEY: &str = "sign-in-terminal";
/// The size of the terminal for signing in.
const ROOM: (u16, u16) = (80, 20);

const SIGN_IN: Access<App> = Access {
    key: KEY,
    read: |app| app.agents.signing.as_ref()?.pane.as_ref().map(|it| &it.1),
    write: |app| app.agents.signing.as_mut()?.pane.as_mut().map(|it| &mut it.1),
    // There is no message it could go into.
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
    /// The servers that say what is left of quotas, while one is added or removed.
    pub quotas: crate::settings::AskedQuotas,
    /// The agent that gets another account. Signing in starts as soon as that is there.
    pub adding: Option<String>,
    /// The account that is written down in the dialog for another one.
    pub draft: Option<adding::Draft>,
    /// Whose details are shown.
    pub listed: Option<String>,
    /// Whether they are shown instead of the list, where there is no room for both.
    pub step: bool,
    /// What its models are looked through for.
    pub filter: TextEdit,
    /// Models that were just switched off or on, and whether they were hidden before. They keep their place until
    /// the list is opened again.
    pub placed: HashMap<(String, String), bool>,
    pub custom: models::Custom,
    /// The accounts whose choices about models were given to the daemon.
    pub handed: BTreeSet<String>,
    /// The list of classes of each model.
    pub classing: HashMap<(String, String), MenuState>,
    pub care: care::Care,
    pub coloring: Option<coloring::Coloring>,
    /// The mail address of the account on the page can be read.
    pub email_shown: bool,
    /// The account that is about to be signed out.
    pub leaving: Option<String>,
    /// What was said about an account over the conversation and put away, until the window closes.
    pub put_away: std::collections::HashSet<note::Said>,
    /// The account that was added and then not signed in to. It goes again, unless it is signed in after all.
    pub given_up: Option<String>,
    /// The account that is about to be removed.
    pub removing: Option<String>,
    pub signing: Option<Signing>,
    /// The sessions that an added agent keeps itself.
    pub sessions: crate::settings::Sessions,
    /// How many subagents of each limited account may work at once, once the daemon said it.
    pub task_limits: Option<std::collections::BTreeMap<String, u32>>,
    /// Which models are in which class, once the daemon said it.
    pub classes: Option<Vec<crucible_proto::ClassModel>>,
}

/// The agent's own program signs the user in.
pub struct Signing {
    /// The computer it is on, `None` for this one.
    pub home: crate::handing::Home,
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
        self.hand_over_models();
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

    pub fn check_accounts_at(&mut self, home: &crate::handing::Home) {
        match (home, &self.link) {
            (None, _) => self.check_accounts(),
            (Some(_), Some(link)) => link.accounts_at(home.as_deref(), Call::CheckAccounts),
            (Some(_), None) => {}
        }
    }

    /// Its name can wait until after signing in.
    pub fn add_account(&mut self, provider: &str, tx: &mut Tx) {
        if let Some(link) = &self.link {
            link.accounts(Call::AddAccount {
                provider: provider.to_owned(),
                name: String::new(),
                account: String::new(),
                setup: None,
                acp: None,
            });
            self.agents.adding = Some(provider.to_owned());
            tx.focus_when_shown_in(KEY, SCREEN, false);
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

    /// The same on another computer, or on this one for `None`.
    pub fn start_signing_at(&mut self, home: crate::handing::Home, account: &str, tx: &mut Tx) {
        self.sign_in_at(home, account, false);
        tx.focus_when_shown_in(KEY, SCREEN, false);
    }

    fn sign_in(&mut self, account: &str, fresh: bool) {
        self.sign_in_at(None, account, fresh);
    }

    fn sign_in_at(&mut self, home: crate::handing::Home, account: &str, fresh: bool) {
        let name = self.accounts_at(&home).iter().find(|it| it.id == account).map(|it| it.name.clone());
        let Some(name) = name else { return };
        let Some(link) = &self.link else { return };
        let terminal = TerminalId::new();
        link.sign_in(home.as_deref(), terminal, ROOM, account.to_owned());
        self.agents.signing = Some(Signing {
            home,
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
            home: None,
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
            let home = self.agents.signing.take().and_then(|it| it.home);
            self.check_accounts_at(&home);
        }
    }

    /// Also if the user gave up. Only the program knows how far they got.
    pub fn end_signing(&mut self) {
        if let Some(signing) = self.agents.signing.take() {
            self.end_terminal(signing.terminal);
            self.agents.given_up = signing.fresh.then_some(signing.account);
            self.check_accounts_at(&signing.home);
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

pub fn dialogs(app: &App, look: &Look, layer: &mut Vec<El>) {
    let texts = look.texts;
    provider_dialogs(app, look, layer);
    crate::settings::session_dialog(app, look, layer);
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
                (None, _) if signing.home.is_some() => texts.sign_in_detail_afar,
                (None, _) => texts.sign_in_detail,
            };
            text(why).key("why").font(font::UI).color(theme.muted).wrap().px(16.0).pb(8.0)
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
    let name = match &signing.home {
        Some(_) => format!("{} · {}", signing.name, app.name_of(&signing.home)),
        None => signing.name.clone(),
    };
    let dialog = Dialog::new("sign-in-dialog", format!("{}: {name}", texts.sign_in))
        .layer_margin(size::DIALOG_MARGIN)
        .open(true)
        .width(700.0)
        .fit()
        .on_close(App::end_signing)
        .child(body);
    crate::sheet::over(dialog, look, layer);
}
