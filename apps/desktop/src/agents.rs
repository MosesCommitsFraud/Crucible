//! The settings page about the agents' accounts: which there are, signing in, and more of the same agent.

use crucible_kit::{Look, button, icon_button, panel, working};
use std::collections::HashMap;

use crucible_proto::{
    Account, Call, ModelClass, ProjectId, ServerState, TerminalId, TerminalPlace, ThreadId,
};
use crucible_terminal::{Access, Pane, SCREEN};
use crucible_theme::{font, icons, size};
use rune::{Cursor, El, TextEdit, Tx, col, el, icon, row, spacer, text};
use rune_kit::{Dialog, SegmentedControl, Switch, TextInput};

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
    /// Whose models are listed.
    pub listed: Option<String>,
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
            self.agents.listed = Some(account.clone());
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
        if let Some(link) = &self.link {
            link.writing(None);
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

    fn sign_in_server(&mut self, account: &str, server: &str) {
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

/// Below this much room the list stands above the details and not beside them.
const BESIDE: f32 = 760.0;
/// How wide the list is beside the details.
const LIST: f32 = 236.0;

/// The account whose details are shown: the one that was pressed, or the first.
fn chosen(app: &App) -> Option<&Account> {
    let pressed = app.agents.listed.as_ref().and_then(|id| app.accounts.iter().find(|it| it.id == *id));
    pressed.or_else(|| app.accounts.first())
}

/// What an account is good for right now, in a word or two.
fn state(app: &App, account: &Account, look: &Look) -> String {
    let texts = look.texts;
    match (&account.problem, &account.version) {
        _ if account.missing => texts.not_installed.into(),
        (Some(_), _) => texts.needs_attention.into(),
        _ if account.same_as.is_some() => same_login(app, account, look),
        (None, Some(version)) => version.clone(),
        (None, None) => texts.ready.into(),
    }
}

/// Which other account is signed in as the same person.
fn same_login(app: &App, account: &Account, look: &Look) -> String {
    let other = app.accounts.iter().find(|it| Some(&it.id) == account.same_as.as_ref());
    look.texts.same_login.replacen("{}", other.map_or("", |it| it.name.as_str()), 1)
}

/// All accounts in a list, and everything about the chosen one beside it.
pub fn page(app: &App, look: &Look, room: f32) -> Vec<El> {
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
    let chosen = chosen(app);
    let entries =
        app.accounts.iter().map(|it| entry(app, it, chosen.is_some_and(|chosen| chosen.id == it.id), look));
    let list = col()
        .key("all")
        .w_full()
        .px(6.0)
        .py(6.0)
        .gap(2.0)
        .role("list")
        .label(texts.providers)
        .children(entries);
    let list = panel(look, [list]).key("list");
    let detail = col()
        .key("detail")
        .min_w(0.0)
        .children(chosen.map(|it| detail(app, it, look, room)).unwrap_or_default());
    let both = if room >= BESIDE {
        row().key("both").w_full().gap(16.0).items_start().child(list.w(LIST)).child(detail.w(0.0).grow(1.0))
    } else {
        col().key("both").w_full().gap(16.0).child(list).child(detail.w_full())
    };
    vec![head, both]
}

/// One account in the list.
fn entry(app: &App, account: &Account, chosen: bool, look: &Look) -> El {
    let theme = &look.theme;
    let state = state(app, account, look);
    let wrong = account.missing || account.problem.is_some() || account.same_as.is_some();
    let sign = if wrong {
        icon(&icons::ALERT_TRIANGLE, 14.0).key("wrong").color(theme.attention).a11y_hidden()
    } else {
        el().key("fine").size(7.0, 7.0).radius(4.0).fill(theme.accent).a11y_hidden()
    };
    let id = account.id.clone();
    let line = row()
        .key(account.id.clone())
        .w_full()
        .min_h(48.0)
        .px(10.0)
        .py(6.0)
        .gap(10.0)
        .center_y()
        .radius(size::CONTROL_RADIUS)
        .cursor(Cursor::Pointer)
        .role("button")
        .label(format!("{}, {state}", account.name))
        .a11y_selected(chosen)
        .focusable(true)
        .on_press(move |app: &mut App| {
            app.agents.listed = Some(id.clone());
            app.look_at_extensions();
        })
        .child(emblem::agent_tile(&account.provider, look, 28.0))
        .child(
            col()
                .key("about")
                .grow(1.0)
                .min_w(0.0)
                .child(text(account.name.clone()).key("name").font(font::UI).color(theme.text).truncate())
                .child(text(state).key("state").font(font::SMALL).color(theme.muted).truncate()),
        )
        .child(sign);
    if chosen { line.fill(theme.raised) } else { line.hover(theme.raised) }
}

/// Everything about one account: whether it can be used, its login, and its models.
fn detail(app: &App, account: &Account, look: &Look, room: f32) -> Vec<El> {
    let (theme, texts) = (&look.theme, look.texts);
    let id = account.id.clone();
    let first = app.accounts.iter().find(|it| !it.own && it.provider == account.provider);
    let of = first.filter(|_| account.own).map(|it| it.name.as_str());
    let title = row()
        .key("title")
        .w_full()
        .px(14.0)
        .pb(14.0)
        .gap(12.0)
        .center_y()
        .child(emblem::agent_tile(&account.provider, look, 34.0))
        .child(
            col()
                .key("about")
                .grow(1.0)
                .min_w(0.0)
                .child(text(account.name.clone()).key("name").font(font::TITLE_SMALL).color(theme.text))
                .children(of.map(|it| text(it.to_owned()).key("of").font(font::SMALL).color(theme.muted))),
        );

    // Whether its program is there, and whether it can be used.
    let unchecked = account.unchecked.as_ref().map(|it| {
        let how = if it.newer { texts.version_newer } else { texts.version_older };
        format!("{how} ({})", it.checked)
    });
    let install = guide(&account.provider).filter(|_| account.missing).map(|guide| {
        button(look, texts.install, false, true, move |_: &mut App, tx: &mut Tx| drop(tx.open_url(guide)))
            .key("install")
            .help(guide)
    });
    let version = match &account.version {
        _ if account.missing => texts.not_installed,
        Some(version) => version.as_str(),
        None => texts.version_unknown,
    };
    let program = line(look, texts.program, unchecked.as_deref())
        .key("program")
        .child(text(version.to_owned()).key("version").font(font::SMALL).color(theme.muted))
        .children(install);
    let sign_in = (account.signs_in && account.problem.is_some()).then(|| {
        let id = id.clone();
        button(look, texts.sign_in, true, app.link.is_some(), move |app: &mut App, tx: &mut Tx| {
            app.sign_in(&id, false);
            tx.focus_when_shown_in(KEY, SCREEN, false);
        })
        .key("sign-in")
    });
    let usable = match account.problem.as_deref().filter(|_| !account.missing) {
        Some(problem) => line(look, texts.needs_attention, Some(problem))
            .key("problem")
            .child(icon(&icons::ALERT_TRIANGLE, size::ICON).color(theme.attention).label(texts.failed))
            .children(sign_in),
        None if account.missing => line(look, texts.not_installed, Some(texts.install_detail)).key("problem"),
        None if account.same_as.is_some() => {
            let id = id.clone();
            let again =
                button(look, texts.sign_in, false, app.link.is_some(), move |app: &mut App, tx: &mut Tx| {
                    app.sign_in(&id, false);
                    tx.focus_when_shown_in(KEY, SCREEN, false);
                });
            line(look, &same_login(app, account, look), Some(texts.same_login_detail))
                .key("same-login")
                .children((account.signs_in && account.own).then(|| again.key("sign-in")))
        }
        None => line(look, texts.ready, Some(texts.ready_detail)).key("ready"),
    };

    // What can be done with its login.
    let mut login = Vec::new();
    if account.own {
        let (id, name) = (id.clone(), account.name.clone());
        let rename = button(look, texts.rename, false, true, move |app: &mut App, tx: &mut Tx| {
            app.agents.renaming = Some((id.clone(), TextEdit::new(name.clone())));
            tx.focus_when_shown(FIELD, false);
        });
        login.push(
            line(look, texts.account_name, Some(&account.name)).key("name").child(rename.key("rename")),
        );
    }
    if account.signs_in && !account.own && !account.only {
        let provider = account.provider.clone();
        let more = button(look, texts.add, false, app.link.is_some(), move |app: &mut App, tx: &mut Tx| {
            app.add_account(&provider, tx);
        });
        login.push(
            line(look, texts.add_account, Some(texts.add_account_detail)).key("add").child(more.key("more")),
        );
    }
    if !account.signs_in {
        login.push(line(look, texts.own_login, Some(texts.own_login_detail)).key("own-login"));
    }
    if account.own {
        let id = id.clone();
        let remove = button(look, texts.remove, false, true, move |app: &mut App, _: &mut Tx| {
            app.agents.removing = Some(id.clone());
        });
        login.push(
            line(look, texts.remove_account, Some(texts.remove_account_detail))
                .key("remove")
                .child(remove.key("remove")),
        );
    }

    let state = [program, usable].into_iter().chain(crate::usage::access(app, account, look));
    let mut all = vec![
        title,
        group(look, "state", Some(texts.status), state.collect()),
        group(look, "login", Some(texts.account), login),
    ];
    if !account.models.is_empty() {
        all.push(group(
            look,
            "models",
            Some(&offered(app, account, look)),
            models(app, account, look, (room < BESIDE).then_some(room)),
        ));
    }
    all.push(group(look, "servers", Some(texts.mcp_servers), servers(app, account, look)));
    all.push(group(look, "skills", Some(texts.skills), skills(app, account, look)));
    all.push(group(look, "plugins", Some(texts.plugins), plugins(app, account, look)));
    if let Some(limits) = &app.agents.task_limits {
        let chosen = limits.get(&account.id).copied();
        let at = TASK_CHOICES.iter().position(|it| *it == chosen);
        let names: Vec<String> = TASK_CHOICES
            .iter()
            .map(|it| it.map_or_else(|| texts.as_many.to_owned(), |it| it.to_string()))
            .collect();
        let names: Vec<&str> = names.iter().map(String::as_str).collect();
        let limit = crate::settings::setting(
            look,
            "limit",
            texts.account_tasks,
            Some(texts.account_tasks_detail),
            &names,
            (at, Some(0)),
            App::limit_tasks,
        );
        all.push(group(look, "tasks", Some(texts.tasks), vec![limit]));
    }
    all
}

/// Each of a kind once, from the project in front first, then from the others.
fn reported<'a, T>(
    app: &'a App,
    account: &Account,
    known: &'a HashMap<(String, Option<ProjectId>), Vec<T>>,
    name: impl Fn(&T) -> &str,
) -> Vec<&'a T> {
    let here = app.project();
    let mut lists: Vec<_> = known.iter().filter(|it| it.0.0 == account.id).collect();
    lists.sort_by_key(|it| (it.0.1 != here, it.0.1.is_some(), it.0.1));
    let mut all: Vec<&T> = Vec::new();
    for it in lists.into_iter().flat_map(|it| it.1) {
        if !all.iter().any(|known| name(known) == name(it)) {
            all.push(it);
        }
    }
    all
}

/// The MCP servers the agent named last, with their state.
fn servers(app: &App, account: &Account, look: &Look) -> Vec<El> {
    let (theme, texts) = (&look.theme, look.texts);
    let found = reported(app, account, &app.mcp, |it| &it.name);
    if found.is_empty() {
        return vec![line(look, texts.none_reported, Some(texts.reported_detail)).key("none")];
    }
    let rows = found.into_iter().enumerate().map(|(at, server)| {
        let (said, color) = match server.state {
            ServerState::Ready => (texts.server_ready, theme.accent),
            ServerState::Starting => (texts.server_starting, theme.muted),
            ServerState::SignIn => (texts.server_sign_in, theme.attention),
            ServerState::Failed => (texts.failed, theme.error),
            ServerState::Off => (texts.server_off, theme.muted),
            ServerState::Unknown => (texts.version_unknown, theme.muted),
        };
        let tools = (!server.tools.is_empty()).then(|| (texts.tools_count)(server.tools.len()));
        let detail = match (&server.problem, tools) {
            (Some(problem), _) => problem.clone(),
            (None, Some(tools)) => format!("{tools}: {}", server.tools.join(", ")),
            (None, None) => String::new(),
        };
        let (said, color) =
            if server.switched_off { (texts.server_switched_off, theme.muted) } else { (said, color) };
        let state = row()
            .key("state")
            .gap(6.0)
            .center_y()
            .child(el().key("light").size(7.0, 7.0).radius(4.0).fill(color).a11y_hidden())
            .child(text(said).font(font::SMALL).color(theme.muted));
        let (id, name, on) = (account.id.clone(), server.name.clone(), !server.switched_off);
        let switch = Switch::new(on)
            .key("switch")
            .label(format!("{}: {}", texts.server_use, server.name))
            .hide_label()
            .on_toggle(move |app: &mut App| app.switch_server(&id, &name, !on))
            .build(&look.theme.kit)
            .min_h(size::TARGET)
            .center_y();
        let sign_in = (server.state == ServerState::SignIn && !server.switched_off).then(|| {
            let (id, name) = (account.id.clone(), server.name.clone());
            button(look, texts.server_sign_in_now, false, true, move |app: &mut App| {
                app.sign_in_server(&id, &name)
            })
            .key("sign-in")
        });
        line(look, &server.name, (!detail.is_empty()).then_some(detail.as_str()))
            .key(format!("server-{at}"))
            .child(state)
            .children(sign_in)
            .child(switch)
    });
    rows.collect()
}

/// The plugins the agent named last, each with a switch.
fn plugins(app: &App, account: &Account, look: &Look) -> Vec<El> {
    let texts = look.texts;
    if account.provider != "claude" {
        return vec![line(look, texts.plugins_only_claude, None).key("only-claude")];
    }
    let found = reported(app, account, &app.plugins, |it| &it.id);
    if found.is_empty() {
        return vec![line(look, texts.none_reported, Some(texts.reported_detail)).key("none")];
    }
    let rows = found.into_iter().enumerate().map(|(at, plugin)| {
        let (id, on) = (plugin.id.clone(), !plugin.switched_off);
        let account_id = account.id.clone();
        let switch = Switch::new(on)
            .key("switch")
            .label(format!("{}: {}", texts.plugin_use, plugin.name))
            .hide_label()
            .on_toggle(move |app: &mut App| app.switch_plugin(&account_id, &id, !on))
            .build(&look.theme.kit)
            .min_h(size::TARGET)
            .center_y();
        let off = plugin
            .switched_off
            .then(|| text(texts.skill_switched_off).key("off").font(font::SMALL).color(look.theme.muted));
        line(look, &plugin.name, Some(plugin.id.as_str()))
            .key(format!("plugin-{at}"))
            .children(off)
            .child(switch)
    });
    rows.collect()
}

/// The skills the agent named last.
fn skills(app: &App, account: &Account, look: &Look) -> Vec<El> {
    let texts = look.texts;
    let mut found = reported(app, account, &app.skills, |it| &it.name);
    // Its commands are told along with them, but there is nothing to switch.
    found.retain(|it| it.source.is_some());
    if found.is_empty() {
        return vec![line(look, texts.none_reported, Some(texts.reported_detail)).key("none")];
    }
    // Only Claude Code can leave out one skill.
    let switchable = account.provider == "claude";
    let rows = found.into_iter().enumerate().map(|(at, skill)| {
        let detail = (!skill.detail.is_empty()).then_some(skill.detail.as_str());
        let (id, name, on) = (account.id.clone(), skill.name.clone(), !skill.switched_off);
        let switch = switchable.then(|| {
            Switch::new(on)
                .key("switch")
                .label(format!("{}: {}", texts.skill_use, skill.name))
                .hide_label()
                .on_toggle(move |app: &mut App| app.switch_skill(&id, &name, !on))
                .build(&look.theme.kit)
                .min_h(size::TARGET)
                .center_y()
        });
        let off = skill
            .switched_off
            .then(|| text(texts.skill_switched_off).key("off").font(font::SMALL).color(look.theme.muted));
        line(look, &skill.text, detail).key(format!("skill-{at}")).children(off).children(switch)
    });
    let note = (!switchable).then(|| line(look, texts.skills_only_claude, None).key("only-claude"));
    rows.chain(note).collect()
}

impl App {
    /// Switches it at once here, and for the sessions that start from now on in the daemon.
    fn switch_server(&mut self, account: &str, name: &str, on: bool) {
        for (_, servers) in self.mcp.iter_mut().filter(|it| it.0.0 == account) {
            for server in servers.iter_mut().filter(|it| it.name == name) {
                server.switched_off = !on;
            }
        }
        if let Some(link) = &self.link {
            link.switch_server(account.to_owned(), name.to_owned(), on);
        }
    }

    /// Switches it at once here, and for the sessions that start from now on in the daemon.
    fn switch_plugin(&mut self, account: &str, id: &str, on: bool) {
        for (_, plugins) in self.plugins.iter_mut().filter(|it| it.0.0 == account) {
            for plugin in plugins.iter_mut().filter(|it| it.id == id) {
                plugin.switched_off = !on;
            }
        }
        if let Some(link) = &self.link {
            link.switch_plugin(account.to_owned(), id.to_owned(), on);
        }
    }

    /// Switches it at once here, and for the sessions that start from now on in the daemon.
    fn switch_skill(&mut self, account: &str, name: &str, on: bool) {
        for (_, skills) in self.skills.iter_mut().filter(|it| it.0.0 == account) {
            for skill in skills.iter_mut().filter(|it| it.name == name) {
                skill.switched_off = !on;
            }
        }
        if let Some(link) = &self.link {
            link.switch_skill(account.to_owned(), name.to_owned(), on);
        }
    }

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

/// How many of an account's models are in the choice.
fn offered(app: &App, account: &Account, look: &Look) -> String {
    let hidden = |model: &str| app.hidden.iter().any(|it| it.0 == account.id && it.1 == model);
    let shown = account.models.iter().filter(|it| !hidden(&it.id)).count();
    let said = look.texts.models_offered.replacen("{}", &shown.to_string(), 1);
    format!("{} · {}", look.texts.models, said.replacen("{}", &account.models.len().to_string(), 1))
}

/// Each model of an account, and whether it is offered where a model is chosen.
/// How wide the choice of a class is beside a model's name.
const CLASSES: f32 = 360.0;

/// Narrow, with the width of the page, the class goes under the model's name, as chips where its choices do not fit
/// in one row.
fn models(app: &App, account: &Account, look: &Look, narrow: Option<f32>) -> Vec<El> {
    let is_hidden = |model: &str| app.hidden.iter().any(|it| it.0 == account.id && it.1 == model);
    let list = account.models.iter().map(|model| {
        let (offered, of) = (!is_hidden(&model.id), (account.id.clone(), model.id.clone()));
        let switch = Switch::new(offered)
            .key("choice")
            .label(model.name.clone())
            .hide_label()
            .on_toggle_tx(move |app: &mut App, _: &mut Tx| {
                if !app.hidden.remove(&of) {
                    app.hidden.insert(of.clone());
                }
            })
            .build(&look.theme.kit)
            .min_h(size::TARGET)
            .center_y();
        let class = app.agents.classes.as_ref().map(|classes| -> El {
            let now = classes.iter().find(|it| it.account == account.id && it.model == model.id);
            let at = now
                .and_then(|now| ModelClass::ALL.iter().position(|it| *it == now.class))
                .map_or(0, |it| it + 1);
            let texts = look.texts;
            let names = [
                texts.class_none,
                texts.class_strong,
                texts.class_medium,
                texts.class_cheap,
                texts.class_local,
            ];
            let of = (account.id.clone(), model.id.clone());
            if let Some(room) = narrow {
                return crate::settings::choice(look, "class", texts.model_class, &names, at, room - 64.0, {
                    move |app: &mut App, at| {
                        let class = at.checked_sub(1).and_then(|it| ModelClass::ALL.get(it).copied());
                        app.classify(&of.0, &of.1, class);
                    }
                });
            }
            SegmentedControl::new(&names, Some(at))
                .key("class")
                .label(texts.model_class)
                // Narrow, it shares the width; wide, each choice is as wide as the widest.
                .width(None)
                .look(look.theme.segmented())
                .on_pick(move |app: &mut App, at, _| {
                    let class = at.checked_sub(1).and_then(|it| ModelClass::ALL.get(it).copied());
                    app.classify(&of.0, &of.1, class);
                })
                .build(&look.theme.kit)
        });
        let class = class.map(|it| if narrow.is_some() { it } else { it.w(CLASSES) });
        let key = format!("model-{}-{}", account.id, model.id);
        if narrow.is_some() {
            let class = class.map(|it| row().key("classes").w_full().px(14.0).pb(10.0).child(it));
            col()
                .key(key)
                .w_full()
                .child(line(look, &model.name, None).key("line").child(switch))
                .children(class)
        } else {
            line(look, &model.name, None).key(key).children(class).child(switch)
        }
    });
    list.collect()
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
