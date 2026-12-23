//! What was said on such a page and what happened there: the frame of a comment, one line for an event, and the
//! field below them.

use crucible_kit::Look;
use crucible_proto::Time;
use crucible_theme::{font, size};
use rune::{Color, El, Icon, col, icon, row, text};

use super::panel::{SIDE, line, small};
use crate::app::App;
use crate::overview;

/// The frame around what somebody said.
pub fn card(key: String, look: &Look) -> El {
    col()
        .key(key)
        .w_full()
        .radius(size::CONTROL_RADIUS)
        .border(1.0, line(look))
        .padding(1.0)
        .hover_group()
        .role("article")
}

/// The row at its top: who said it, and what can be done with it.
pub fn card_head(look: &Look) -> El {
    let ground = look.theme.t.muted;
    row()
        .key("head")
        .w_full()
        .min_h(44.0)
        .px(12.0)
        .py(10.0)
        .gap(8.0)
        .items_start()
        .fill(ground.alpha(ground.a * 0.25))
}

/// The sign before something that happened.
pub fn sign(glyph: &'static Icon, color: Color) -> El {
    icon(glyph, 14.0).color(color).a11y_hidden()
}

/// Something that happened, on one line: who did what, and when.
pub fn happened(app: &App, key: String, sign: El, by: &str, did: El, at: Time, look: &Look) -> El {
    let t = &look.theme.t;
    let by = (!by.is_empty())
        .then(|| text(by.to_owned()).key("author").font(font::SMALL_MEDIUM).color(t.foreground));
    let when = small(overview::ago(at, app.now, look.texts), t.muted_foreground).key("when").ml(4.0);
    row()
        .key(key)
        .w_full()
        // Easier to hit than it looks.
        .h(size::TARGET)
        .my(-0.5 * (size::TARGET - 16.0))
        .px(12.0)
        .gap(4.0)
        .center_y()
        .role("listitem")
        .child(row().size(14.0, 14.0).mr(4.0).center().child(sign))
        .children(by)
        .child(did.key("did"))
        .child(when)
}

/// What somebody did, in words.
pub fn did(said: impl Into<String>, look: &Look) -> El {
    small(said, look.theme.t.muted_foreground).truncate().shrink()
}

/// The field below all of it. It is one line with `acts` at its end until it is `unfolded`.
pub fn dock(key: &'static str, field: El, acts: El, unfolded: bool, look: &Look) -> El {
    let acts = acts.key("acts").gap(4.0).center_y().justify_end();
    let line = row().key("line").w_full().min_h(46.0).pl(6.0).gap(8.0).center_y();
    let line = line.child(field.w(0.0).grow(1.0));
    let face = crate::composer::face(look, false).key("comment").radius(size::CARD_RADIUS);
    let face = if unfolded {
        face.child(line.pr(6.0).pt(4.0)).child(acts.w_full().px(8.0).pb(8.0))
    } else {
        face.child(line.pr(8.0).child(acts))
    };
    col().key(key).w_full().px(SIDE).pt(4.0).pb(16.0).child(face)
}
