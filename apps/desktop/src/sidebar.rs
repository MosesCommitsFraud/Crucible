//! The threads of all projects, at the left of the window.

use crucible_kit::Look;
use crucible_theme::{font, icons, size};
use rune::{Color, Cursor, El, Icon, LiveRegion, TextStyle, col, el, icon, row, text};

use crate::app::App;
pub use foot::{Way, Ways};

mod card;
mod dock;
mod edge;
pub mod ends;
pub mod entry;
pub mod facts;
mod folder;
mod foot;
mod head;
pub mod layout;
mod list;
mod menu;
mod notice;
pub mod parts;
mod rail;
pub mod row;
mod scope;
pub mod state;
mod unsent;

pub use edge::{Edge, edge, shown, taken, wide, width};
pub use head::{signs, toggle};
pub use layout::{Below, Layout};
pub use menu::{LEAD as MENU_LEAD, Submenu, item as menu_item};
#[cfg(test)]
pub use rail::states as rail_states;
pub use rail::{rail, width as rail_width};
pub use row::titled as title_of;
pub use scope::Scope;
pub use state::{Room, dot as state_dot, slot as state_slot, word as state_word};

/// How wide the ring of the keyboard is on a row of a list, and how far inside its edge. A list gives its rows
/// none, and the look of a row under the pointer alone does not show on the row that is chosen. Inside, so that
/// what the list is cut by takes nothing of it.
const RING: (f32, f32) = (2.0, -2.0);
/// What a notice at the foot says.
const SAID: TextStyle = TextStyle::new(13.0, 500.0).lh(18.0);

/// `lights` is what the window's own buttons take at the left.
pub fn sidebar(app: &App, look: &Look, lights: f32, layer: &mut Vec<El>) -> Option<El> {
    if !shown(app) {
        return None;
    }
    let t = &look.theme.t;
    let column = col()
        .key("column")
        .on_drop_files(|app: &mut App, files, _| app.take_folders(files))
        .on_drop_hover(|app: &mut App, over, _| app.dropping_folders = over)
        .grow(1.0)
        .min_w(0.0)
        .h_full()
        .clip_rounded(0.0)
        .child(head::head(app, look, lights, layer))
        .child(full(app, look, layer).key("full").w_full().grow(1.0).min_h(0.0))
        .children(app.dropping_folders.then(|| drop_here(look)));
    let edge = el().key("edge").w(1.0).h_full().fill(t.sidebar_border);
    let whole = look.theme.side.under(row().key("sidebar").w(width(app)).h_full());
    Some(whole.child(column).child(edge))
}

fn full(app: &App, look: &Look, layer: &mut Vec<El>) -> El {
    card::card(app, look, layer);
    col()
        .children(head::place(app, look))
        .children(crate::areas::strip(app, look))
        .children(menu::limits(app, look))
        .child(list::list(app, look))
        .children(list::places_away(app, look))
        .child(foot::foot(app, look, layer))
}

/// Says over all of the list what comes of the folders that are held there.
fn drop_here(look: &Look) -> El {
    let t = &look.theme.t;
    col()
        .key("drop-here")
        .pin(Some(6.0), Some(6.0), Some(6.0), Some(6.0))
        .center()
        .gap(8.0)
        .px(16.0)
        .radius(size::SMALL_ROW_RADIUS)
        .fill(t.sidebar.alpha(0.9))
        .border(1.0, t.primary.alpha(0.7))
        .role("status")
        .child(icon(&icons::FOLDER_PLUS, 20.0).color(t.sidebar_muted).a11y_hidden())
        .child(text(look.texts.drop_folders).font(font::UI).color(t.sidebar_foreground).wrap())
}

/// The menus of threads and projects, which also open where the list is not shown.
pub fn menus(app: &App, look: &Look, layer: &mut Vec<El>) {
    layer.extend(menu::thread_menu(app, look));
    layer.extend(menu::project_menu(app, look));
    layer.extend(menu::unsent_menu(app, look));
}

/// The pictures of the sidebar are a little weaker than its words.
pub fn quiet(look: &Look) -> Color {
    let t = &look.theme.t;
    t.sidebar_muted.mix(t.sidebar, 0.15)
}

/// A button with nothing but a picture, `side` points wide and high.
pub fn button(glyph: &'static Icon, label: &str, look: &Look, side: f32, drawn: f32) -> El {
    let t = &look.theme.t;
    row()
        .size(side, side)
        .center()
        .radius(size::CONTROL_RADIUS)
        .hover(t.row_hover)
        .hover_group()
        .cursor(Cursor::Pointer)
        .role("button")
        .label(label)
        .help(label)
        .focusable(true)
        .child(icon(glyph, drawn).color(quiet(look)).group_color(t.sidebar_foreground).a11y_hidden())
}

/// How much something at the foot of the list matters.
#[derive(Clone, Copy, PartialEq)]
pub enum Tone {
    Plain,
    Warning,
    Broken,
}

/// A row for a sentence at the foot of the list. It goes on in a second line where a name would be cut.
pub fn sentence(glyph: &'static Icon, said: &str, tone: Tone, look: &Look) -> El {
    let words = text(said.to_owned()).font(SAID).color(look.theme.t.sidebar_foreground);
    told(glyph, words.wrap().max_lines(2).w(0.0).grow(1.0), tone, look).label(said)
}

/// The ground and the sign of such a row, with whatever stands beside it.
fn told(glyph: &'static Icon, words: El, tone: Tone, look: &Look) -> El {
    let t = &look.theme.t;
    let (ink, ground) = match tone {
        Tone::Plain => (quiet(look), t.row_hover),
        Tone::Warning => (t.warning_foreground, t.warning.alpha(0.12)),
        Tone::Broken => (t.destructive_foreground, t.destructive.alpha(0.12)),
    };
    row()
        .w_full()
        .min_h(34.0)
        .px(8.0)
        .py(6.0)
        .gap(8.0)
        .center_y()
        .radius(size::CONTROL_RADIUS)
        .fill(ground)
        .live_region(LiveRegion::Polite)
        .child(icon(glyph, size::ICON).color(ink).a11y_hidden())
        .child(words)
}

/// The same where a press does something about it.
pub fn asks(sentence: El, look: &Look) -> El {
    sentence.cursor(Cursor::Pointer).role("button").focusable(true).focus_ring(RING.0, RING.1, look.focus)
}

fn hint(said: &str, look: &Look) -> El {
    text(said.to_owned()).font(font::SMALL).color(look.theme.t.sidebar_muted).wrap().px(10.0).py(6.0)
}

/// The outlined little button below a sentence that says there is nothing.
fn small(look: &Look, glyph: Option<&'static Icon>, label: &str) -> El {
    let t = &look.theme.t;
    let ink = |it: El| it.color(t.sidebar_muted).group_color(t.sidebar_foreground);
    row()
        .h(26.0)
        .px(10.0)
        .gap(6.0)
        .center_y()
        .radius(size::SMALL_ROW_RADIUS)
        .border(1.0, t.sidebar_border)
        .hover(t.row_hover)
        .hover_group()
        .cursor(Cursor::Pointer)
        .role("button")
        .label(label)
        .focusable(true)
        .children(glyph.map(|it| ink(icon(it, 12.0)).ml(-2.0).mr(-2.0).a11y_hidden()))
        .child(ink(text(label.to_owned()).font(font::TINY_MEDIUM)))
}
