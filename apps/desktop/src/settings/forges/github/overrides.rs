//! The rules for single owners and repositories of a server, and the account of one project.

use std::borrow::Cow;

use crucible_kit::{Button, Kind, Look, Size};
use crucible_proto::ProjectId;
use crucible_theme::{font, icons, size};
use rune::{El, TextStyle, Tx, col, icon, row, text};
use rune_kit::{Menu, MenuItem, Placement};

use super::super::super::lines::{List, held, line, ruled};
use crate::app::App;
use crate::rules::{About, Logins};

const WIDE: f32 = 224.0;
const NOTE: TextStyle = TextStyle { size: 11.0, line_height: 16.0, ..font::SMALL };

/// Nothing where there is only one account to choose from and no rule.
pub fn section(app: &App, host: &str, logins: &Logins, look: &Look, layer: &mut Vec<El>) -> Option<El> {
    let (t, texts) = (&look.theme.t, look.texts);
    let rules = logins.rules();
    if logins.usable.len() < 2 && rules.is_empty() {
        return None;
    }
    let title = text(texts.overrides_title).font(font::SMALL).color(t.muted_foreground);
    let head = row().key("head").w_full().gap(12.0).center_y().justify_between();
    let head = head.child(title).child(held(look, add(app, host, logins, look, layer)));
    let body = if rules.is_empty() {
        text(texts.no_overrides).key("none").font(font::SMALL).color(t.muted_foreground).wrap()
    } else {
        let line = t.border.alpha(t.border.a * 0.6);
        let rules = rules.into_iter().map(|it| rule(app, host, logins, it, look, layer)).collect();
        col()
            .key("rules")
            .w_full()
            .radius(size::CONTROL_RADIUS)
            .border(1.0, line)
            .children(ruled(look, rules))
    };
    Some(col().key("overrides").w_full().gap(8.0).child(head).child(body))
}

/// A slash would part the path of an element.
fn keyed(name: &str) -> String {
    name.replace('/', ":")
}

fn glyph(about: About) -> &'static rune::Icon {
    match about {
        About::Owner => &icons::USERS,
        About::Repository => &icons::BOOK_MARKED,
    }
}

fn add(app: &App, host: &str, logins: &Logins, look: &Look, layer: &mut Vec<El>) -> El {
    let texts = look.texts;
    let left = app.without_rule(host);
    let can = !left.is_empty() && logins.usable.len() > 1 && !logins.choice.off;
    let button = Button::new(texts.add_override).kind(Kind::Outline).size(Size::Xs).glyph(&icons::PLUS);
    if !can {
        return button.enabled(false).build(look, |_: &mut App| {}).key("add");
    }
    let state = app.forges.adding.get(host).cloned().unwrap_or_default();
    let whose = host.to_owned();
    let mut menu = Menu::new(format!("add-rule-{host}"))
        .label(texts.add_override)
        .trigger(button.build(look, |_: &mut App| {}))
        .placement(Placement::BottomEnd)
        .open_state(&state, move |app: &mut App| app.forges.adding.entry(whose.clone()).or_default());
    let mut last = None;
    for (about, name) in left {
        if last.replace(about) != Some(about) {
            let title = if about == About::Owner { texts.repository_owners } else { texts.repositories };
            menu = menu.group_label(title);
        }
        let item = MenuItem::new(name.clone()).key(format!("{about:?}-{name}")).icon(glyph(about));
        let host = host.to_owned();
        menu = menu.item(item.on_select(move |app: &mut App| app.add_rule(&host, about, &name)));
    }
    menu.build(&look.theme.kit, layer)
}

fn rule(
    app: &App,
    host: &str,
    logins: &Logins,
    (about, name, who): (About, &str, &str),
    look: &Look,
    layer: &mut Vec<El>,
) -> El {
    let (t, texts) = (&look.theme.t, look.texts);
    let gone = !logins.usable.contains(&who);
    let note = match about {
        _ if gone => Some((texts.override_gone.replace("{}", name), t.warning)),
        About::Owner => Some((texts.override_owner.to_owned(), t.muted_foreground)),
        About::Repository => None,
    };
    let note = note.map(|(said, ink)| text(said).key("note").font(NOTE).color(ink).wrap());
    let named = text(name.to_owned()).key("name").font(font::SMALL).color(t.foreground).truncate();
    let named = col().key("about").w(0.0).grow(1.0).child(named).children(note);
    let (key, label) = (format!("account-{host}-{}", keyed(name)), texts.account_for.replace("{}", name));
    let set = {
        let (host, name) = (host.to_owned(), name.to_owned());
        move |app: &mut App, who: Option<String>| app.set_rule(&host, about, &name, who)
    };
    let list = accounts(app, logins, Some(who), None, (key, &label), look, layer, set.clone());
    let list = if logins.choice.off { list.opacity(size::OFF).inert() } else { list };
    let remove = Button::sign(&icons::X, &texts.remove_override.replace("{}", name))
        .kind(Kind::GhostMuted)
        .size(Size::Xs)
        .enabled(!logins.choice.off)
        .build(look, move |app: &mut App| set(app, None))
        .key("remove");
    let sign = icon(glyph(about), 14.0).color(t.muted_foreground).a11y_hidden();
    row()
        .key(format!("rule-{}", keyed(name)))
        .w_full()
        .px(12.0)
        .py(8.0)
        .gap(12.0)
        .center_y()
        .child(sign)
        .child(named)
        .child(held(look, list))
        .child(held(look, remove))
}

/// Somebody who is signed in, or with `usual` whoever it is without a rule.
#[expect(clippy::too_many_arguments, reason = "a list of choices needs all of it")]
fn accounts(
    app: &App,
    logins: &Logins,
    who: Option<&str>,
    usual: Option<String>,
    (key, label): (String, &str),
    look: &Look,
    layer: &mut Vec<El>,
    choose: impl Fn(&mut App, Option<String>) + Clone + 'static,
) -> El {
    let (texts, shown) = (look.texts, app.forges.shown);
    let mut whose: Vec<Option<String>> = Vec::new();
    let mut names: Vec<Cow<'_, str>> = Vec::new();
    if let Some(usual) = usual {
        whose.push(None);
        names.push(usual.into());
    }
    for (at, it) in logins.usable.iter().enumerate() {
        whose.push(Some((*it).to_owned()));
        // Names are only written where they may be read.
        names.push(if shown { (*it).into() } else { format!("{} {}", texts.account, at + 1).into() });
    }
    // One that is gone stays what is chosen until something else is.
    if let Some(gone) = who.filter(|it| !logins.usable.contains(it)) {
        whose.push(Some(gone.to_owned()));
        names.push(if shown { gone.into() } else { texts.account_hidden.into() });
    }
    let chosen = whose.iter().position(|it| it.as_deref() == who);
    let names: Vec<&str> = names.iter().map(AsRef::as_ref).collect();
    let list = List { key: key.into(), name: label, choices: &names, chosen, wide: WIDE, picture: None };
    list.build(app, look, layer, move |app: &mut App, at, _: &mut Tx| {
        if let Some(who) = whose.get(at) {
            choose(app, who.clone());
        }
    })
}

/// As whom the repository of the project is asked for.
pub fn of_project(app: &App, project: ProjectId, look: &Look, layer: &mut Vec<El>) -> Option<El> {
    let (texts, shown) = (look.texts, app.forges.shown);
    let (host, path) = app.repository_of(project)?;
    let all = app.github_accounts()?;
    let choice = app.state.repos.hosts.get(&host);
    let logins = Logins::of(&host, all, choice);
    let own = logins.choice.repositories.get(&path).map(String::as_str);
    if logins.usable.len() < 2 && own.is_none() {
        return None;
    }
    let owner = path.split('/').next().unwrap_or_default();
    let gone = own.is_some_and(|it| !logins.usable.contains(&it));
    let forced = all.iter().find(|it| it.host == host && !it.variable.is_empty());
    let detail = match forced {
        Some(it) => texts.override_forced.replace("{}", &it.variable),
        None if gone => texts.override_stale.to_owned(),
        None => texts.project_account_detail.replace("{repository}", &path).replace("{owner}", owner),
    };
    let usual = match logins.asking(owner).filter(|_| shown) {
        Some(it) => texts.default_account_of.replace("{}", it),
        None => texts.default_account_short.to_owned(),
    };
    let set = {
        let (host, path) = (host.clone(), path.clone());
        move |app: &mut App, who: Option<String>| app.set_rule(&host, About::Repository, &path, who)
    };
    let (sign, said) =
        if shown { (&icons::EYE_OFF, texts.hide_accounts) } else { (&icons::EYE, texts.show_accounts) };
    let eye = Button::sign(sign, said)
        .kind(Kind::GhostMuted)
        .size(Size::Xs)
        .build(look, |app: &mut App| app.forges.shown = !app.forges.shown)
        .key("eye");
    let clear = gone.then(|| {
        let set = set.clone();
        let clear = Button::new(texts.clear_override).kind(Kind::Outline).size(Size::Xs);
        clear.build(look, move |app: &mut App| set(app, None)).key("clear")
    });
    let label = texts.account_for.replace("{}", &path);
    let who = own.filter(|_| !gone);
    let list = accounts(app, &logins, who, Some(usual), ("project-account".into(), &label), look, layer, set);
    let list = if logins.choice.off { list.opacity(size::OFF).inert() } else { list };
    let end = row().key("end").gap(4.0).center_y().child(eye).children(clear).child(list);
    Some(line(look, texts.github_account, Some(&detail)).key("project-account").child(end))
}
