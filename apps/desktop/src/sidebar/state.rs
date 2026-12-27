//! The state of a thread as a picture and a word.

use crucible_kit::Look;
use crucible_proto::Thread;
use crucible_theme::{font, icons};
use rune::{Color, El, Icon, TextStyle, row, text};

use super::facts::Facts;
use crate::app::App;
use crate::overview::{self, Status, Wants};

/// Between a picture and its word.
const APART: f32 = 4.0;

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
            (&icons::SPINNER, if goal { texts.works_on_goal } else { texts.works }, t.info_foreground)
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

/// How much of a line is left for its state together with the title or the name before it, and how much of that the
/// name wants.
#[derive(Clone, Copy)]
pub struct Room {
    pub left: f32,
    pub name: f32,
}

impl Room {
    /// Where there is always enough for both.
    pub const PLENTY: Self = Self { left: f32::MAX, name: 0.0 };
    /// So much of a name is always worth more than a word for a state that has a picture as well.
    const NAME: f32 = 96.0;

    pub fn beside(name: &str, font: TextStyle, left: f32) -> Self {
        Self { left, name: wide(name, font).min(Self::NAME) }
    }
}

/// How wide these words are in one line.
pub fn wide(said: &str, font: TextStyle) -> f32 {
    rune::text::measure(said, &[], font, None).0.ceil()
}

/// What stands for the state of a thread, and the word for it if there was no room for that.
pub struct Slot {
    pub shown: El,
    pub unsaid: Option<&'static str>,
}

/// Its state, or when something happened last. `lasts` says how long it works already.
pub fn slot(facts: &Facts, side: f32, lasts: bool, room: Room, look: &Look) -> Slot {
    if let Some(signs) = signs(facts, lasts, look) {
        return signs.within(room, side);
    }
    let said = match facts.status {
        Status::Idle(since) => {
            Some(overview::short(since, facts.now).unwrap_or_else(|| look.texts.just_now.to_owned()))
        }
        _ => None,
    };
    let ink = look.theme.t.secondary_label;
    let said = said.map(|it| text(it).key("time").font(font::SMALL).color(ink));
    Slot { shown: place().children(said), unsaid: None }
}

/// Only the picture of it, for a row whose words say the rest. What was finished long ago is no news there.
pub fn mark(facts: &Facts, side: f32, look: &Look) -> Option<El> {
    let old = facts.wants == Wants::Nothing && facts.unread && !facts.woke && !facts.expects;
    if old && facts.away.is_none() && matches!(facts.status, Status::Idle(_)) {
        return None;
    }
    signs(facts, false, look).map(|it| crucible_kit::glyph(it.glyph, side, it.color).key("glyph"))
}

/// Whether it says that the thread woke up, and nothing more important.
pub fn says_woke(facts: &Facts, look: &Look) -> bool {
    facts.woke && !facts.expects && sign(facts.status, facts.unread, facts.goal, look).is_none()
}

/// Only its state, if there is one.
pub fn only(facts: &Facts, side: f32, room: Room, look: &Look) -> Slot {
    let signs = signs(facts, true, look);
    signs.map_or_else(|| Slot { shown: place(), unsaid: None }, |it| it.within(room, side))
}

fn place() -> El {
    row().key("state").gap(APART).center_y().a11y_hidden()
}

/// A picture of its state, a word for it, and how long that lasts already.
struct Signs {
    glyph: &'static Icon,
    said: &'static str,
    time: Option<String>,
    color: Color,
}

impl Signs {
    /// The word is there only if the name before it keeps what it wants. The row itself says it to a screen reader.
    fn within(self, room: Room, side: f32) -> Slot {
        let Self { glyph, said, time, color } = self;
        let long = |it: &str| APART + wide(it, font::SMALL_MEDIUM);
        let needs = side + long(said) + time.as_deref().map_or(0.0, long);
        let fits = room.left - needs >= room.name;
        let word = |it: String| text(it).font(font::SMALL_MEDIUM).color(color);
        let shown = place()
            .child(crucible_kit::glyph(glyph, side, color).key("glyph"))
            .children(fits.then(|| word(said.to_owned()).key("word")))
            .children(time.map(|it| word(it).key("time")));
        if fits {
            return Slot { shown, unsaid: None };
        }
        Slot { shown: shown.help(said), unsaid: Some(said) }
    }
}

fn signs(facts: &Facts, lasts: bool, look: &Look) -> Option<Signs> {
    let t = &look.theme.t;
    if let Some(said) = away(facts, look) {
        return Some(Signs { glyph: &icons::UNPLUG, said, time: None, color: t.muted_foreground });
    }
    if facts.expects {
        let color = t.muted_foreground;
        return Some(Signs { glyph: &icons::HOURGLASS, said: look.texts.status_expects, time: None, color });
    }
    if let Some((glyph, said, color)) = sign(facts.status, facts.unread, facts.goal, look) {
        let time = match facts.status {
            Status::Working(since) if lasts => Some(overview::lasting(since, facts.now)),
            _ => None,
        };
        return Some(Signs { glyph, said, time, color });
    }
    let woke =
        Signs { glyph: &icons::ALARM_CLOCK, said: look.texts.woke, time: None, color: t.warning_foreground };
    facts.woke.then_some(woke)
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
    if facts.expects {
        return texts.expects_agents.into();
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
    match overview::span(since, now, texts) {
        Some(span) => format!("{said}, {span}"),
        None => said.to_owned(),
    }
}
