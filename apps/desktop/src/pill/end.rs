//! The way back to the end of the conversation.

use crucible_kit::{KeepsFocus, Look};
use crucible_theme::{font, icons};
use rune::{Cursor, Curve, Easing, El, Transition, Tx, icon, row, text};

use super::HIGH;
use crate::app::App;

const SIDE: f32 = 26.0;
const COMES: Curve = Curve::tween(0.16, Easing::EASE_OUT);

fn go(app: &mut App, tx: &mut Tx) {
    tx.scroll_to_bottom(app.chat.place());
}

/// What it says, with what waits there.
fn says(app: &App, look: &Look) -> String {
    let waiting = app.thread().map_or(0, |it| it.queue.len());
    let end = look.texts.scroll_to_end;
    if waiting == 0 { end.to_owned() } else { format!("{end} · {}", (look.texts.messages_wait)(waiting)) }
}

/// At the right end of the pill.
pub fn arrow(app: &App, look: &Look) -> El {
    let (t, says) = (&look.theme.t, says(app, look));
    let round = row()
        .key("to-end")
        .size(SIDE, SIDE)
        .center()
        .radius(SIDE / 2.0)
        .fill(t.foreground.alpha(0.08))
        .hover(t.foreground.alpha(0.08))
        .cursor(Cursor::Pointer)
        .role("button")
        .label(says.clone())
        .help(says)
        .focusable(true)
        .focus_ring(2.0, -1.0, look.focus)
        .keeps_focus()
        .transition(Transition::scale(0.65).combined(Transition::opacity()))
        .transition_motion(COMES, COMES)
        .child(icon(&icons::ARROW_DOWN, 13.0).color(t.muted_foreground).a11y_hidden())
        .on_press(go);
    row().key("to-end-place").pr(2.0).child(round)
}

/// The pill itself, where it has nothing else to say.
pub fn alone(app: &App, look: &Look) -> El {
    let (t, says) = (&look.theme.t, says(app, look));
    row()
        .key("to-end")
        .h(HIGH)
        .min_w(0.0)
        .px(13.0)
        .gap(8.0)
        .center_y()
        .radius(HIGH / 2.0)
        .hover(t.foreground.alpha(0.05))
        .cursor(Cursor::Pointer)
        .role("button")
        .label(says.clone())
        .focusable(true)
        .focus_ring(2.0, -2.0, look.focus)
        .keeps_focus()
        .child(icon(&icons::CHEVRON_DOWN, 14.0).color(t.muted_foreground).a11y_hidden())
        .child(text(says).key("said").font(font::SMALL_MEDIUM).color(t.foreground).truncate().shrink())
        .on_press(go)
}
