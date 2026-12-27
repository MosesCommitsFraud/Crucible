//! New threads that were begun and not sent, in a part of their own or above the folders.

use crucible_kit::Look;
use crucible_proto::ThreadId;
use crucible_theme::{font, icons, size};
use rune::{Cursor, El, Tx, col, el, icon, row, text};

use super::{RING, entry, list, parts, row as thread};
use crate::app::App;
use crate::emblem::emblem;
use crate::overview::Section;
use crate::unsent::Unsent;

/// How high one is at least: its two lines.
const LOWEST: f32 = 60.0;

/// The ground of what waits to be sent.
pub fn ground(face: El, look: &Look) -> El {
    let warning = look.theme.t.warning;
    face.fill(warning.alpha(0.04)).hover(warning.alpha(0.08))
}

pub fn pen(look: &Look) -> El {
    icon(&icons::SQUARE_PEN, 12.0).key("pen").color(look.theme.t.warning_foreground)
}

pub fn discard(look: &Look, act: impl Fn(&mut App) + 'static) -> El {
    thread::aside(&icons::X, look.texts.discard_draft).sign_size(12.0).build(look, act)
}

/// A part of the list for them, where that goes by what the threads need.
pub fn section(app: &App, look: &Look) -> Option<El> {
    let count = app.listed_unsent().len();
    let place = |rows: Vec<El>| {
        let heading = list::folds(Section::Drafts, look.texts.drafts, count, app, look);
        col().key("unsent").w_full().gap(1.0).child(heading).children(rows)
    };
    let row = |it: &Unsent| {
        let apart = if app.shows_entries() { 0.0 } else { 2.0 };
        let face = if app.shows_entries() { entry(app, it, look) } else { card(app, it, look) };
        col().key(it.id.to_string()).w_full().py(apart).child(face)
    };
    (count > 0).then(|| place(app.unfolded_unsent().into_iter().map(row).collect()))
}

/// The same above the folders of the projects.
pub fn cards(app: &App, look: &Look) -> Option<El> {
    let drafts = app.listed_unsent();
    if drafts.is_empty() {
        return None;
    }
    let high = parts::high(&app.list.layout).max(LOWEST);
    let cards = drafts
        .into_iter()
        .map(|it| col().key(it.id.to_string()).w_full().py(2.0).child(card(app, it, look).h(high)));
    let edge = look.theme.t.sidebar_border;
    let end = el().key("end").h(1.0).mx(10.0).mt(6.0).mb(-3.0).fill(edge.alpha(edge.a * 0.6));
    Some(col().key("unsent").w_full().gap(1.0).children(cards).child(end))
}

/// What stands for its project, and how that is called.
fn place(app: &App, draft: &Unsent, side: f32, look: &Look) -> (El, String) {
    let project = draft.project.and_then(|it| app.state.projects.get(&it));
    let name = project.map_or_else(|| look.texts.without_project.to_owned(), |it| app.title_of(it));
    let sign = match project {
        Some(project) => emblem(app, project, look, side),
        None => icon(&icons::FOLDER, side).color(super::quiet(look)).a11y_hidden(),
    };
    (sign, name)
}

/// As low as the threads around it.
fn entry(app: &App, draft: &Unsent, look: &Look) -> El {
    let t = &look.theme.t;
    let said = draft.said(look.texts);
    let (sign, name) = place(app, draft, 14.0, look);
    let label = format!("{said}, {}, {name}", look.texts.unsent_draft);
    let ink = t.sidebar_foreground;
    let title = text(said).key("said").font(entry::TITLE).color(ink.alpha(ink.a * 0.8)).group_color(ink);
    let title = title.truncate().grow(1.0).shrink();
    let end = end(app, draft.id, look);
    let first = row().key("top").w_full().h(entry::FIRST).gap(6.0).center_y().child(title).child(end);
    let name = text(name).key("project").font(entry::DETAIL).color(t.secondary_label).truncate().shrink();
    let second = row().key("detail").w_full().h(entry::SECOND).gap(6.0).center_y();
    let face = entry::laid(pen(look).a11y_hidden(), first, second.child(sign).child(name));
    pressed(app, draft.id, label, face, false, look)
}

fn card(app: &App, draft: &Unsent, look: &Look) -> El {
    let (t, texts, id) = (&look.theme.t, look.texts, draft.id);
    let said = draft.said(texts);
    let (sign, name) = place(app, draft, 16.0, look);
    let label = format!("{said}, {}, {name}", texts.unsent_draft);
    let first = row()
        .key("top")
        .w_full()
        .h(20.0)
        .gap(6.0)
        .center_y()
        .child(pen(look).a11y_hidden())
        .child(sign)
        .child(
            text(name)
                .key("project")
                .font(font::SMALL_MEDIUM)
                .color(t.secondary_label)
                .truncate()
                .grow(1.0)
                .shrink(),
        )
        .child(end(app, id, look));
    let words = text(said).key("said").font(font::UI_MEDIUM).color(t.foreground.alpha(0.9)).truncate();
    let face = col().px(10.0).py(8.0).gap(2.0).child(first).child(words);
    pressed(app, id, label, face, true, look)
}

/// The surface of one, with all that a press on it does.
fn pressed(app: &App, id: ThreadId, label: String, face: El, tinted: bool, look: &Look) -> El {
    let t = &look.theme.t;
    let open = app.is_writing(id);
    let face = face
        .key("card")
        .w_full()
        .radius(size::SMALL_ROW_RADIUS)
        .cursor(Cursor::Pointer)
        .role("treeitem")
        .label(label)
        .a11y_selected(open)
        .focusable(true)
        .focus_ring(RING.0, RING.1, look.focus)
        .hover_group()
        .on_press(move |app: &mut App, tx: &mut Tx| app.go_to_row(id, tx))
        .on_secondary_press(move |app: &mut App, at, _| app.list.unsent_menu = Some((id, at)));
    match (open, tinted) {
        (true, _) => face.fill(t.row_active),
        (false, true) => ground(face, look),
        (false, false) => face.hover(t.row_hover),
    }
}

/// The number that opens it while the key for that is held, or the way to be rid of it under the pointer.
fn end(app: &App, id: ThreadId, look: &Look) -> El {
    match app.list.numbered.iter().position(|it| *it == id) {
        Some(at) => thread::number(at + 1, look),
        None => thread::swaps(el(), Some(discard(look, move |app: &mut App| app.discard_unsent(id)))),
    }
}
