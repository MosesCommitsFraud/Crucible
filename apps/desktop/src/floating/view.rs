//! How the floating browser is drawn, moved and resized. After DevBench, see THIRD_PARTY_NOTICES.md.

use crucible_kit::{Button, Kind, Look, Size as High};
use crucible_theme::{icons, size};
use rune::{Color, Cursor, Drag, El, Phase, Shadow, Tx, el, row};

use super::frame::{Frame, Room, Way, frame, moved, resized};
use crate::app::App;
use crate::browser;
use crate::info;

const RADIUS: f32 = 12.0;
/// What the point that moves it keeps away from the corner.
const INSET: f32 = 8.0;
const POINT: f32 = 8.0;
/// How far the pointer finds an edge, and a corner.
const EDGE: f32 = 8.0;
const CORNER: f32 = 16.0;

/// How the chat is laid out around it.
pub struct Chat {
    pub wide: f32,
    pub high: f32,
    /// What the bar takes above it.
    pub above: f32,
    /// How wide the lines are, and whether the infos stand beside them.
    pub lane: f32,
    pub infos: bool,
}

fn room(app: &App, look: &Look, chat: &Chat) -> Room {
    let composer = look.chat.min(chat.lane - 2.0 * crucible_chat::GUTTER);
    let left = (chat.lane - composer) / 2.0;
    let right = chat.wide - size::INFO_GAP;
    Room {
        size: (chat.wide, chat.high),
        composer: Some(((left, left + composer), app.dock.get())),
        infos: chat.infos.then(|| ((right - size::INFO, right), size::INFO_GAP + info::high(app))),
    }
}

pub fn view(app: &App, look: &Look, chat: &Chat, layer: &mut Vec<El>) -> Option<El> {
    let float = app.float()?;
    let t = &look.theme.t;
    let (page, room) = (app.browser.page_size(), room(app, look, chat));
    let frame = frame(page, &room, float.width, float.at);
    let shade = |y: f32, blur: f32, spread: f32, strong: f32| Shadow {
        y,
        blur,
        spread,
        color: Color::BLACK.alpha(strong),
        ..Shadow::default()
    };
    let shown = el()
        .key("floating-page")
        .w_full()
        .h_full()
        .radius(RADIUS)
        .clip_rounded(RADIUS)
        .fill(t.muted)
        .child(browser::floating(app, look, layer));
    let ring = el()
        .key("ring")
        .absolute(0.0, 0.0)
        .size(frame.width, frame.height)
        .radius(RADIUS)
        .border(1.0, t.border.alpha(t.border.a * 0.8))
        .inert()
        .a11y_hidden();
    let ways: [(&str, Way); 8] = [
        ("north", (0, -1)),
        ("south", (0, 1)),
        ("west", (-1, 0)),
        ("east", (1, 0)),
        ("northwest", (-1, -1)),
        ("northeast", (1, -1)),
        ("southwest", (-1, 1)),
        ("southeast", (1, 1)),
    ];
    let handles = ways.map(|(key, way)| handle(key, way, frame, page, room));
    Some(
        el().key("floating")
            .absolute(frame.x, chat.above + frame.y)
            .size(frame.width, frame.height)
            .radius(RADIUS)
            .box_shadow(shade(25.0, 50.0, -12.0, 0.35))
            .role("region")
            .label(look.texts.floating)
            .child(shown)
            .child(ring)
            .children(handles)
            .child(hold(app, look, frame, room)),
    )
}

/// An edge or a corner, which reaches a little out of it.
fn handle(key: &'static str, way: Way, frame: Frame, page: (f32, f32), room: Room) -> El {
    let corner = way.0 != 0 && way.1 != 0;
    let deep = if corner { CORNER } else { EDGE };
    let along = |way: i8, whole: f32| match way {
        -1 => (-deep / 2.0, deep),
        1 => (whole - deep / 2.0, deep),
        _ => (0.0, whole),
    };
    let ((x, wide), (y, high)) = (along(way.0, frame.width), along(way.1, frame.height));
    let cursor = match way {
        (_, 0) => Cursor::ResizeColumn,
        (0, _) => Cursor::ResizeRow,
        (a, b) if a == b => Cursor::ResizeNwse,
        _ => Cursor::ResizeNesw,
    };
    el().key(key).absolute(x, y).size(wide, high).cursor(cursor).a11y_hidden().on_drag(
        move |app: &mut App, drag: &mut Drag, _: &mut Tx| {
            let Some(start) = take_hold(app, drag, frame) else { return };
            let now = resized(start, way, (drag.dx, drag.dy), page, &room);
            app.change_float(|it| (it.at, it.width) = (Some((now.x, now.y)), Some(now.width)));
        },
    )
}

/// Where it was when the drag began, while the pointer moves it.
fn take_hold(app: &mut App, drag: &Drag, frame: Frame) -> Option<Frame> {
    match drag.phase {
        Phase::Down => app.floating.held = Some(frame),
        Phase::Move => return app.floating.held,
        Phase::Up => app.floating.held = None,
    }
    None
}

/// A point that moves it and that opens what else there is to do.
fn hold(app: &App, look: &Look, frame: Frame, room: Room) -> El {
    let (t, texts) = (&look.theme.t, look.texts);
    let drag = move |app: &mut App, drag: &mut Drag, _: &mut Tx| {
        if let Some(start) = take_hold(app, drag, frame) {
            let at = moved(start, (drag.dx, drag.dy), &room);
            app.change_float(|it| it.at = Some(at));
        }
    };
    let held = app.floating.held.is_some();
    let cursor = if held { Cursor::Grabbing } else { Cursor::Grab };
    if !app.floating.ways {
        let point = el()
            .key("point")
            .size(POINT, POINT)
            .radius(POINT / 2.0)
            .fill(t.foreground.alpha(t.foreground.a * 0.25))
            .border(1.0, t.background.alpha(t.background.a * 0.7));
        // The pointer finds it more easily than it is seen.
        let around = size::TARGET;
        let inside = (around - POINT) / 2.0;
        return row()
            .key("hold")
            .absolute(frame.width - INSET - POINT - inside, INSET - inside)
            .size(around, around)
            .center()
            .cursor(cursor)
            .role("button")
            .label(texts.floating_ways)
            .focusable(true)
            .focus_ring(2.0, 0.0, look.focus)
            .on_press(|app: &mut App| app.floating.ways = true)
            .on_hover_change(|app: &mut App, inside, _: &mut Tx| app.floating.ways |= inside)
            .on_drag(drag)
            .child(point.a11y_hidden());
    }
    /// With its edge, and with what it keeps free around the buttons.
    const HIGH: f32 = 32.0;
    let button = |glyph, said| Button::sign(glyph, said).kind(Kind::Ghost).size(High::Xs);
    let dock = button(&icons::PANEL_RIGHT, texts.floating_dock).build(look, App::dock_float).key("dock");
    let close = button(&icons::X, texts.floating_close).build(look, App::close_float).key("close");
    let wide = 2.0 * size::TARGET + 2.0 + 6.0;
    row()
        .key("ways")
        .absolute(frame.width - INSET - wide, INSET)
        .size(wide, HIGH)
        .px(2.0)
        .gap(2.0)
        .center()
        .radius(size::CONTROL_RADIUS)
        .fill(t.popover)
        .border(1.0, t.border.alpha(t.border.a * 0.8))
        .box_shadow(Shadow {
            y: 10.0,
            blur: 15.0,
            spread: -3.0,
            color: Color::BLACK.alpha(0.2),
            ..Shadow::default()
        })
        .cursor(cursor)
        .on_hover_change(|app: &mut App, inside, _: &mut Tx| app.floating.ways = inside)
        .on_drag(drag)
        .child(dock)
        .child(close)
}
