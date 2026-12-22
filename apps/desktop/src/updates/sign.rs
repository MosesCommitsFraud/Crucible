//! The sign of updates at the bottom of the sidebar, and the question before the window starts anew.

use crucible_kit::{Button, Kind, Look, Texts};
use crucible_theme::{icons, size};
use rune::{Color, Cursor, El, LoopSpec, el, icon, row};
use rune_kit::ProgressCircle;

use super::{Broken, Stage, Updates};
use crate::app::App;
use crate::everything::capsule::capsule;
use crate::sheet::Sheet;
use crate::sidebar::quiet;

const SIDE: f32 = 32.0;

/// What the next press does, or what goes on.
pub fn said(updates: &Updates, texts: &Texts) -> String {
    let of = |words: &str, version: &str| words.replace("{version}", version);
    match (&updates.stage, updates.broken) {
        (Stage::Idle, _) => texts.newer_look.to_owned(),
        (Stage::Looking, _) => texts.newer_looking.to_owned(),
        (Stage::Current, _) => texts.newer_none.to_owned(),
        (Stage::Offered(it), Some(Broken::Loading)) => of(texts.newer_not_loaded_retry, &it.version),
        (Stage::Offered(it), _) if updates.by_itself() => of(texts.newer_ready_to_load, &it.version),
        (Stage::Offered(it), _) => of(texts.newer_by_hand, &it.version),
        (Stage::Loading(_, percent), _) => texts.newer_loading.replace("{percent}", &percent.to_string()),
        (Stage::Loaded(it, _), Some(Broken::Installing)) => of(texts.newer_not_installed_retry, &it.version),
        (Stage::Loaded(it, _), _) => of(texts.newer_loaded, &it.version),
    }
}

/// Only where there is something to update or this build looks for it: a sign that never does anything would only
/// confuse. `room` is how wide it may become while everything is updated.
pub fn sign(app: &App, room: f32, look: &Look, layer: &mut Vec<El>) -> Option<El> {
    let updates = &app.updates;
    let t = &look.theme.t;
    if let Some(run) = &app.everything.run {
        let shown = icon(&icons::CIRCLE_ARROW_UP, size::ICON).color(t.sidebar_foreground);
        return Some(capsule(app, run, shown, room, look, layer));
    }
    let plan = app.plan(look.texts);
    if plan.is_shared() && !matches!(updates.stage, Stage::Loading(..)) {
        let shown = icon(&icons::CIRCLE_ARROW_UP, size::ICON).a11y_hidden().color(t.sidebar_foreground);
        let button = round(plan.summary(look.texts), look).child(shown).fill(t.sidebar_control);
        return Some(pressable(button, look).on_press(App::ask_for_everything));
    }
    if !updates.on() {
        return None;
    }
    let glyph = |it| icon(it, size::ICON).a11y_hidden();
    let looks = app.looks_for_programs() && matches!(updates.stage, Stage::Idle | Stage::Current);
    let turning = looks || updates.stage == Stage::Looking;
    let shown = match &updates.stage {
        _ if turning => glyph(&icons::REFRESH).looping(LoopSpec::rotation(1.0)),
        Stage::Idle | Stage::Looking | Stage::Current => glyph(&icons::REFRESH),
        Stage::Offered(_) | Stage::Loading(..) => glyph(&icons::DOWNLOAD),
        Stage::Loaded(..) => glyph(&icons::ROTATE_CW),
    };
    let ink = if updates.offer().is_some() { t.sidebar_foreground } else { quiet(look) };
    let beside = match &updates.stage {
        Stage::Offered(_) => Some(dot(ink, t.sidebar_control)),
        Stage::Loading(_, percent) => Some(ring(*percent, ink, look)),
        Stage::Loaded(..) => Some(tick(look)),
        _ => None,
    };
    let words = if turning { look.texts.newer_looking.to_owned() } else { said(updates, look.texts) };
    let button = round(words, look).child(shown.color(ink)).children(beside);
    let button = if updates.offer().is_some() { button.fill(t.sidebar_control) } else { button };
    let button = if updates.busy() || turning {
        button.disabled(true)
    } else {
        pressable(button, look).on_press(App::go_on_updating)
    };
    Some(if turning { button.opacity(0.6) } else { button })
}

fn round(words: String, look: &Look) -> El {
    row()
        .key("update")
        .size(SIDE, SIDE)
        .center()
        .radius(SIDE / 2.0)
        .role("button")
        .label(words.clone())
        .help(words)
        .focusable(true)
        .focus_ring(2.0, 0.0, look.focus)
}

fn pressable(button: El, look: &Look) -> El {
    button.hover(look.theme.t.row_hover).cursor(Cursor::Pointer)
}

/// Something small at the corner of the sign, cut out of it.
fn corner(at: (f32, f32), wide: f32, ink: Color, around: Color) -> El {
    let edge = wide + 4.0;
    row()
        .key("corner")
        .absolute(at.0 - 2.0, at.1 - 2.0)
        .size(edge, edge)
        .center()
        .radius(edge / 2.0)
        .fill(around)
        .a11y_hidden()
        .child(row().size(wide, wide).center().radius(wide / 2.0).fill(ink))
}

fn dot(ink: Color, around: Color) -> El {
    corner((20.0, 6.0), 6.0, ink, around)
}

fn tick(look: &Look) -> El {
    let t = &look.theme.t;
    let sign = icon(&icons::CHECK, 8.0).color(t.background).a11y_hidden();
    corner((18.0, 18.0), 10.0, t.foreground, t.background).child(el().absolute(3.0, 3.0).child(sign))
}

fn ring(percent: u8, ink: Color, look: &Look) -> El {
    let ring = ProgressCircle::new(f32::from(percent) / 100.0)
        .size(29.5)
        .thickness(1.5)
        .color(ink)
        .track_color(ink.alpha(0.22 * ink.a))
        .build(&look.theme.kit);
    el().key("ring").absolute(1.25, 1.25).child(ring).a11y_hidden()
}

pub fn question(app: &App, look: &Look, layer: &mut Vec<El>) {
    let (true, Some(offer)) = (app.updates.asked, app.updates.offer()) else { return };
    let texts = look.texts;
    let back = |app: &mut App| app.updates.asked = false;
    let buttons = vec![
        Button::new(texts.cancel).kind(Kind::Outline).build(look, back).key("cancel"),
        Button::new(texts.newer_restart).kind(Kind::Main).build(look, App::install_update).key("act"),
    ];
    let title = &texts.newer_restart_asked.replace("{version}", &offer.version);
    Sheet { key: "update-now", title, why: texts.newer_restart_why, width: 512.0, body: None, buttons, back }
        .ask(look, layer);
}
