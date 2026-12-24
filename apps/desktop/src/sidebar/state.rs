//! The state of a thread as a picture and a word.

use crucible_kit::Look;
use crucible_proto::Thread;
use crucible_theme::{font, icons};
use rune::{Color, El, Icon, icon, row, text};

use super::facts::Facts;
use crate::app::App;
use crate::overview::{self, Status};

/// The one state of a thread, unless nothing happens in it. Each has a shape of its own, so that the colour is never
/// needed to tell them apart.
pub fn sign(
    status: Status,
    unread: bool,
    goal: bool,
    look: &Look,
) -> Option<(&'static Icon, &'static str, Color)> {
    let (t, texts) = (&look.theme.t, look.texts);
    Some(match status {
        Status::Permission => (&icons::SHIELD_ALERT_FILLED, texts.status_permission, t.warning_foreground),
        Status::Question => (&icons::CIRCLE_HELP_FILLED, texts.status_question, t.question_foreground),
        Status::Plan => (&icons::USER_ALERT_FILLED, texts.needs_you, t.warning_foreground),
        Status::Limited => (&icons::CIRCLE_ALERT_FILLED, texts.limited, t.warning_foreground),
        Status::Failed => (&icons::CIRCLE_ALERT_FILLED, texts.status_failed, t.destructive_foreground),
        Status::Working(_) => {
            (&icons::CIRCLE_DASHED, if goal { texts.works_on_goal } else { texts.works }, t.info_foreground)
        }
        Status::Idle(_) if unread => (&icons::CIRCLE_CHECK_FILLED, texts.status_done, t.success_foreground),
        Status::Idle(_) => return None,
    })
}

/// Its state as a word and a colour, for a list without pictures of them.
pub fn word(app: &App, thread: &Thread, look: &Look) -> Option<(&'static str, Color)> {
    sign(overview::status(app, thread), thread.unread, crate::goal::pursued(thread), look)
        .map(|(_, said, color)| (said, color))
}

/// Its state, or when something happened last. `lasts` says how long it works already.
pub fn slot(facts: &Facts, side: f32, lasts: bool, look: &Look) -> El {
    let place = place();
    if let Some(signs) = signs(facts, side, lasts, look) {
        return place.children(signs);
    }
    let Status::Idle(since) = facts.status else { return place };
    let said = overview::short(since, facts.now).unwrap_or_else(|| look.texts.just_now.to_owned());
    place.child(text(said).key("time").font(font::SMALL).color(look.theme.t.secondary_label))
}

/// Whether it says that the thread woke up, and nothing more important.
pub fn says_woke(facts: &Facts, look: &Look) -> bool {
    facts.woke && sign(facts.status, facts.unread, facts.goal, look).is_none()
}

/// Only its state, if there is one.
pub fn only(facts: &Facts, side: f32, look: &Look) -> El {
    place().children(signs(facts, side, true, look).into_iter().flatten())
}

fn place() -> El {
    row().key("state").gap(4.0).center_y().a11y_hidden()
}

/// A picture of its state, a word for it, and how long that lasts already.
fn signs(facts: &Facts, side: f32, lasts: bool, look: &Look) -> Option<Vec<El>> {
    let word = |said: String, color: Color| text(said).font(font::SMALL_MEDIUM).color(color);
    let glyph = |it, color: Color| icon(it, side).key("glyph").color(color);
    if let Some(said) = away(facts, look) {
        let color = look.theme.t.muted_foreground;
        return Some(vec![glyph(&icons::UNPLUG, color), word(said.to_owned(), color).key("word")]);
    }
    if let Some((sign, said, color)) = sign(facts.status, facts.unread, facts.goal, look) {
        let mut signs = vec![glyph(sign, color), word(said.to_owned(), color).key("word")];
        if let Status::Working(since) = facts.status
            && lasts
        {
            signs.push(word(overview::lasting(since, facts.now), color).key("time"));
        }
        return Some(signs);
    }
    let color = look.theme.t.warning_foreground;
    facts
        .woke
        .then(|| vec![glyph(&icons::ALARM_CLOCK, color), word(look.texts.woke.to_owned(), color).key("word")])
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

/// Whether it still works is not known while its computer is away.
pub fn away(facts: &Facts, look: &Look) -> Option<&'static str> {
    let lost = facts.away.filter(|_| matches!(facts.status, Status::Working(_)))?;
    Some(if lost { look.texts.host_offline } else { look.texts.connects_again })
}

pub fn describe(facts: &Facts, look: &Look) -> String {
    let (texts, unread, now) = (look.texts, facts.unread, facts.now);
    if let Some(said) = away(facts, look) {
        return said.into();
    }
    let (said, since) = match facts.status {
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
