//! What the card is made of: sections of lines, each with a sign, words and sometimes a second half with a menu.

use crucible_kit::Look;
use crucible_theme::{font, icons, size};
use rune::{Color, Cursor, El, Icon, TextStyle, col, el, icon, row, spacer, text};
use rune_kit::MenuItem;
use serde::{Deserialize, Serialize};

use crate::app::App;

/// The parts of the card that can be folded away. The names are written down.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Part {
    Servers,
    Background,
    Lineage,
    /// All limits of an account but the one with the least left, if there are many.
    Limits,
}

impl App {
    pub fn part_folded(&self, part: Part) -> bool {
        (part == Part::Limits) != self.details.turned.contains(&part)
    }

    pub fn fold_part(&mut self, part: Part) {
        let turned = &mut self.details.turned;
        if !turned.remove(&part) {
            turned.insert(part);
        }
    }
}

pub const LABEL: TextStyle = TextStyle::new(13.0, 500.0).lh(20.0);
/// What stands beside a label.
pub const NOTE: TextStyle = TextStyle::new(13.0, 400.0).lh(20.0);
/// The name in a line of a list.
const NAME: TextStyle = TextStyle::new(14.0, 500.0).lh(16.0);
/// How wide a line is, and what opens below it.
pub fn wide(look: &Look) -> f32 {
    look.info - 2.0 * (1.0 + SIDE)
}
/// What stays free beside the lines, and above and below those of a section.
pub const SIDE: f32 = 7.0;
pub const ENDS: f32 = 5.0;
/// How wide a sign at the end of a line is that can be pressed.
const SMALL: f32 = 26.0;

/// What lies on a line under the pointer.
pub fn faint(look: &Look) -> Color {
    if look.theme.dark { Color::WHITE.alpha(0.08) } else { Color::BLACK.alpha(0.035) }
}

pub fn ink(look: &Look) -> Color {
    let ink = look.theme.t.foreground;
    ink.alpha(ink.a * 0.8)
}

pub fn section(key: &str, lines: Vec<El>) -> Option<El> {
    let section = || col().key(key.to_owned()).w_full().px(SIDE).py(ENDS);
    (!lines.is_empty()).then(|| section().children(lines))
}

/// Between two sections.
pub fn divider(look: &Look) -> El {
    let ink = look.theme.t.foreground;
    rune::el().w_full().h(1.0).fill(ink.alpha(ink.a * 0.07))
}

/// The same as [`heading`], where a press folds the lines below away. `count` says how many these are.
pub fn folds(app: &App, part: Part, said: &str, count: usize, end: Option<El>, look: &Look) -> El {
    let (t, open) = (&look.theme.t, !app.part_folded(part));
    let word = |it: String| text(it).font(font::TINY_MEDIUM).color(t.muted_foreground);
    let chevron = if open { &icons::CHEVRON_DOWN } else { &icons::CHEVRON_RIGHT };
    // The sign is only needed where the lines are not seen, or by who is about to press.
    let chevron = icon(chevron, 12.0).color(t.muted_foreground).a11y_hidden();
    let chevron = if open { chevron.group_opacity(0.0, 1.0) } else { chevron };
    let press = row()
        .key("folds")
        .h(size::TARGET)
        .min_w(0.0)
        .shrink()
        .px(6.0)
        .mx(-6.0)
        .gap(4.0)
        .center_y()
        .radius(size::SMALL_ROW_RADIUS)
        .hover_group()
        .hover_fill(faint(look))
        .cursor(Cursor::Pointer)
        .role("button")
        .label(said.to_owned())
        .expanded(open)
        .focusable(true)
        .focus_ring(2.0, 0.0, look.focus)
        .child(word(said.to_owned()).key("name").group_color(t.foreground).truncate().shrink())
        .children((!open).then(|| word(count.to_string()).key("count")))
        .child(chevron)
        .on_press(move |app: &mut App| app.fold_part(part));
    row()
        .key("heading")
        .w_full()
        .h(size::DETAIL)
        .px(10.0)
        .gap(8.0)
        .center_y()
        .child(press)
        .child(spacer())
        .children(end)
}

/// What the lines below it are about, and at its end something to do with all of them.
pub fn heading(said: &str, end: Option<El>, look: &Look) -> El {
    let word = text(said.to_owned()).font(font::TINY_MEDIUM).color(look.theme.t.muted_foreground);
    row()
        .key("heading")
        .w_full()
        .h(size::DETAIL)
        .px(10.0)
        .gap(8.0)
        .center_y()
        .child(word.key("name").truncate().shrink())
        .child(spacer())
        .children(end)
}

/// A line with only its sign.
pub fn bare(sign: El) -> El {
    row().w_full().h(size::DETAIL).px(10.0).gap(10.0).center_y().radius(size::CONTROL_RADIUS).child(sign)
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

/// A sign at the end of a line that can be pressed itself.
pub fn small(sign: El, label: &str, look: &Look) -> El {
    row()
        .size(SMALL, size::DETAIL)
        .center()
        .radius(size::SMALL_ROW_RADIUS)
        .hover_group()
        .hover_fill(faint(look))
        .cursor(Cursor::Pointer)
        .role("button")
        .label(label.to_owned())
        .help(label.to_owned())
        .focusable(true)
        .focus_ring(2.0, -2.0, look.focus)
        .child(sign.a11y_hidden())
}

/// The same where nothing can be done now, which it gives the reason for.
pub fn small_waiting(sign: El, label: &str, why: &str) -> El {
    let sign = row().size(SMALL, size::DETAIL).center().child(sign.a11y_hidden());
    waiting(sign, label.to_owned(), why)
}

/// What such a sign looks like: quiet until the pointer is on it.
pub fn quiet(glyph: &'static Icon, look: &Look) -> El {
    let t = &look.theme.t;
    icon(glyph, size::ICON).key("sign").color(t.muted_foreground).group_color(t.foreground)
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

/// A line that opens a menu, with other things to press at its end.
pub fn opens(line: El, label: String, open: bool, look: &Look) -> El {
    let line = pressed(line, label, look).min_w(0.0);
    if open { line.fill(faint(look)) } else { line }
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
