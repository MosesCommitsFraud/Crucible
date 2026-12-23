//! A newer version of an agent's program, or the program itself where it is missing. Nothing is changed on the
//! computer before the user has seen the command.

use crucible_kit::{Button, Kind, Look, Size, spinner};
use crucible_proto::{Account, Install};
use crucible_theme::{font, icons, size};
use rune::{El, Icon, TextStyle, Tx, col, el, row, text};
use rune_kit::{Placement, Popover};

use super::super::lines::held;
use crate::agents::{care, guide};
use crate::app::App;
use crate::confirm::Confirm;
use crate::toasts::Tone;

/// The program, if it could be another one than now.
fn due<'a>(app: &'a App, account: &Account) -> Option<&'a Install> {
    let found = care::install(app, account).filter(|_| !account.off())?;
    (found.outdated || found.running.is_some() || found.place.is_none() || lacks(found)).then_some(found)
}

/// It is there, but not all of it. A newer version would bring the rest.
fn lacks(found: &Install) -> bool {
    found.broken && found.runs && !found.outdated
}

fn named(version: &str) -> String {
    if version.starts_with(|it: char| it.is_ascii_digit()) {
        format!("v{version}")
    } else {
        version.to_owned()
    }
}

fn what(it: &Install, look: &Look) -> String {
    match &it.newest {
        _ if it.place.is_none() => look.texts.install_named.replacen("{}", &it.name, 1),
        _ if lacks(it) => look.texts.reinstall_detail.to_owned(),
        Some(newest) => look.texts.update_brings.replacen("{}", &named(newest), 1),
        None => look.texts.update_brings_newest.to_owned(),
    }
}

/// Opens what there is to say about an update. Nothing where the program is up to date or missing.
pub fn sign(app: &App, account: &Account, list: bool, look: &Look, layer: &mut Vec<El>) -> Option<El> {
    let (t, texts) = (&look.theme.t, look.texts);
    let found = due(app, account).filter(|it| it.place.is_some())?;
    let place = (account.id.clone(), list);
    let open = app.agents.care.shown.as_ref() == Some(&place);
    if found.running.is_some() {
        let spinner = spinner(look, 14.0, t.muted_foreground);
        let said = format!("{}: {}", texts.is_updating, account.name);
        return Some(
            row()
                .key("update")
                .size(size::TARGET, size::TARGET)
                .my(if list { -2.0 } else { 0.0 })
                .center()
                .role("img")
                .label(said)
                .child(spinner),
        );
    }
    let (glyph, name) = if lacks(found) {
        (&icons::ALERT_TRIANGLE, texts.reinstall_needed)
    } else {
        (&icons::CIRCLE_ARROW_UP, texts.update_available)
    };
    let said = format!("{name}: {}", account.name);
    let trigger = Button::sign(glyph, name).said(&said).kind(Kind::GhostMuted).size(Size::Xs).on(open);
    let trigger = if lacks(found) { trigger.ink(t.warning) } else { trigger };
    let trigger = trigger.build(look, move |app: &mut App| {
        let shown = &mut app.agents.care.shown;
        *shown = if shown.as_ref() == Some(&place) { None } else { Some(place.clone()) };
    });
    let mut popover = Popover::new(format!("update-{}-{list}", account.id))
        .trigger(trigger.key("update").my(if list { -2.0 } else { 0.0 }))
        .label(name)
        .open(open)
        .placement(Placement::BottomEnd)
        .padding(16.0)
        .width(320.0)
        .on_close(|app: &mut App| app.agents.care.shown = None);
    if open {
        const TITLE: TextStyle = TextStyle { line_height: 17.5, ..font::HEADING };
        let title = text(name).key("title").font(TITLE).color(t.foreground);
        let detail = text(what(found, look)).key("detail").font(font::SMALL).color(t.muted_foreground);
        let about = col().key("about").w_full().gap(2.0).child(title).child(detail.wrap().wrap_anywhere());
        let act = act(app, account, true, look);
        let line = found.line.as_ref();
        let or = line.filter(|_| act.is_some()).map(|_| {
            let rule = || el().h(1.0).grow(1.0).fill(t.border).a11y_hidden();
            let words = text(texts.update_by_hand).font(font::TINY_MEDIUM).color(t.muted_foreground);
            row().key("or").w_full().gap(8.0).center_y().child(rule()).child(words).child(rule())
        });
        let line = line.map(|it| command(it, name, look));
        popover =
            popover.child(col().w_full().gap(12.0).child(about).children(act).children(or).children(line));
    }
    Some(popover.build(&look.theme.kit, layer))
}

/// A command to run by hand, with a button that copies it.
fn command(line: &str, provider: &str, look: &Look) -> El {
    const COMMAND: TextStyle = TextStyle { size: 11.0, line_height: 16.0, ..font::CODE };
    let t = &look.theme.t;
    let copied = line.to_owned();
    let title = look.texts.update_line_copied.replacen("{}", provider, 1);
    let about = look.texts.update_line_copied_detail;
    let copy = Button::sign(&icons::COPY, look.texts.copy_command)
        .kind(Kind::GhostMuted)
        .size(Size::Xs)
        .sign_size(12.0)
        .build(look, move |app: &mut App, tx: &mut Tx| {
            tx.copy(copied.clone());
            app.say(title.clone(), Some(about.to_owned()), Tone::Good);
        })
        .key("copy");
    let words = text(line.to_owned()).key("line").font(COMMAND).color(t.foreground).truncate();
    row()
        .key("command")
        .w_full()
        .pl(8.0)
        .pr(2.0)
        .py(2.0)
        .gap(4.0)
        .center_y()
        .radius(6.0)
        .fill(t.muted.alpha(t.muted.a * 0.4))
        .border(1.0, t.border.alpha(t.border.a * 0.7))
        .child(words.grow(1.0).min_w(0.0))
        .child(copy)
}

fn small<'a>(name: &'a str, glyph: &'static Icon) -> Button<'a> {
    outlined(name).glyph(glyph)
}

fn outlined(name: &str) -> Button<'_> {
    Button::new(name).kind(Kind::Outline).size(Size::Xs)
}

/// The button that updates or installs it, and how far that is. Where Crucible cannot, the way to the instructions.
pub fn act(app: &App, account: &Account, wide: bool, look: &Look) -> Option<El> {
    let (t, texts) = (&look.theme.t, look.texts);
    let found = due(app, account);
    let Some(found) = found.filter(|it| it.runs || it.running.is_some()) else {
        let guide = guide(&account.provider).filter(|_| account.missing)?;
        let open = small(texts.install, &icons::EXTERNAL_LINK).help(guide);
        let open = open.build(look, move |_: &mut App, tx: &mut Tx| drop(tx.open_url(guide)));
        return Some(col().items_start().child(open.key("guide")));
    };
    let missing = found.place.is_none();
    let running = found.running.as_deref();
    let name = match running {
        Some(_) if missing => texts.is_installing,
        Some(_) => texts.is_updating,
        None if missing => texts.install,
        None if lacks(found) => texts.reinstall,
        None => texts.update_now,
    };
    let button = match running {
        Some(_) => outlined(name).before(spinner(look, 14.0, t.muted_foreground)).enabled(false),
        None => small(name, &icons::DOWNLOAD).enabled(app.link.is_some()),
    };
    let provider = found.provider.clone();
    let button = button.build(look, move |app: &mut App| {
        app.agents.care.shown = None;
        app.agents.care.asking = Some(provider.clone());
    });
    let button = held(look, if wide { button.w_full() } else { button }.key("install"));
    let said = match (running, &found.problem) {
        (Some(it), _) if !it.is_empty() => Some((it, t.muted_foreground)),
        (None, Some(it)) => Some((it.as_str(), t.warning_foreground)),
        _ => None,
    };
    let said = said.map(|(it, ink)| {
        text(it.to_owned()).key("progress").font(font::SMALL).color(ink).wrap().wrap_anywhere()
    });
    let all = col().gap(8.0).child(button).children(said);
    Some(if wide { all.w_full() } else { all.items_start() })
}

/// Asks before anything on the computer is changed.
pub fn dialog(app: &App, look: &Look, layer: &mut Vec<El>) {
    let texts = look.texts;
    let care = &app.agents.care;
    let asking = care.asking.as_ref();
    let Some(found) = asking.and_then(|id| care.installs.iter().find(|it| it.provider == *id)) else {
        return;
    };
    let missing = found.place.is_none();
    let (title, act) = match () {
        () if missing => (texts.install_asked, texts.install),
        () if lacks(found) => (texts.reinstall_asked, texts.reinstall),
        () => (texts.update_asked, texts.update),
    };
    let line = found.line.as_ref().map(|it| {
        text(it.clone()).key("line").font(font::CODE).color(look.theme.t.foreground).wrap().wrap_anywhere()
    });
    Confirm {
        key: "install-program",
        title: &title.replacen("{}", &found.name, 1),
        why: if missing { texts.install_why } else { texts.update_why },
        lines: line.into_iter().collect(),
        cancel: (texts.cancel, |app: &mut App| app.agents.care.asking = None),
        act: Some((act, App::install_program)),
        harmless: true,
    }
    .show(look, layer);
}
