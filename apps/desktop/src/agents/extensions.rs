//! What the agents bring along by themselves, account by account: MCP servers, skills and plugins, and the switches for
//! them.

use std::collections::HashMap;

use crucible_kit::{Look, button};
use crucible_proto::{Account, ProjectId, ServerState};
use crucible_theme::{font, size};
use rune::{El, el, row, text};
use rune_kit::Switch;

use crate::app::App;
use crate::settings::line;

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
pub fn servers(app: &App, account: &Account, look: &Look) -> Vec<El> {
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
pub fn plugins(app: &App, account: &Account, look: &Look) -> Vec<El> {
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
pub fn skills(app: &App, account: &Account, look: &Look) -> Vec<El> {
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
}
