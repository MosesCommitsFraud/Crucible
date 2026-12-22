//! The dialog in which an action is written, after T3 Code, see THIRD_PARTY_NOTICES.md.

use crucible_kit::{Button, Kind, Look, Size, Texts};
use crucible_proto::ActionSign;
use crucible_theme::{font, icons, size};
use rune::{Color, Cursor, El, Icon, KeyEvent, TextEdit, Tx, col, icon, row, spacer, text};
use rune_kit::{Placement, Popover, Switch, TextArea, TextInput};

use super::Editing;
use crate::app::App;
use crate::commit::message::framed;
use crate::confirm::Confirm;
use crate::sheet::Sheet;

pub const NAME: &str = "action-name";
const WIDTH: f32 = 512.0;
/// One of the signs to choose from.
const CARD: f32 = 88.0;

pub fn glyph(sign: ActionSign) -> &'static Icon {
    match sign {
        ActionSign::Play => &icons::PLAY,
        ActionSign::Test => &icons::FLASK_CONICAL,
        ActionSign::Lint => &icons::LIST_CHECKS,
        ActionSign::Configure => &icons::WRENCH,
        ActionSign::Build => &icons::HAMMER,
        ActionSign::Debug => &icons::BUG,
    }
}

fn named(sign: ActionSign, texts: &Texts) -> &'static str {
    match sign {
        ActionSign::Play => texts.action_play,
        ActionSign::Test => texts.action_test,
        ActionSign::Lint => texts.action_lint,
        ActionSign::Configure => texts.action_configure,
        ActionSign::Build => texts.action_build,
        ActionSign::Debug => texts.action_debug,
    }
}

pub fn dialog(app: &App, look: &Look, layer: &mut Vec<El>) {
    let Some(editing) = &app.editing else { return };
    let texts = look.texts;
    if editing.leaving {
        let title = texts.delete_action_named.replacen("{}", &editing.rest.name, 1);
        return Confirm {
            key: "delete-action",
            title: &title,
            why: texts.cannot_be_undone,
            lines: Vec::new(),
            cancel: (texts.cancel, |app| change(app, |it| it.leaving = false)),
            act: Some((texts.delete_action, App::delete_action)),
            harmless: false,
        }
        .show(look, layer);
    }
    let known = editing.at.is_some();
    let delete = Button::new(texts.delete)
        .kind(Kind::DestructiveOutline)
        .build(look, |app: &mut App| change(app, |it| it.leaving = true))
        .key("delete");
    let save = if known { texts.save_changes } else { texts.save_action };
    let mut buttons = if known { vec![delete, spacer()] } else { Vec::new() };
    buttons.push(Button::new(texts.cancel).kind(Kind::Outline).build(look, close).key("cancel"));
    buttons.push(Button::new(save).kind(Kind::Main).build(look, App::save_action).key("act"));
    Sheet {
        key: "action",
        title: if known { texts.edit_action } else { texts.new_action },
        why: texts.action_detail,
        width: WIDTH,
        body: Some(form(editing, look, layer)),
        buttons,
        back: close,
    }
    .kept(look, layer);
}

fn close(app: &mut App) {
    app.editing = None;
}

fn change(app: &mut App, how: impl FnOnce(&mut Editing)) {
    if let Some(editing) = &mut app.editing {
        how(editing);
    }
}

fn form(editing: &Editing, look: &Look, layer: &mut Vec<El>) -> El {
    let (theme, texts) = (&look.theme, look.texts);
    let field = |key: &str, said: &str, field: El, more: Option<&str>| {
        let label = text(said.to_owned()).font(font::UI_MEDIUM).color(theme.t.foreground);
        let more = more.map(|it| {
            text(it.to_owned()).key("why").font(font::SMALL).color(theme.t.muted_foreground).wrap()
        });
        col().key(key.to_owned()).w_full().gap(6.0).child(label).child(field).children(more)
    };
    let input = |edit: &TextEdit, said: &str, hint: &str, of: fn(&mut Editing) -> &mut TextEdit| {
        TextInput::new(edit)
            .label(said)
            .placeholder(hint)
            .width(None)
            .on_edit(move |app: &mut App| match app.editing.as_mut() {
                Some(editing) => of(editing),
                None => &mut app.list.search,
            })
            .on_submit(|app: &mut App, _| app.save_action())
            .build(&theme.kit)
    };
    let name = input(&editing.name, texts.action_name, texts.action_test, |it| &mut it.name).key(NAME);
    let name = row()
        .w_full()
        .gap(8.0)
        .center_y()
        .child(signs(editing, look, layer))
        .child(row().grow(1.0).min_w(0.0).child(name));
    let command = TextArea::new(&editing.command)
        .plain()
        .label(texts.action_command)
        .placeholder("cargo test")
        .auto_grow(3, 12)
        .width(None)
        .on_edit(|app: &mut App| match app.editing.as_mut() {
            Some(editing) => &mut editing.command,
            None => &mut app.list.search,
        })
        .build(&theme.kit)
        .key("action-command");
    let page = input(&editing.page, texts.action_page, "http://localhost:5173", |it| &mut it.page);
    let rest = &editing.rest;
    let has_page = !editing.page.text.trim().is_empty();
    let switch = |key: &str, said: &str, on: bool, works: bool, press: fn(&mut Editing)| {
        toggle(key, said, on, works, press, look)
    };
    let problem = editing.problem.map(|it| {
        text(it.said(texts)).key("problem").font(font::UI).color(theme.t.destructive).role("alert").wrap()
    });
    col()
        .w_full()
        .gap(16.0)
        .child(field("name", texts.action_name, name, None))
        .child(field("keys", texts.action_keys, keys(editing, look), Some(texts.action_keys_detail)))
        .child(field("command", texts.action_command, framed(command, 70.0, look), None))
        .child(field("page", texts.action_page, page.key("action-page"), Some(texts.action_page_detail)))
        .child(switch("on-worktree", texts.action_on_worktree, rest.on_worktree, true, |it| {
            it.rest.on_worktree = !it.rest.on_worktree;
        }))
        .child(switch("first", texts.action_first, rest.first, rest.on_worktree, |it| {
            it.rest.first = !it.rest.first;
        }))
        .child(switch("on-settle", texts.action_on_settle, rest.on_settle, true, |it| {
            it.rest.on_settle = !it.rest.on_settle;
        }))
        .child(switch("ends", texts.action_ends, rest.ends, true, |it| it.rest.ends = !it.rest.ends))
        .child(switch("opens-page", texts.action_opens_page, rest.opens_page, has_page, |it| {
            it.rest.opens_page = !it.rest.opens_page;
        }))
        .children(problem)
}

/// A line with a switch at its end, all of which can be pressed.
fn toggle(key: &str, said: &str, on: bool, works: bool, press: fn(&mut Editing), look: &Look) -> El {
    let theme = &look.theme;
    let switch = Switch::new(on)
        .key("switch")
        .label(said)
        .hide_label()
        .disabled(!works)
        .on_toggle(move |app: &mut App| change(app, press))
        .build(&theme.kit)
        .min_h(size::TARGET);
    let face = row()
        .key(key.to_owned())
        .w_full()
        .px(12.0)
        .py(6.0)
        .gap(12.0)
        .center_y()
        .radius(size::CONTROL_RADIUS)
        .child(text(said.to_owned()).font(font::UI).color(theme.t.foreground).wrap().grow(1.0).shrink())
        .child(switch);
    let face = card(face, false, look).opacity(if works { 1.0 } else { 0.6 });
    if works { face.cursor(Cursor::Pointer).on_press(move |app: &mut App| change(app, press)) } else { face }
}

fn card(face: El, chosen: bool, look: &Look) -> El {
    let t = &look.theme.t;
    match (look.theme.dark, chosen) {
        (true, true) => face.fill(t.primary.alpha(0.1)).border(1.0, t.primary.alpha(0.3)),
        (true, false) => face.fill(Color::WHITE.alpha(0.035)),
        (false, true) => face.fill(t.primary.alpha(0.1)).border(1.0, t.primary.alpha(0.7)),
        (false, false) => face.border(1.0, t.border.alpha(t.border.a * 0.7)),
    }
}

fn signs(editing: &Editing, look: &Look, layer: &mut Vec<El>) -> El {
    let (t, texts) = (&look.theme.t, look.texts);
    let trigger = Button::sign(glyph(editing.rest.sign), texts.choose_icon)
        .kind(Kind::Outline)
        .size(Size::Lg)
        .sign_size(18.0)
        .face(look)
        .expanded(editing.picking)
        .on_press(|app: &mut App| change(app, |it| it.picking = !it.picking));
    let mut popover = Popover::new("action-sign")
        .trigger(trigger)
        .label(texts.choose_icon)
        .open(editing.picking)
        .placement(Placement::BottomStart)
        .on_close(|app: &mut App| change(app, |it| it.picking = false));
    if editing.picking {
        let one = |sign: ActionSign| {
            let chosen = editing.rest.sign == sign;
            let face = col()
                .key(format!("{sign:?}").to_lowercase())
                .w(CARD)
                .py(8.0)
                .gap(8.0)
                .items_center()
                .radius(size::CONTROL_RADIUS)
                .cursor(Cursor::Pointer)
                .role("radio")
                .label(named(sign, texts))
                .checked(chosen)
                .focusable(true)
                .focus_ring(2.0, 0.0, look.focus)
                .child(icon(glyph(sign), size::ICON).color(t.foreground).a11y_hidden())
                .child(text(named(sign, texts)).font(font::SMALL).color(t.foreground))
                .on_press(move |app: &mut App| change(app, |it| it.pick(sign)));
            let face = card(face, chosen, look);
            if chosen { face } else { face.hover_fill(t.foreground.alpha(0.06)) }
        };
        let grid = row()
            .key("signs")
            .w(3.0 * CARD + 2.0 * 8.0)
            .gap(8.0)
            .flex_wrap()
            .role("radiogroup")
            .label(texts.choose_icon)
            .children(ActionSign::ALL.map(one));
        popover = popover.child(grid);
    }
    popover.build(&look.theme.kit, layer)
}

/// Takes what is pressed instead of writing it.
fn keys(editing: &Editing, look: &Look) -> El {
    let texts = look.texts;
    TextInput::new(&editing.keys)
        .label(texts.action_keys)
        .placeholder(texts.press_keys)
        .width(None)
        .read_only(true)
        .on_edit(|app: &mut App| match app.editing.as_mut() {
            Some(editing) => &mut editing.keys,
            None => &mut app.list.search,
        })
        .on_key_preview(move |app: &mut App, key: &KeyEvent, tx: &mut Tx| {
            app.editing.as_mut().is_some_and(|it| it.record(key, texts, tx))
        })
        .build(&look.theme.kit)
        .key("action-keys")
}
