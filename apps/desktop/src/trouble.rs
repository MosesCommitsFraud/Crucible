//! What an action failed at: on the pill above the field, or over the upper end of a page without one.

use crucible_kit::{Button, Look, Size};
use crucible_theme::{font, icons, size};
use rune::{El, col, icon, row, text};

use crate::app::App;
use crate::banner::{Note, Rank, close};
use crate::reason::{is_lost, said};

/// The widest the banner gets, and what it keeps to the sides.
const WIDEST: f32 = 768.0;
const SIDE: f32 = 16.0;

/// Until it is put away. That a turn failed is said where it did.
pub fn note(app: &App, look: &Look) -> Option<Note> {
    let texts = look.texts;
    let words = said(app.problem.as_ref()?, texts);
    let sign = (&icons::ALERT_CIRCLE, look.theme.t.destructive);
    let away = close(look, "dismiss", texts.dismiss_error).on_press(|app: &mut App| app.problem = None);
    Some(Note::new("problem", sign, words).rank(Rank::Fails).acts(vec![away]))
}

/// On a page `width` wide that begins below the bar. That the daemon is gone says the list, and the chat.
pub fn banner(app: &App, look: &Look, width: f32) -> Option<El> {
    let t = &look.theme.t;
    let words = said(app.problem.as_ref().filter(|it| !is_lost(it))?, look.texts);
    let away = Button::sign(&icons::X, look.texts.dismiss_error)
        .size(Size::Xs)
        .build(look, |app: &mut App| app.problem = None)
        .key("dismiss");
    let sign = icon(&icons::ALERT_CIRCLE, size::ICON).color(t.destructive).a11y_hidden();
    let words = text(words)
        .key("said")
        .font(font::UI)
        .color(t.destructive_foreground.alpha(0.8))
        .wrap()
        .wrap_anywhere()
        .max_lines(6)
        .selectable(true)
        .shrink();
    let card = row()
        .key("problem")
        .role("alert")
        .min_w(0.0)
        .shrink()
        .px(14.0)
        .py(12.0)
        .gap(8.0)
        .items_start()
        .radius(size::CARD_RADIUS)
        .fill(t.destructive.alpha(0.04))
        .border(1.0, t.destructive.alpha(0.32))
        .child(row().h(24.0).center_y().child(sign))
        .child(row().min_h(24.0).min_w(0.0).shrink().center_y().child(words))
        .child(away);
    // Solid, as the page goes on behind it.
    let ground = row().max_w(WIDEST.min(width - 2.0 * SIDE)).min_w(0.0).radius(size::CARD_RADIUS);
    let ground = ground.fill(t.background).child(card);
    Some(col().key("problem-place").w(width).items_center().absolute(0.0, size::HEADER + 12.0).child(ground))
}
