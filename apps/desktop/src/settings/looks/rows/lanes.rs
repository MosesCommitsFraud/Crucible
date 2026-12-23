//! The lines of a row and what is hidden, with the parts on them to drag about.

use crucible_kit::{Button, Kind, Look, Size, Texts};
use crucible_theme::{font, icons, size};
use rune::{Color, DragPayload, PointerEvent};
use rune::{Cursor, El, Icon, KeyEvent, PayloadHover, Shadow, Tx, col, el, icon, row, text};
use rune_kit::{Menu, MenuItem};

use crate::app::App;
use crate::sidebar::Layout;
use crate::sidebar::layout::{Key, Line, Part, Piece};

const LANE: f32 = 44.0;
const LABEL: f32 = 56.0;
const CHIP: f32 = 28.0;
/// How far around a line something can be dropped on it.
const AROUND: f32 = 3.0;

pub fn name(part: Part, texts: &Texts) -> &'static str {
    match part {
        Part::Title => texts.row_title,
        Part::ProjectIcon => texts.row_project_icon,
        Part::ProjectName => texts.row_project_name,
        Part::Environment => texts.environment,
        Part::Branch => texts.row_branch,
        Part::Step => texts.last_step,
        Part::Terminals => texts.row_terminals,
        Part::PullRequest => texts.pull_request,
        Part::Issues => texts.issues,
        Part::Agent => texts.row_provider,
        Part::Subagents => texts.row_subagents,
        Part::Time => texts.row_time,
        Part::Spacer => texts.row_spacer,
    }
}

pub fn name_of(line: Line, texts: &Texts) -> &'static str {
    match line {
        Line::Top => texts.row_top,
        Line::Middle => texts.row_middle,
        Line::Bottom => texts.row_bottom,
        Line::Hidden => texts.row_hidden,
    }
}

fn sign(part: Part) -> &'static Icon {
    match part {
        Part::Title | Part::Spacer => &icons::TYPE,
        Part::ProjectIcon => &icons::SQUARE_DASHED,
        Part::ProjectName => &icons::FOLDER,
        Part::Environment => &icons::LAPTOP,
        Part::Branch => &icons::GIT_BRANCH,
        Part::Step => &icons::LIST_DETAILS,
        Part::Terminals => &icons::TERMINAL,
        Part::PullRequest => &icons::GIT_PULL_REQUEST,
        Part::Issues => &icons::CIRCLE_DOT,
        Part::Agent => &icons::CHIP,
        Part::Subagents => &icons::AGENT,
        Part::Time => &icons::CLOCK,
    }
}

fn form(part: Part, other: bool, texts: &Texts) -> &'static str {
    match (part, other) {
        (Part::Title, false) => texts.row_one_line,
        (Part::Title, true) => texts.row_two_lines,
        (_, false) => texts.row_icon_and_name,
        (_, true) => texts.row_icon_only,
    }
}

/// What the element of a piece is called.
pub fn key((part, nth): Key) -> String {
    format!("piece-{part:?}-{nth}").to_lowercase()
}

pub fn lanes(app: &App, look: &Look, above: &mut Vec<El>) -> El {
    let lanes: Vec<_> = Line::ALL.into_iter().map(|it| lane(app, it, look, above)).collect();
    col().key("lanes").w_full().my(-AROUND).children(lanes)
}

fn lane(app: &App, line: Line, look: &Look, above: &mut Vec<El>) -> El {
    let (t, texts) = (&look.theme.t, look.texts);
    let (pieces, dragged) = (app.list.layout.on(line), app.arranging.dragged);
    let goes = app.arranging.goes.filter(|it| it.0 == line).map(|it| it.1);
    let mark = || el().key("goes-here").size(2.0, 20.0).mx(-4.0).radius(1.0).fill(t.primary).a11y_hidden();
    let mut chips = Vec::new();
    // The one that is dragged does not count, as it leaves its place first.
    let mut at = 0;
    for piece in pieces {
        let stays = dragged != Some(piece.key());
        chips.extend((stays && goes == Some(at)).then(mark));
        at += usize::from(stays);
        chips.push(draggable(app, *piece, look, above));
    }
    chips.extend(goes.is_some_and(|it| it >= at).then(mark));
    if chips.is_empty() {
        let ink = t.muted_foreground.alpha(t.muted_foreground.a * 0.7);
        chips.push(text(texts.row_drop_here).key("empty").font(font::SMALL).color(ink));
    }
    let label = text(name_of(line, texts)).key("label").font(font::SMALL).color(t.muted_foreground);
    let chips =
        row().key("chips").grow(1.0).shrink().min_w(0.0).gap(6.0).center_y().flex_wrap().children(chips);
    let refuses = dragged.is_some_and(|it| !Layout::takes(line, it));
    let face = row()
        .key("lane")
        .w_full()
        .min_h(LANE)
        .px(12.0)
        .py(6.0)
        .gap(12.0)
        .center_y()
        .radius(size::CONTROL_RADIUS)
        .role("group")
        .label(name_of(line, texts))
        .child(row().w(LABEL).child(label))
        .child(chips);
    let face = match (goes.is_some(), line) {
        (true, _) => {
            face.fill(t.accent.alpha(t.accent.a * 0.5)).border(1.0, look.focus.alpha(look.focus.a * 0.5))
        }
        (false, Line::Hidden) => face.border(1.0, t.border).border_dash(3.0, 3.0),
        (false, _) => face.fill(t.muted.alpha(t.muted.a * 0.5)),
    };
    let face = if refuses { face.opacity(0.5) } else { face };
    let place = move |app: &App, point: PointerEvent| {
        let [left, top, ..] = app.arranging.lanes.get(&line).copied().unwrap_or_default();
        [left + point.x, top + point.y]
    };
    col()
        .key(format!("{line:?}").to_lowercase())
        .w_full()
        .py(AROUND)
        .child(face)
        .on_layout_tx(move |app: &mut App, at, tx| {
            app.arranging.lanes.insert(line, at);
            tx.live_only();
        })
        .accepts_payload(move |_: &App, it: &DragPayload| {
            it.downcast_ref::<Key>().is_some_and(|it| Layout::takes(line, *it))
        })
        .on_payload_hover(move |app: &mut App, hover: &PayloadHover, _| match hover.point() {
            Some(point) if hover.over() => app.drag_piece(line, place(app, point)),
            _ => _ = app.arranging.goes.take_if(|it| it.0 == line),
        })
        .on_payload_drop(move |app: &mut App, _: &DragPayload, point: PointerEvent, _: &mut Tx| {
            app.drag_piece(line, place(app, point));
            app.drop_piece();
        })
}

fn draggable(app: &App, piece: Piece, look: &Look, above: &mut Vec<El>) -> El {
    let (texts, moved) = (look.texts, piece.key());
    let named = name(piece.part, texts);
    let spacer = piece.part == Part::Spacer;
    let shown = {
        let look = look.clone();
        move |_: &App| chip(piece, &look, true)
    };
    let face = chip(piece, look, false)
        .key(key(moved))
        .cursor(Cursor::Grab)
        .role("button")
        .label(texts.row_move.replacen("{}", named, 1))
        .focusable(true)
        .focus_ring(2.0, -2.0, look.focus)
        .on_key(move |app: &mut App, key: &KeyEvent, tx: &mut Tx| app.move_piece(moved, key, tx))
        .drag_payload(moved)
        .drag_threshold(4.0)
        .drag_preview(shown)
        .drag_preview_opacity(1.0)
        .on_payload_drag_start(move |app: &mut App, _, _| app.arranging.dragged = Some(moved))
        .on_payload_drag_end(|app: &mut App, _, _| {
            (app.arranging.dragged, app.arranging.goes) = (None, None);
        })
        .on_layout_tx(move |app: &mut App, at, tx| {
            app.arranging.pieces.insert(moved, at);
            tx.live_only();
        });
    let face = if spacer { face.min_w(64.0).grow(1.0) } else { face.help(named) };
    let face = if piece.part.has_forms() {
        framed(look)
            .key(format!("{}-forms", key(moved)))
            .pr(2.0)
            .child(face)
            .child(forms(app, piece, look, above))
    } else {
        face
    };
    if app.arranging.dragged == Some(moved) { face.opacity(0.4) } else { face }
}

fn framed(look: &Look) -> El {
    let t = &look.theme.t;
    row().h(CHIP).center_y().radius(size::SMALL_ROW_RADIUS).fill(t.background).border(1.0, t.border)
}

/// `lifted` is how it looks at the pointer.
fn chip(piece: Piece, look: &Look, lifted: bool) -> El {
    let (t, texts) = (&look.theme.t, look.texts);
    let quiet = |by: f32| t.muted_foreground.alpha(t.muted_foreground.a * by);
    let word = |said: &'static str, ink: Color| text(said).font(font::SMALL).color(ink);
    if piece.part == Part::Spacer {
        return row()
            .h(CHIP)
            .center()
            .radius(size::SMALL_ROW_RADIUS)
            .border(1.0, quiet(0.35))
            .border_dash(3.0, 3.0)
            .child(word(texts.row_space, quiet(0.6)));
    }
    let forms = piece.part.has_forms();
    let face = if forms && !lifted { row().h(CHIP - 4.0).center_y().pr(2.0) } else { framed(look).pr(8.0) };
    let form = forms.then(|| word(form(piece.part, piece.other, texts), quiet(0.7)).key("form"));
    let more = icon(&icons::CHEVRON_DOWN, 14.0).key("more").color(t.muted_foreground).a11y_hidden();
    let face = face
        .pl(4.0)
        .gap(6.0)
        .radius(size::SMALL_ROW_RADIUS)
        .child(icon(&icons::GRIP_VERTICAL, 12.0).key("grip").color(quiet(0.5)).a11y_hidden())
        .child(icon(sign(piece.part), 14.0).key("sign").color(t.muted_foreground).a11y_hidden())
        .child(word(name(piece.part, texts), t.foreground).key("name"))
        .children(form)
        .children((forms && lifted).then_some(more));
    if !lifted {
        return face;
    }
    face.box_shadow(Shadow {
        y: 4.0,
        blur: 6.0,
        spread: -1.0,
        color: Color::BLACK.alpha(0.1),
        ..Shadow::default()
    })
}

/// The button of a piece that can look in two ways.
fn forms(app: &App, piece: Piece, look: &Look, above: &mut Vec<El>) -> El {
    let (texts, moved, part) = (look.texts, piece.key(), piece.part);
    let said = texts.row_show_as.replacen("{}", name(part, texts), 1);
    let state = match part {
        Part::Title => &app.arranging.title,
        Part::Branch => &app.arranging.branch,
        _ => &app.arranging.machine,
    };
    let sign = Button::sign(&icons::CHEVRON_DOWN, &said).kind(Kind::GhostMuted).size(Size::Xs);
    let menu = Menu::new(format!("forms-{part:?}").to_lowercase())
        .label(said.clone())
        .trigger(sign.face(look))
        .show_access_keys(false)
        .open_state(state, move |app: &mut App| app.menu_of(part))
        .group_label(said);
    [false, true]
        .into_iter()
        .fold(menu, |menu, other| {
            let item = MenuItem::new(form(part, other, texts)).key(if other { "other" } else { "usual" });
            menu.item(item.radio(piece.other == other).on_select(move |app: &mut App| {
                app.list.layout.show_as(moved, other);
            }))
        })
        .build(&look.theme.kit, above)
}
