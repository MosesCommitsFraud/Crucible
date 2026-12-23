//! What stands beside a list, with a row at its top, and what both kinds of it are drawn with.

use crucible_kit::{Button, Kind, Look, Size, skeleton};
use crucible_proto::{Failure, Issue};
use crucible_theme::{font, icons, size};
use rune::{Color, Cursor, El, Icon, col, icon, row, spacer, text};
use rune_kit::SplitPane;

use super::On;
use crate::app::App;
use crate::issue_list::row::sign as issue_sign;
use crate::pull::signs;
use crate::reason;

/// How narrow the list and what is beside it get.
const LIST: f32 = 320.0;
const LEAST: f32 = 400.0;
pub const SIDE: f32 = 16.0;

/// How wide what stands beside the list gets on a card this wide.
fn wide(app: &App, on: On, room: f32) -> f32 {
    if app.desk(on).large || room < LIST + LEAST {
        return room;
    }
    app.desk(on).wide.unwrap_or(app.wide.get() / 2.0).clamp(LEAST, room - LIST)
}

/// How wide the list stays.
pub fn beside(app: &App, on: On, room: f32) -> f32 {
    if room < LIST + LEAST { room } else { room - wide(app, on, room) }
}

/// What the window's own buttons take at the left and at the right, and how high the window is.
pub struct Frame {
    pub lights: f32,
    pub buttons: f32,
    pub high: f32,
}

/// The list with one of its entries next to it, or that alone if there is no room for both.
pub fn split(
    app: &App,
    (on, room): (On, f32),
    look: &Look,
    list: El,
    frame: &Frame,
    layer: &mut Vec<El>,
) -> El {
    let wide = wide(app, on, room);
    let size = [wide - 1.0, frame.high - look.bar];
    let page = match on {
        On::Issue => crate::issue_page::page(app, look, size[0], layer),
        On::Pull | On::New => crate::pull_page::page(app, look, size, layer),
    };
    let alone = wide >= room;
    let start =
        if alone && !crate::sidebar::shown(app) { crate::sidebar::signs(app, frame.lights) } else { 8.0 };
    let panel = col().key("board-panel").w_full().h_full().min_w(0.0);
    let panel = look.theme.beside.under(panel).child(strip(app, on, look, start, frame.buttons)).child(page);
    // The list, which says what went wrong otherwise, is out of sight then.
    if alone {
        return panel.children(crate::trouble::banner(app, look, wide, false));
    }
    // The line between both takes one point of it.
    let room = room - 1.0;
    SplitPane::horizontal((room + 1.0 - wide) / room, list, panel)
        .key("board-split")
        .min_sizes(LIST, LEAST)
        .divider_color(look.theme.line)
        .label(look.texts.resize)
        .on_change(move |app: &mut App, ratio| app.desk_mut(on).wide = Some((1.0 - ratio) * room + 1.0))
        .on_double_press(move |app: &mut App| app.desk_mut(on).wide = None)
        .build(&look.theme.kit)
}

/// The row at the top: which one it is, and how much of the window it takes.
fn strip(app: &App, on: On, look: &Look, start: f32, buttons: f32) -> El {
    let (t, texts) = (&look.theme.t, look.texts);
    let (name, sign) = match on {
        On::Issue => {
            let number = app.issues.viewing.map_or(0, |it| it.1);
            let issue = app.viewed_issue();
            (
                issue.map_or_else(|| format!("#{number}"), Issue::called),
                issue.map(|it| issue_sign(it, look)).map(|(glyph, color, _)| (glyph, color)),
            )
        }
        On::Pull | On::New => {
            let number = app.pulls.viewing.map_or(0, |it| it.1);
            let sign = app.viewed_pull().map(|it| signs(it, look));
            (format!("#{number}"), sign.map(|(glyph, color, ..)| (glyph, color)))
        }
    };
    let none = if on == On::Issue { &icons::CIRCLE_DOT } else { &icons::GIT_PULL_REQUEST_ARROW };
    let (glyph, color) = sign.unwrap_or((none, t.muted_foreground));
    let mark = |glyph: &'static Icon, color, rest, over| {
        icon(glyph, 12.0).absolute(6.0, 6.0).color(color).group_opacity(rest, over).a11y_hidden()
    };
    let close = row()
        .key("close")
        .size(size::TARGET, size::TARGET)
        .hover_group()
        .cursor(Cursor::Pointer)
        .role("button")
        .label(format!("{} {name}", texts.close))
        .focusable(true)
        .focus_ring(2.0, -2.0, look.focus)
        .radius(size::SMALL_ROW_RADIUS)
        .child(mark(glyph, color, 1.0, 0.0).key("state"))
        .child(mark(&icons::X, t.foreground, 0.0, 1.0).key("x"))
        .on_press(move |app: &mut App| app.leave_beside(on));
    let tab = row()
        .key("tab")
        .h(size::TARGET)
        .pl(2.0)
        .pr(8.0)
        .center_y()
        .radius(size::SMALL_ROW_RADIUS)
        .fill(t.foreground.alpha(0.10))
        .child(close)
        .child(text(name).key("name").font(font::SMALL).color(t.foreground).ml(-2.0));
    let ink = t.foreground.alpha(0.8);
    let large = app.desk(on).large;
    let (glyph, said) = if large {
        (&icons::MINIMIZE_2, texts.restore_panel)
    } else {
        (&icons::MAXIMIZE_2, texts.maximize_panel)
    };
    let size = Button::sign(glyph, said).ink(ink).build(look, move |app: &mut App| {
        app.desk_mut(on).large = !large;
        app.look_at_kinds();
    });
    let away = Button::sign(&icons::PANEL_RIGHT, texts.close_panel).ink(ink).on(true);
    row()
        .key("strip")
        .w_full()
        .h(look.bar)
        .pl(start)
        .pr(crate::header::inset(buttons))
        .gap(4.0)
        .center_y()
        .window_drag()
        .child(tab)
        .child(spacer())
        .child(size.key("size"))
        .child(away.build(look, move |app: &mut App| app.leave_beside(on)).key("away"))
}

/// A part that folds, under a head that stays in sight.
pub fn section(
    app: &App,
    (on, part, at_first): (On, &'static str, bool),
    name: &str,
    look: &Look,
    acts: Vec<El>,
    body: impl FnOnce() -> Vec<El>,
) -> El {
    let muted = look.theme.t.muted_foreground;
    let open = app.desk(on).is_open(part, at_first);
    let arrow = if open { &icons::CHEVRON_DOWN } else { &icons::CHEVRON_RIGHT };
    let arrow = icon(arrow, 14.0).color(muted.alpha(muted.a * 0.6)).a11y_hidden();
    let words = text(name.to_owned()).key("name").font(font::SMALL_MEDIUM).color(muted);
    let turn = row()
        .key("turn")
        .h_full()
        .grow(1.0)
        .min_w(0.0)
        .pl(SIDE)
        .gap(6.0)
        .center_y()
        .cursor(Cursor::Pointer)
        .role("button")
        .label(name.to_owned())
        .expanded(open)
        .focusable(true)
        .focus_ring(2.0, -2.0, look.focus)
        .child(words)
        .child(arrow)
        .on_press(move |app: &mut App| app.desk_mut(on).turn(part));
    let head = row()
        .key("head")
        .w_full()
        .h(40.0)
        .pr(SIDE)
        .gap(4.0)
        .center_y()
        .hover_group()
        .child(turn)
        .children(acts);
    // Over a picture nothing hides what scrolls below it, so it goes along there.
    let head = if look.theme.scene.is_some() { head } else { head.sticky_top(0.0).fill(look.theme.card) };
    let body = open.then(|| col().key("body").w_full().px(SIDE).pb(SIDE).children(body()));
    col().key(part).w_full().child(head).children(body)
}

/// The lines between the parts.
pub fn line(look: &Look) -> Color {
    let border = look.theme.t.border;
    border.alpha(border.a * 0.6)
}

pub fn small(said: impl Into<String>, color: Color) -> El {
    text(said.into()).font(font::SMALL).color(color)
}

/// A button without a ground, as they stand beside what they act on.
pub fn quiet<'a>(words: &'a str, glyph: &'static Icon) -> Button<'a> {
    Button::new(words).glyph(glyph).sign_size(12.0).kind(Kind::Ghost).size(Size::Xs)
}

pub fn ghosts(look: &Look) -> El {
    let bar = |share: f32, high: f32| {
        let bar = skeleton(look, high).w(0.0).grow(share);
        row().w_full().child(bar).child(row().w(0.0).grow(1.0 - share))
    };
    let lines = [(0.3, 12.0), (0.6, 20.0), (0.4, 12.0), (0.9, 12.0), (0.8, 12.0), (0.5, 12.0)];
    col()
        .key("ghosts")
        .w_full()
        .grow(1.0)
        .px(SIDE)
        .py(12.0)
        .gap(12.0)
        .role("status")
        .label(look.texts.loading)
        .children(lines.map(|(share, high)| bar(share, high)))
}

pub fn unavailable(on: On, failure: &Failure, look: &Look) -> El {
    let texts = look.texts;
    let retry = Button::new(texts.retry).glyph(&icons::REFRESH).sign_size(14.0).size(Size::Sm);
    let retry = retry.build(look, move |app: &mut App| app.refresh_beside(on)).key("retry");
    let said = reason::said(failure, texts);
    let (glyph, title) = match on {
        On::Issue => (&icons::CIRCLE_DOT, texts.issue_unavailable),
        On::Pull | On::New => (&icons::GIT_PULL_REQUEST_ARROW, texts.pull_unavailable),
    };
    let empty = crucible_kit::empty(look, glyph, title, &said, Some(retry));
    col().key("unavailable").w_full().grow(1.0).center().child(empty)
}

/// The name of whoever did something, also if there is no account any more.
pub fn who(login: &str) -> &str {
    if login.is_empty() { "ghost" } else { login }
}
