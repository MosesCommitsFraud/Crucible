//! A thread as two low lines: a mark, the title and the time, and below them its project or what it waits for.

use crucible_kit::Look;
use crucible_proto::Thread;
use crucible_theme::icons;
use rune::{Color, El, Icon, LoopSpec, TextStyle, col, el, icon, row, text};

use super::facts::Facts;
use super::state::Slot;
use super::{parts, row as thread, state};
use crate::app::App;
use crate::emblem;
use crate::overview::{self, Status, Wants};

/// How high it is.
pub const HIGH: f32 = 46.0;
/// The place of the mark, and what is between it and the words.
const MARK: f32 = 10.0;
const APART: f32 = 8.0;
const DOT: f32 = 6.0;
pub const FIRST: f32 = 18.0;
pub const SECOND: f32 = 16.0;
pub const TITLE: TextStyle = TextStyle::new(13.0, 500.0).lh(FIRST);
pub const DETAIL: TextStyle = TextStyle::new(11.5, 400.0).lh(SECOND);

pub fn entry(app: &App, thread: &Thread, look: &Look) -> El {
    let facts = Facts::of(app, thread);
    let end = |shown| thread::end(app, thread, Some(Slot { shown, unsaid: None }), look);
    let face = face(app, &facts, thread::rename(app, thread, look), end, look);
    thread::surface(app, thread, &facts, face, false, look)
}

/// The face of it. `end` draws the end of its first line around the time, and `renamed` stands in for the title.
pub fn face(app: &App, facts: &Facts, renamed: Option<El>, end: impl FnOnce(El) -> El, look: &Look) -> El {
    let title = renamed.unwrap_or_else(|| title(facts, look));
    let first = row()
        .key("top")
        .w_full()
        .h(FIRST)
        .gap(6.0)
        .center_y()
        .child(title)
        .children(parts::unsent(facts, look))
        .children(facts.pinned.then(|| parts::pin(look)))
        .child(end(time(facts, look)));
    let words = col().key("words").w(0.0).grow(1.0).child(first).child(detail(app, facts, look));
    around(mark(facts, look), words)
}

/// The same around two lines of something that is no thread yet.
pub fn laid(mark: El, first: El, second: El) -> El {
    let place = row().key("mark").size(MARK, FIRST).center().child(mark);
    around(place, col().key("words").w(0.0).grow(1.0).child(first).child(second))
}

fn around(mark: El, words: El) -> El {
    row().h(HIGH).px(APART).py(6.0).gap(APART).items_start().child(mark).child(words)
}

fn title(facts: &Facts, look: &Look) -> El {
    let ink = look.theme.t.sidebar_foreground;
    let said = if facts.title.is_empty() { look.texts.new_thread } else { facts.title };
    let title = text(said.to_owned()).key("title").font(TITLE).grow(1.0).shrink().min_w(48.0).truncate();
    let quiet = facts.recedes() && facts.wants == Wants::Nothing;
    if quiet { title.color(ink.alpha(ink.a * 0.8)).group_color(ink) } else { title.color(ink) }
}

/// What it is at the first look: it waits, it has news, or it works.
fn mark(facts: &Facts, look: &Look) -> El {
    let t = &look.theme.t;
    let place = row().key("mark").size(MARK, FIRST).center().a11y_hidden();
    let dot = |color: Color| el().key("dot").size(DOT, DOT).radius(DOT / 2.0).fill(color);
    if facts.away.is_some() && matches!(facts.status, Status::Working(_)) {
        return place.child(icon(&icons::UNPLUG, 12.0).color(t.sidebar_muted));
    }
    place.children(match facts.wants {
        Wants::Answer => Some(dot(t.warning)),
        Wants::Failed => Some(dot(t.destructive)),
        Wants::Look => Some(dot(t.sidebar_foreground)),
        Wants::Nothing => matches!(facts.status, Status::Working(_)).then(|| ring(t.sidebar_foreground)),
    })
}

/// It runs around while an agent works, and rests where it is under reduced motion.
fn ring(ink: Color) -> El {
    let (way, whole) = (ink.alpha(ink.a * 0.25), ink.alpha(ink.a * 0.8));
    let middle = MARK / 2.0;
    el().key("ring")
        .size(MARK, MARK)
        .radius(middle)
        .conic_gradient([0.5, 0.5], 0.0, [(0.0, way), (0.55, way), (0.95, whole), (1.0, way)])
        .looping(LoopSpec::conic_angle(1.8))
        .cutout_circle([middle, middle], middle - 1.5, middle - 0.75)
}

fn time(facts: &Facts, look: &Look) -> El {
    let t = &look.theme.t;
    let said = match facts.status {
        Status::Working(since) => overview::lasting(since, facts.now),
        _ => overview::short(facts.since, facts.now).unwrap_or_else(|| look.texts.just_now.to_owned()),
    };
    let time = text(said).key("time").font(DETAIL).color(t.sidebar_muted);
    row().key("state").center_y().a11y_hidden().child(time)
}

/// Where it works or what it waits for, and at the end what belongs to it, on which computer it is and who works.
fn detail(app: &App, facts: &Facts, look: &Look) -> El {
    let t = &look.theme.t;
    let said = |it: String| {
        text(it).key("said").font(DETAIL).color(t.sidebar_muted).truncate().w(0.0).grow(1.0).shrink()
    };
    // Which project it is in says the list itself where it shows only one.
    let alone = app.railed().is_some();
    let sign = (!alone).then(|| parts::sign(app, facts, 14.0, look));
    let (glyph, words) = match (reason(facts, look), facts.branch) {
        (Some(it), _) => (None, it),
        (None, _) if alone => place(facts),
        (None, Some(branch)) => (None, format!("{} · {branch}", name(app, facts, look))),
        (None, None) => (None, name(app, facts, look)),
    };
    let glyph = glyph.map(|it| icon(it, 12.0).key("glyph").color(t.sidebar_muted).a11y_hidden());
    // Where the words name it already, it needs no sign at the end.
    let machine = (!(alone && facts.branch.is_none())).then(|| machine(facts, look));
    let agent = facts.account.map(|it| {
        let sign = emblem::thread_sign(app, it, t.sidebar_muted, look, 13.0);
        row().key("agent").center_y().label(it.name.clone()).help(it.name.clone()).child(sign)
    });
    // The name of another computer leaves room for one only.
    let pulls = parts::pulls(facts, if facts.far { 1 } else { 2 }, look);
    row()
        .key("detail")
        .w_full()
        .h(SECOND)
        .gap(6.0)
        .center_y()
        .children(sign)
        .children(glyph)
        .child(said(words))
        .children(pulls)
        .children(parts::issues(facts, look))
        .children(machine)
        .children(agent)
}

/// The computer it works on, with its name if it is another one.
fn machine(facts: &Facts, look: &Look) -> El {
    let ink = look.theme.t.sidebar_muted;
    let (glyph, name) = &facts.machine;
    let sign = icon(*glyph, 12.0).key("sign").color(ink).a11y_hidden();
    let said = facts.far.then(|| text(name.clone()).key("name").font(DETAIL).color(ink).truncate().shrink());
    let place = row().key("machine").gap(4.0).max_w(80.0).min_w(12.0).center_y().child(sign).children(said);
    place.label(name.clone()).help(name.clone())
}

/// Why it stands where it does, unless that is only that there is something new.
fn reason(facts: &Facts, look: &Look) -> Option<String> {
    let texts = look.texts;
    if let Some(said) = state::away(facts, look) {
        return Some(said.to_owned());
    }
    let asks = || facts.asks.as_deref().map(str::to_owned);
    Some(match facts.status {
        Status::Permission => asks().unwrap_or_else(|| texts.status_permission.to_owned()),
        Status::Question => asks().unwrap_or_else(|| texts.awaits_answer.to_owned()),
        Status::Plan => match asks() {
            Some(it) => format!("{}: {it}", texts.plan_short),
            None => texts.plan.to_owned(),
        },
        Status::Limited => texts.limit_stopped.to_owned(),
        Status::Failed => asks().unwrap_or_else(|| texts.status_failed.to_owned()),
        Status::Working(_) if facts.goal => texts.works_on_goal.to_owned(),
        Status::Idle(_) if facts.woke => texts.woke.to_owned(),
        Status::Working(_) | Status::Idle(_) => return None,
    })
}

/// The same in words, with its project.
pub fn told(app: &App, facts: &Facts, look: &Look) -> String {
    let name = name(app, facts, look);
    reason(facts, look).map_or_else(|| name.clone(), |it| format!("{it}, {name}"))
}

fn name(app: &App, facts: &Facts, look: &Look) -> String {
    facts.project.map_or_else(|| look.texts.without_project.to_owned(), |it| app.title_of(it))
}

/// What tells it from the others of its project: what its agent does, or where it works.
fn place(facts: &Facts) -> (Option<&'static Icon>, String) {
    let works = matches!(facts.status, Status::Working(_));
    if let Some(step) = facts.step.filter(|_| works) {
        return (None, step.to_owned());
    }
    match facts.branch {
        Some(branch) => (Some(&icons::GIT_BRANCH), branch.to_owned()),
        None => (Some(facts.machine.0), facts.machine.1.clone()),
    }
}
