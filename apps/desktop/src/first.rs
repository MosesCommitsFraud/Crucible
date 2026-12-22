//! The page of a window without any project: what comes first.

use crucible_kit::{Button, Kind, Look, Size};
use crucible_theme::{font, icons, size};
use rune::{El, TextStyle, Tx, col, row, text};

use crate::app::{App, Connection};

const QUESTION: TextStyle = TextStyle::new(30.0, 600.0).lh(36.0);

/// Until there is a project, or the user wants a thread without one.
pub fn shown(app: &App) -> bool {
    app.open.is_none()
        && !app.free
        && app.connection == Connection::Connected
        && app.state.projects.is_empty()
}

pub fn page(app: &App, look: &Look) -> Option<El> {
    if !shown(app) {
        return None;
    }
    let (t, texts) = (&look.theme.t, look.texts);
    let add = Button::new(texts.add_project).kind(Kind::Main).size(Size::Sm).glyph(&icons::PLUS);
    let without = Button::new(texts.start_without).size(Size::Sm).glyph(&icons::MESSAGE_SQUARE_DASHED);
    let ways = row()
        .key("choices")
        .mt(24.0)
        .gap(8.0)
        .justify_center()
        .child(add.build(look, |app: &mut App, tx: &mut Tx| app.add_project_from(tx)).key("add-project"))
        .child(
            without
                .build(look, |app: &mut App, tx: &mut Tx| {
                    app.choose_project(None);
                    app.write(tx);
                })
                .key("without-project"),
        );
    let words = text(texts.first_steps).key("said").font(font::UI).color(t.muted_foreground);
    let about = col()
        .key("about")
        .items_center()
        .child(text(texts.question_free).key("question").font(QUESTION).color(t.foreground).wrap())
        .child(words.mt(4.0).wrap())
        .child(ways);
    Some(col().key("main").w_full().grow(1.0).min_h(0.0).center().px(size::PAGE_SIDE).child(about))
}
