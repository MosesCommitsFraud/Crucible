//! New threads that were begun and not sent, above the threads.

use crucible_kit::Look;
use crucible_proto::ThreadId;
use crucible_theme::{font, icons, size};
use rune::{Cursor, El, Tx, col, el, icon, row, text};

use super::{RING, parts, row as thread};
use crate::app::App;
use crate::emblem::emblem;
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

pub fn list(app: &App, look: &Look) -> Option<El> {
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

fn card(app: &App, draft: &Unsent, look: &Look) -> El {
    let (t, texts, id) = (&look.theme.t, look.texts, draft.id);
    let said = draft.said(texts);
    let project = draft.project.and_then(|it| app.state.projects.get(&it));
    let name = project.map_or_else(|| texts.without_project.to_owned(), |it| app.title_of(it));
    let sign = match project {
        Some(project) => emblem(app, project, look, 16.0),
        None => icon(&icons::FOLDER, 16.0).color(super::quiet(look)).a11y_hidden(),
    };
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
    let open = app.is_writing(id);
    let face = col()
        .key("card")
        .w_full()
        .px(10.0)
        .py(8.0)
        .gap(2.0)
        .radius(size::SMALL_ROW_RADIUS)
        .cursor(Cursor::Pointer)
        .role("treeitem")
        .label(label)
        .a11y_selected(open)
        .focusable(true)
        .focus_ring(RING.0, RING.1, look.focus)
        .hover_group()
        .on_press(move |app: &mut App, tx: &mut Tx| app.go_to_row(id, tx))
        .on_secondary_press(move |app: &mut App, at, _| app.list.unsent_menu = Some((id, at)))
        .child(first)
        .child(words);
    if open { face.fill(t.row_active) } else { ground(face, look) }
}

/// The number that opens it while the key for that is held, or the way to be rid of it under the pointer.
fn end(app: &App, id: ThreadId, look: &Look) -> El {
    match app.list.numbered.iter().position(|it| *it == id) {
        Some(at) => thread::number(at + 1, look),
        None => thread::swaps(el(), Some(discard(look, move |app: &mut App| app.discard_unsent(id)))),
    }
}
