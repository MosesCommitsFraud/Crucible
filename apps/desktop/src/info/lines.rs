//! What the card is made of: sections of lines, each with a sign, words and sometimes a second half with a menu.

use crucible_kit::Look;
use crucible_theme::{font, icons, size};
use rune::{Color, Cursor, El, Icon, TextStyle, col, el, icon, row, spacer, text};
use rune_kit::MenuItem;

pub const LABEL: TextStyle = TextStyle::new(13.0, 500.0).lh(20.0);
/// What stands beside a label.
pub const NOTE: TextStyle = TextStyle::new(13.0, 400.0).lh(20.0);
/// The name in a line of a list.
const NAME: TextStyle = TextStyle::new(14.0, 500.0).lh(16.0);
/// How wide a line is, and what opens below it.
pub fn wide(look: &Look) -> f32 {
    look.info - 18.0
}

/// What lies on a line under the pointer.
pub fn faint(look: &Look) -> Color {
    if look.theme.dark { Color::WHITE.alpha(0.08) } else { Color::BLACK.alpha(0.035) }
}

pub fn ink(look: &Look) -> Color {
    let ink = look.theme.t.foreground;
    ink.alpha(ink.a * 0.8)
}

pub fn section(key: &str, lines: Vec<El>) -> Option<El> {
    let section = || col().key(key.to_owned()).w_full().px(8.0).pt(8.0).pb(10.0);
    (!lines.is_empty()).then(|| section().children(lines))
}

/// Between two sections.
pub fn divider(look: &Look) -> El {
    let edge = look.theme.t.border;
    rune::el().w_full().h(1.0).fill(edge.alpha(edge.a * 0.65))
}

/// What the lines below it are about, and at its end something to do with all of them.
pub fn heading(said: &str, end: Option<El>, look: &Look) -> El {
    let word = text(said.to_owned()).font(font::TINY_MEDIUM).color(look.theme.t.muted_foreground);
    row()
        .key("heading")
        .w_full()
        .h(size::DETAIL)
        .mb(4.0)
        .px(10.0)
        .gap(8.0)
        .center_y()
        .child(word.key("name").truncate().shrink())
        .child(spacer())
        .children(end)
}

/// A line with only its sign.
pub fn bare(sign: El) -> El {
    row().w_full().h(size::DETAIL).px(11.0).gap(10.0).center_y().radius(size::CONTROL_RADIUS).child(sign)
}

pub fn sign(glyph: &'static Icon, look: &Look) -> El {
    icon(glyph, size::ICON).key("sign").color(look.theme.t.muted_foreground).a11y_hidden()
}

pub fn title(said: &str, look: &Look) -> El {
    text(said.to_owned()).key("said").font(LABEL).color(ink(look))
}

/// What a line of a list is about.
pub fn name(said: &str, look: &Look) -> El {
    let ink = look.theme.t.foreground;
    text(said.to_owned()).key("name").font(NAME).color(ink.alpha(ink.a * 0.85)).truncate()
}

pub fn line(glyph: &'static Icon, said: &str, look: &Look) -> El {
    signed(sign(glyph, look), said, look)
}

pub fn signed(sign: El, said: &str, look: &Look) -> El {
    bare(sign).child(title(said, look).truncate().shrink())
}

pub fn pressed(line: El, label: String, look: &Look) -> El {
    line.hover_fill(faint(look)).cursor(Cursor::Pointer).role("button").label(label).focusable(true)
}

/// One that cannot be pressed now says why.
pub fn waiting(line: El, label: String, why: &str) -> El {
    line.opacity(0.64)
        .cursor(Cursor::NotAllowed)
        .role("button")
        .label(label)
        .disabled(true)
        .help(why.to_owned())
}

/// A line with a menu at its end. Both halves light up as one, and the one under the pointer a little more.
pub fn split(key: &str, line: El, menu: El, open: bool, look: &Look) -> El {
    row()
        .key(key.to_owned())
        .w_full()
        .center_y()
        .radius(size::CONTROL_RADIUS)
        .hover_group()
        .hover_fill(faint(look))
        .child(line.key("main").w(0.0).grow(1.0).min_w(0.0))
        .child(between(open, look))
        .child(menu)
}

/// Between the halves of a line, only seen while it is used.
fn between(open: bool, look: &Look) -> El {
    let line = look.theme.t.border;
    let line = el().key("between").w(1.0).h(16.0).fill(line.alpha(line.a * 0.65)).mr(-1.0);
    if open { line } else { line.group_opacity(0.0, 1.0) }
}

fn chevron(look: &Look) -> El {
    icon(&icons::CHEVRON_DOWN, size::ICON).color(look.theme.t.muted_foreground).a11y_hidden()
}

/// A choice in such a menu, with its sign and words where those of the line above it begin.
pub fn item(name: &str, sign: El) -> MenuItem {
    MenuItem::new(name).lead(sign.key("icon").ml(-6.0).mr(-2.0))
}

/// What opens the menu of a line.
pub fn more(label: &str, open: bool, look: &Look) -> El {
    let more = closed_more(look)
        .hover_fill(faint(look))
        .cursor(Cursor::Pointer)
        .role("button")
        .label(label.to_owned())
        .help(label.to_owned())
        .focusable(true);
    if open { more.fill(faint(look)) } else { more }
}

/// The same where the menu has nothing that can be done.
pub fn closed_more(look: &Look) -> El {
    row().size(size::DETAIL, size::DETAIL).center().radius(size::CONTROL_RADIUS).child(chevron(look))
}

/// A line that as a whole opens a menu.
pub fn select(line: El, label: String, open: bool, look: &Look) -> El {
    let half = |it: El| it.h_full().radius(size::CONTROL_RADIUS).hover_fill(faint(look));
    let place = row().key("mark").w(size::DETAIL).h_full().center().child(chevron(look));
    let select = pressed(row().w_full().h(size::DETAIL).center_y().radius(size::CONTROL_RADIUS), label, look)
        .hover_group()
        .child(half(line.key("words").w(0.0).grow(1.0).min_w(0.0)))
        .child(between(open, look))
        .child(half(place));
    if open { select.fill(faint(look)) } else { select }
}
