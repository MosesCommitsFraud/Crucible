//! The settings page about the agents' accounts: which there are, signing in, and more of the same agent.

use crucible_kit::{Look, button, icon_button, working};
use crucible_proto::{Account, Call, TerminalId, TerminalPlace};
use crucible_terminal::{Access, Pane, SCREEN};
use crucible_theme::{font, icons, size};
use rune::{Cursor, El, TextEdit, Tx, col, icon, row, spacer, text};
use rune_kit::{Dialog, Switch, TextInput};

use crate::app::App;
use crate::confirm::Confirm;
use crate::emblem;
use crate::settings::{group, led, line};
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
fn guide(provider: &str) -> Option<&'static str> {
    match provider {
        "claude" => Some("https://code.claude.com/docs/en/setup"),
        "codex" => Some("https://developers.openai.com/codex/cli"),
        "opencode" => Some("https://opencode.ai/docs/"),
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
    /// Whose models are listed.
    pub listed: Option<String>,
    /// The account that was added and then not signed in to. It goes again, unless it is signed in after all.
    pub given_up: Option<String>,
    /// The account that is about to be removed.
    pub removing: Option<String>,
    pub signing: Option<Signing>,
}

/// The agent's own program signs the user in.
pub struct Signing {
    pub account: String,
    pub name: String,
    /// Whether the account was only added for this.
    pub fresh: bool,
    pub terminal: TerminalId,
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
            self.sign_in(&account, true);
        }
        if checked && let Some(account) = self.agents.given_up.take() {
            let open = self.accounts.iter().any(|it| it.id == account && it.problem.is_some());
            if let Some(link) = self.link.as_ref().filter(|_| open) {
                link.accounts(Call::RemoveAccount { account });
            }
        }
    }

    pub fn check_accounts(&mut self) {
        if let Some(link) = &self.link {
            self.agents.checking = true;
            link.accounts(Call::CheckAccounts);
        }
    }

    /// Its name can wait until after signing in.
    fn add_account(&mut self, provider: &str, tx: &mut Tx) {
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

    fn sign_in(&mut self, account: &str, fresh: bool) {
        let Some(name) = self.accounts.iter().find(|it| it.id == account).map(|it| it.name.clone()) else {
            return;
        };
        let Some(link) = &self.link else { return };
        let terminal = TerminalId::new();
        link.open_terminal(terminal, TerminalPlace::Machine, ROOM, None, None, Some(account.to_owned()));
        self.agents.signing =
            Some(Signing { account: account.to_owned(), name, fresh, terminal, pane: None });
    }

    /// Once the program is done, the terminal goes away by itself.
    pub fn look_at_signing(&mut self) {
        let Some(signing) = &self.agents.signing else { return };
        let (id, followed) = (signing.terminal, signing.pane.is_some());
        let there = self.terminals.iter().any(|it| it.id == id);
        if there && !followed {
            let pane = self.follow_terminal(id);
            if let Some(signing) = &mut self.agents.signing {
                signing.pane = Some(pane);
            }
        } else if followed && !there {
            self.agents.signing = None;
            self.check_accounts();
        }
    }

    /// Also if the user gave up. Only the program knows how far they got.
    pub fn end_signing(&mut self) {
        if let Some(signing) = self.agents.signing.take() {
            self.close_terminal(signing.terminal);
            self.agents.given_up = signing.fresh.then_some(signing.account);
            self.check_accounts();
        }
    }
}

pub fn page(app: &App, look: &Look) -> Vec<El> {
    let (theme, texts) = (&look.theme, look.texts);
    let head = row()
        .key("head")
        .w_full()
        .pb(12.0)
        .gap(8.0)
        .center_y()
        .child(
            text(texts.agents_detail).key("detail").font(font::UI).color(theme.muted).wrap().w(0.0).grow(1.0),
        )
        .children(app.agents.checking.then(|| working(look, theme.muted)))
        .child(
            button(look, texts.check_again, false, !app.agents.checking, App::check_accounts).key("check"),
        );
    let rows = app.accounts.iter().map(|it| agent(app, it, look)).collect();
    let mut page = vec![head, group(look, "all", None, rows)];
    let choices: Vec<_> = app.accounts.iter().filter(|it| it.models.len() > 1).collect();
    if !choices.is_empty() {
        let rows = choices.into_iter().flat_map(|it| models(app, it, look)).collect();
        page.push(group(look, "models", Some(texts.models), rows));
    }
    page
}

/// How many models of an account are offered, and which once that is opened.
fn models(app: &App, account: &Account, look: &Look) -> Vec<El> {
    let (theme, texts) = (&look.theme, look.texts);
    let open = app.agents.listed.as_ref() == Some(&account.id);
    let is_hidden = |model: &str| app.hidden.iter().any(|it| it.0 == account.id && it.1 == model);
    let shown = account.models.iter().filter(|it| !is_hidden(&it.id)).count();
    let said = texts.models_offered.replacen("{}", &shown.to_string(), 1);
    let said = said.replacen("{}", &account.models.len().to_string(), 1);
    let chevron = if open { &icons::CHEVRON_DOWN } else { &icons::CHEVRON_RIGHT };
    let id = account.id.clone();
    let head = line(look, &account.name, None)
        .child(text(said.clone()).key("count").font(font::SMALL).color(theme.muted))
        .child(icon(chevron, 14.0).color(theme.muted).a11y_hidden());
    let head = led(emblem::agent(&account.provider, look, 22.0), head)
        .key(format!("models-{id}"))
        .cursor(Cursor::Pointer)
        .role("button")
        .label(format!("{}, {said}", account.name))
        .expanded(open)
        .focusable(true)
        .on_press(move |app: &mut App| {
            app.agents.listed = (app.agents.listed.as_ref() != Some(&id)).then(|| id.clone());
        });
    let list = account.models.iter().filter(|_| open).map(|model| {
        let (offered, of) = (!is_hidden(&model.id), (account.id.clone(), model.id.clone()));
        let switch = Switch::new(offered)
            .key("choice")
            .label(model.name.clone())
            .hide_label()
            .flat()
            .on_toggle_tx(move |app: &mut App, _: &mut Tx| {
                if !app.hidden.remove(&of) {
                    app.hidden.insert(of.clone());
                }
            })
            .build(&theme.kit);
        row()
            .key(format!("model-{}-{}", account.id, model.id))
            .w_full()
            .pl(38.0)
            .child(line(look, &model.name, None).w(0.0).grow(1.0).child(switch))
    });
    std::iter::once(head).chain(list).collect()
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
    let more = (account.signs_in && !account.own).then(|| {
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
        .child(
            text(texts.sign_in_detail).key("why").font(font::UI).color(theme.muted).wrap().px(18.0).pb(8.0),
        )
        .child(
            col()
                .key("screen-place")
                .w_full()
                .h(380.0)
                .child(crucible_terminal::terminal(app, look, SIGN_IN, ended)),
        );
    Dialog::new("sign-in-dialog", format!("{}: {}", texts.sign_in, signing.name))
        .open(true)
        .width(700.0)
        .fit()
        .on_close(App::end_signing)
        .child(body)
        .build(&theme.kit, layer);
}
