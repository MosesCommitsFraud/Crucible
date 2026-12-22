//! The state of a thread as a picture and a word.

use crucible_kit::Look;
use crucible_proto::{Thread, Time};
use crucible_theme::{font, icons};
use rune::{Color, El, Icon, icon, row, text};

use crate::app::App;
use crate::overview::{self, Status};

/// The one state of a thread, unless nothing happens in it. Each has a shape of its own, so that the colour is never
/// needed to tell them apart.
fn sign(status: Status, unread: bool, look: &Look) -> Option<(&'static Icon, &'static str, Color)> {
    let (t, texts) = (&look.theme.t, look.texts);
    Some(match status {
        Status::Permission => (&icons::SHIELD_ALERT_FILLED, texts.status_permission, t.warning_foreground),
        Status::Question => (&icons::CIRCLE_HELP_FILLED, texts.status_question, t.question_foreground),
        Status::Plan => (&icons::USER_ALERT_FILLED, texts.needs_you, t.warning_foreground),
        Status::Limited => (&icons::CIRCLE_ALERT_FILLED, texts.limited, t.warning_foreground),
        Status::Failed => (&icons::CIRCLE_ALERT_FILLED, texts.status_failed, t.destructive_foreground),
        Status::Working(_) => (&icons::CIRCLE_DASHED, texts.works, t.info_foreground),
        Status::Idle(_) if unread => (&icons::CIRCLE_CHECK_FILLED, texts.status_done, t.success_foreground),
        Status::Idle(_) => return None,
    })
}

/// Its state as a word and a colour, for a list without pictures of them.
pub fn word(app: &App, thread: &Thread, look: &Look) -> Option<(&'static str, Color)> {
    sign(overview::status(app, thread), thread.unread, look).map(|(_, said, color)| (said, color))
}

/// Its state, or when something happened last. `lasts` says how long it works already.
pub fn slot(app: &App, thread: &Thread, side: f32, lasts: bool, look: &Look) -> El {
    let t = &look.theme.t;
    let status = overview::status(app, thread);
    let place = row().key("state").gap(4.0).center_y().a11y_hidden();
    let word = |said: String, color: Color| text(said).font(font::SMALL_MEDIUM).color(color);
    if let Some((glyph, said, color)) = sign(status, thread.unread, look) {
        let time = match status {
            Status::Working(since) if lasts => Some(overview::lasting(since, app.now)),
            _ => None,
        };
        return place
            .child(icon(glyph, side).key("glyph").color(color))
            .child(word(said.to_owned(), color).key("word"))
            .children(time.map(|it| word(it, color).key("time")));
    }
    let Status::Idle(since) = status else { return place };
    if app.open != Some(thread.id) && overview::woke(app, thread) {
        let color = t.warning_foreground;
        let glyph = icon(&icons::ALARM_CLOCK, side).key("glyph").color(color);
        return place.child(glyph).child(word(look.texts.woke.to_owned(), color).key("word"));
    }
    let said = overview::short(since, app.now).unwrap_or_else(|| look.texts.just_now.to_owned());
    place.child(text(said).key("time").font(font::SMALL).color(t.secondary_label))
}

/// The threads a folder holds back, as one dot: what needs the user first, then news, then who works.
pub fn dot(app: &App, threads: &[&Thread], look: &Look) -> Option<(Color, &'static str)> {
    let (t, texts) = (&look.theme.t, look.texts);
    let has = |wanted: fn(Status, bool) -> bool| {
        threads.iter().any(|it| wanted(overview::status(app, it), it.unread))
    };
    if has(|it, _| it.waits() || it == Status::Limited) {
        Some((t.warning, texts.needs_you))
    } else if has(|it, _| it == Status::Failed) {
        Some((t.destructive, texts.status_failed))
    } else if has(|it, unread| unread && matches!(it, Status::Idle(_))) {
        Some((t.success, texts.unread))
    } else {
        has(|it, _| matches!(it, Status::Working(_))).then_some((t.info, texts.works))
    }
}

pub fn describe(status: Status, unread: bool, now: Time, look: &Look) -> String {
    let texts = look.texts;
    let (said, since) = match status {
        Status::Permission => return texts.status_permission.into(),
        Status::Question => return texts.status_question.into(),
        Status::Plan => return texts.needs_you.into(),
        Status::Limited => return texts.limit_stopped.into(),
        Status::Failed => return texts.status_failed.into(),
        Status::Working(since) => (texts.works, since),
        Status::Idle(since) => (if unread { texts.unread } else { texts.rests }, since),
    };
    match overview::span(since, now) {
        Some(span) => format!("{said}, {span}"),
        None => said.to_owned(),
    }
}
