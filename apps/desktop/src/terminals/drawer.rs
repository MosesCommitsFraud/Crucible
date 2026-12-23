//! How the terminals look: the box below the chat, and those that share a view there or in a tab.

use crucible_kit::{Button, KeepsFocus, Look, Size};
use crucible_proto::TerminalId;
use crucible_theme::{font, icons, size};
use rune::{
    Cursor, Drag, El, Icon, IntoPressHandler, Phase, ScrollSpec, Tx, col, el, icon, row, spacer, text,
};

use super::{Group, MOST, PLACES, Spot};
use crate::app::App;
use crate::shortcuts::Shortcut;

const HIGH: f32 = 280.0;
const LEAST: f32 = 180.0;
/// How much of the window they get at most.
const PART: f32 = 0.75;
/// At the upper edge, to make them higher.
const EDGE: f32 = 6.0;
/// The list of all of them.
const LIST: f32 = 144.0;
const SIGN: f32 = 13.0;

/// How much of a window this high they take below the chat.
pub fn high(app: &App, look: &Look, window: f32) -> f32 {
    let Some(rack) = app.rack().filter(|it| it.open) else { return 0.0 };
    // What is written stays in sight.
    let dock = if app.open.is_some() { app.dock.get() } else { 0.0 };
    let most = (window * PART).floor().max(LEAST).min((window - look.bar - dock).max(0.0));
    rack.high.unwrap_or(HIGH).round().max(LEAST).min(most)
}

/// The terminals below the chat, if they are shown and this high.
pub fn drawer(app: &App, look: &Look, high: f32) -> Option<El> {
    if high <= 0.0 {
        return None;
    }
    let drag = move |app: &mut App, drag: &mut Drag, _: &mut Tx| match drag.phase {
        Phase::Down => drag.data = high,
        Phase::Move => {
            if let Some(rack) = app.rack_mut() {
                rack.high = Some((drag.data - drag.dy).max(LEAST));
            }
        }
        Phase::Up => {}
    };
    let edge = el()
        .key("edge")
        .absolute(0.0, 0.0)
        .w_full()
        .h(EDGE)
        .cursor(Cursor::ResizeRow)
        .role("separator")
        .label(look.texts.resize)
        .on_drag(drag);
    let line = el().key("line").w_full().h(1.0).fill(look.theme.t.foreground.alpha(0.17));
    let drawer = col().key("drawer").w_full().h(high).role("region").label(look.texts.terminal);
    Some(drawer.child(line).child(panes(app, look, Spot::Below)).child(edge))
}

fn faint(look: &Look, part: f32) -> rune::Color {
    let line = look.theme.t.border;
    line.alpha(line.a * part)
}

/// The terminals that are seen there, with what can be done with them.
pub fn panes(app: &App, look: &Look, spot: Spot) -> El {
    let place = row().key("panes").w_full().grow(1.0).min_h(0.0);
    // A tab lies on the ground of its panel.
    let place = if spot == Spot::Below { look.theme.beside.under(place) } else { place };
    let Some(group) = app.group(spot) else { return place };
    let views = if group.stacked { col() } else { row() };
    let views = group.ids.iter().enumerate().fold(views.key("views"), |views, (at, id)| {
        let line =
            el().key(format!("line-{at}")).fill(faint(look, if *id == group.active { 1.0 } else { 0.7 }));
        let line = if group.stacked { line.w_full().h(1.0) } else { line.w(1.0).h_full() };
        views.children((at > 0).then_some(line)).child(view(app, look, *id))
    });
    let views = views.grow(1.0).flex_basis(0.0).min_w(0.0).h_full();
    // A tab at the right has only its own.
    let groups = match (spot, app.rack()) {
        (Spot::Below, Some(rack)) => rack.groups(spot),
        _ => std::slice::from_ref(group),
    };
    if groups.iter().map(|it| it.ids.len()).sum::<usize>() > 1 {
        return place.gap(6.0).child(views).child(list(app, look, spot, groups));
    }
    let tools = tools(app, look, spot, group, 0.8)
        .pin(None, Some(8.0), Some(8.0), None)
        .radius(size::CONTROL_RADIUS)
        .clip_rounded(size::CONTROL_RADIUS)
        .border(1.0, faint(look, 0.8))
        .fill(look.theme.t.background);
    place.child(views).child(tools)
}

fn view(app: &App, look: &Look, id: TerminalId) -> El {
    let ended = app.own_terminals().find(|it| it.id == id && it.ended).map(|it| it.code);
    let view = col().key(format!("view-{id}")).grow(1.0).flex_basis(0.0).min_w(0.0).min_h(0.0);
    let Some(at) = app.seen.at(id) else { return view };
    view.on_focus_within_change(move |app: &mut App, inside, _: &mut Tx| {
        if inside {
            app.entered(id);
        }
    })
    .child(crucible_terminal::terminal(app, look, PLACES[at], ended))
}

/// Splitting, a new one, closing, and putting those below the chat away. `part` is how strong the lines between
/// them are.
fn tools(app: &App, look: &Look, spot: Spot, group: &Group, part: f32) -> El {
    let (texts, active) = (look.texts, group.active);
    let split = |key, glyph, said: &str, full: &str, shortcut, stacked| {
        let room = !group.is_full();
        let said =
            if room { named(app, look, said, shortcut) } else { full.replace("{}", &MOST.to_string()) };
        tool(look, key, glyph, &said, room, move |app: &mut App, tx: &mut Tx| {
            app.split_terminal(spot, stacked, tx);
        })
    };
    let new = named(app, look, texts.new_terminal, Shortcut::NewTerminal);
    let close = named(app, look, texts.close_terminal, Shortcut::CloseTerminal);
    let hide = (spot == Spot::Below).then(|| {
        let said = named(app, look, texts.hide_terminal, Shortcut::Terminal);
        tool(look, "hide", &icons::X, &said, true, |app: &mut App, tx: &mut Tx| app.toggle_terminal(tx))
    });
    let line = |at: usize| el().key(format!("line-{at}")).w(1.0).h(16.0).fill(faint(look, part));
    row()
        .key("tools")
        .center_y()
        .child(split(
            "split-beside",
            &icons::SQUARE_SPLIT_HORIZONTAL,
            texts.split_beside,
            texts.split_beside_full,
            Shortcut::SplitBeside,
            false,
        ))
        .child(line(0))
        .child(split(
            "split-below",
            &icons::SQUARE_SPLIT_VERTICAL,
            texts.split_below,
            texts.split_below_full,
            Shortcut::SplitTerminal,
            true,
        ))
        .child(line(1))
        .child(tool(look, "new", &icons::PLUS, &new, true, move |app: &mut App, tx: &mut Tx| {
            app.open_terminal(None, spot, tx);
        }))
        .child(line(2))
        .child(tool(look, "close", &icons::TRASH, &close, true, move |app: &mut App| {
            app.close_terminal(active);
        }))
        .children(hide.map(|it| [line(3), it]).into_iter().flatten())
}

/// What something does, with its keys.
fn named(app: &App, look: &Look, said: &str, shortcut: Shortcut) -> String {
    app.shortcuts
        .said(shortcut, look.texts)
        .map_or_else(|| said.to_owned(), |keys| format!("{said} ({keys})"))
}

fn tool<M>(
    look: &Look,
    key: &str,
    glyph: &'static Icon,
    said: &str,
    works: bool,
    act: impl IntoPressHandler<M>,
) -> El {
    let t = &look.theme.t;
    let tool = row()
        .key(key.to_owned())
        .size(size::TARGET, size::TARGET)
        .center()
        .role("button")
        .label(said.to_owned())
        .help(said.to_owned())
        .keeps_focus()
        .child(icon(glyph, SIGN).color(t.foreground.alpha(0.9)).a11y_hidden());
    if works {
        tool.hover_fill(t.accent).cursor(Cursor::Pointer).on_press(act)
    } else {
        tool.opacity(0.64).aria_disabled(true)
    }
}

/// All terminals of the place by the groups that are seen together.
fn list(app: &App, look: &Look, spot: Spot, groups: &[Group]) -> El {
    let Some(seen) = app.group(spot) else { return el() };
    let edge = faint(look, 0.7);
    let head = row().key("head").w_full().child(spacer()).child(tools(app, look, spot, seen, 0.7));
    let names = groups.len() > 1 || groups.iter().any(|it| it.ids.len() > 1);
    let rows = groups.iter().enumerate().map(|(at, group)| {
        let names = names.then(|| heading(look, group, group.ids == seen.ids));
        let rows = group.ids.iter().map(|id| line(app, look, *id, *id == seen.active));
        col().key(format!("group-{at}")).w_full().pb(2.0).children(names).children(rows)
    });
    let rows = col()
        .key("rows")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .padding(4.0)
        .scroll(ScrollSpec::default())
        .children(rows);
    col()
        .key("list")
        .w(LIST)
        .h_full()
        .border(1.0, edge)
        .fill(look.theme.t.muted.alpha(look.theme.t.muted.a * 0.1))
        .child(head)
        .child(el().key("under").w_full().h(1.0).fill(edge))
        .child(rows)
}

fn heading(look: &Look, group: &Group, seen: bool) -> El {
    let (t, texts, active) = (&look.theme.t, look.texts, group.active);
    let (glyph, said) = match (group.ids.len(), group.stacked) {
        (1, _) => (&icons::SQUARE, texts.terminal_alone),
        (_, true) => (&icons::SQUARE_SPLIT_VERTICAL, texts.terminals_stacked),
        (_, false) => (&icons::SQUARE_SPLIT_HORIZONTAL, texts.terminals_abreast),
    };
    let ink = if seen { t.foreground } else { t.muted_foreground };
    let row = row()
        .key("heading")
        .w_full()
        .h(size::TARGET)
        .px(6.0)
        .gap(4.0)
        .center_y()
        .radius(4.0)
        .cursor(Cursor::Pointer)
        .role("button")
        .keeps_focus()
        .child(icon(glyph, 12.0).color(ink).a11y_hidden())
        .child(text(said).font(font::TINY).color(ink).truncate().grow(1.0))
        .child(text(group.ids.len().to_string()).font(font::TINY).color(t.muted_foreground.alpha(0.7)))
        .on_press(move |app: &mut App, tx: &mut Tx| app.type_in(active, tx));
    if seen {
        row.fill(t.accent.alpha(t.accent.a * 0.5))
    } else {
        row.hover_fill(t.accent.alpha(t.accent.a * 0.4))
    }
}

fn line(app: &App, look: &Look, id: TerminalId, active: bool) -> El {
    let t = &look.theme.t;
    let name = app.terminal_name(id, look.texts);
    let ink = if active { t.foreground } else { t.muted_foreground };
    let said = look.texts.close_thing.replace("{}", &name);
    let close = Button::sign(&icons::X, &said).size(Size::Xs).sign_size(12.0);
    let sign = row()
        .key("sign")
        .absolute(0.0, 0.0)
        .size(size::TARGET, size::TARGET)
        .center()
        .group_opacity(1.0, 0.0)
        .child(icon(&icons::SQUARE_TERMINAL, 12.0).color(ink).a11y_hidden());
    let close =
        close.build(look, move |app: &mut App| app.close_terminal(id)).key("close").group_opacity(0.0, 1.0);
    let ends = row().key("ends").size(size::TARGET, size::TARGET).child(sign).child(close);
    let row = row()
        .key(format!("line-{id}"))
        .w_full()
        .h(size::TARGET)
        .gap(2.0)
        .center_y()
        .radius(size::CONTROL_RADIUS)
        .hover_group()
        .child(ends)
        .child(
            row()
                .key("name")
                .grow(1.0)
                .min_w(0.0)
                .h_full()
                .pr(8.0)
                .center_y()
                .cursor(Cursor::Pointer)
                .role("button")
                .label(name.clone())
                .keeps_focus()
                .on_press(move |app: &mut App, tx: &mut Tx| app.type_in(id, tx))
                .child(text(name).font(font::SMALL).color(ink).truncate()),
        );
    let tint = |part: f32| t.foreground.alpha(part);
    if active { row.fill(tint(0.10)) } else { row.hover_fill(tint(0.06)) }
}
