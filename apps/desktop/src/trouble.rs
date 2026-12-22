//! What went wrong, over the upper end of the page until it is put away.

use crucible_kit::{Button, Look, Size};
use crucible_proto::TurnState;
use crucible_theme::{font, icons, size};
use rune::{El, icon, row, text};

use crate::app::App;
use crate::reason::said;

/// The widest the banner gets, and what it keeps to the sides.
const WIDEST: f32 = 768.0;
const SIDE: f32 = 16.0;

impl App {
    /// What an action failed at, or else the last turn of the open thread.
    fn trouble(&self, look: &Look) -> Option<String> {
        if let Some(problem) = &self.problem {
            return Some(said(problem, look.texts));
        }
        let turn = self.state.turns.get(&self.open?)?;
        // The line of one that sums up says it by itself.
        let news = turn.state == TurnState::Failed && self.seen_failed != Some(turn.id) && !turn.compacts;
        turn.error.clone().filter(|_| news)
    }

    fn put_trouble_away(&mut self) {
        if self.problem.take().is_none() {
            self.seen_failed = self.open.and_then(|it| self.state.turns.get(&it)).map(|it| it.id);
        }
    }
}

/// On a page `width` wide that begins below the bar.
pub fn banner(app: &App, look: &Look, width: f32) -> Option<El> {
    let t = &look.theme.t;
    let words = app.trouble(look)?;
    let away = Button::sign(&icons::X, look.texts.dismiss_error)
        .size(Size::Xs)
        .build(look, App::put_trouble_away)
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
        .radius(12.0)
        .fill(t.destructive.alpha(0.04))
        .border(1.0, t.destructive.alpha(0.32))
        .child(row().h(24.0).center_y().child(sign))
        .child(row().min_h(24.0).min_w(0.0).shrink().center_y().child(words))
        .child(away);
    let place = row().key("problem-place").w(width).justify_center().absolute(0.0, size::HEADER + 12.0);
    // Solid, as the conversation goes on behind it.
    let ground =
        row().max_w(WIDEST.min(width - 2.0 * SIDE)).min_w(0.0).shrink().radius(12.0).fill(t.background);
    Some(place.child(ground.child(card)))
}
