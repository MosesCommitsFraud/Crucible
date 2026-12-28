//! The use of the agents at a glance: how long their limits last, what was done on which day and by whom. It stands
//! below the field of a new thread, and the course of the limits also in the details of a thread.

use std::cell::RefCell;
use std::collections::BTreeSet;
use std::rc::Rc;

use crucible_kit::{Area, Look, Texts, dithered, speckled};
use crucible_proto::Time;
use crucible_theme::{font, icons, size};
use rune::{
    Color, Cursor, El, Icon, LineCap, LocalTime, Shape, canvas_with, col, el, icon, row, spacer, text,
};

use super::course::{AFTER, BEFORE, Course};
use super::figures::{Slots, count, day, money, span, whole_percent};
use super::limits::shown;
use super::overview::{provider_color, provider_name};
use super::sums::by_slot;
use super::{DAY, Home, MINUTE, Period};
use crate::app::App;
use crate::emblem;
use crate::info::items::Item;
use crate::settings::Page;

/// What is shown gets no older.
const FRESH: Time = 5 * MINUTE;
/// How many days the curves of the agents have.
const DAYS: usize = 14;
/// A month, whose cost is named.
const MONTH: usize = 30;
const WEEK: usize = 7;

const GAP: f32 = 8.0;
const PAD: f32 = 12.0;
/// How high what a card draws is.
const DRAWN: f32 = 72.0;
const LABELS: f32 = 14.0;
/// Two cards side by side need this much.
const TWO: f32 = 520.0;
/// Two words above a chart stand so far from each other at least, as a part of its width.
const APART: f32 = 0.15;
/// How full the square of a day is, by how much was done.
pub const FULL: [f32; 4] = [0.3, 0.52, 0.76, 1.0];

/// What the numbers were made of. Anything else than that needs new ones.
#[derive(PartialEq)]
struct Key {
    slot: Time,
    places: Vec<(Home, Option<Time>, usize, usize)>,
    accounts: Vec<(String, Option<Time>)>,
    hidden: BTreeSet<String>,
}

#[derive(Default)]
pub struct Kept(RefCell<Option<(Key, Rc<Glance>)>>);

pub struct Glance {
    pub courses: Vec<Course>,
    /// The tokens of each day, and the number of the first.
    days: Vec<u64>,
    first: i64,
    /// What each agent used on the last days.
    agents: Vec<(String, Vec<u64>)>,
    /// What the last month cost, as far as that is known.
    cost: f64,
}

impl App {
    /// Adds up once for as long as nothing is new, since a page is drawn anew with every letter that is written.
    pub fn glance(&self) -> Rc<Glance> {
        let now = (self.clock)();
        let places = self.shown_places().map(|it| {
            let known = it.counted.and_then(|it| it.known.as_ref());
            let uses = it.counted.and_then(|it| it.elsewhere.as_ref()).map_or(0, |it| it.uses.len());
            (it.home(), known.map(|it| it.0), known.map_or(0, |it| it.1.len()), uses)
        });
        let accounts = self.shown_places().flat_map(|it| it.accounts);
        let key = Key {
            slot: now / FRESH,
            places: places.collect(),
            accounts: accounts.map(|it| (it.id.clone(), it.limits_at)).collect(),
            hidden: self.spending.shown.hidden.clone(),
        };
        let mut kept = self.spending.glance.0.borrow_mut();
        if let Some((known, glance)) = &*kept
            && *known == key
        {
            return glance.clone();
        }
        let glance = Rc::new(self.look_over(now));
        *kept = Some((key, glance.clone()));
        glance
    }

    fn look_over(&self, now: Time) -> Glance {
        let slots = Slots::of(Period::Quarter, now);
        let used = self.used(&slots);
        let all = by_slot(used.iter(), &slots);
        let last = |sums: &[u64]| sums[sums.len().saturating_sub(DAYS)..].to_vec();
        let agents = super::overview::active(&used).into_iter().map(|(provider, _)| {
            let own = by_slot(used.iter().filter(|it| it.provider() == provider), &slots);
            let own: Vec<_> = own.iter().map(|it| it.tokens()).collect();
            (provider, last(&own))
        });
        Glance {
            courses: self.courses(now),
            agents: agents.filter(|it| it.1.iter().any(|it| *it > 0)).collect(),
            days: all.iter().map(|it| it.tokens()).collect(),
            first: slots.days()[0],
            cost: all.iter().rev().take(MONTH).map(|it| it.cost).sum(),
        }
    }
}

/// Below the field of a new thread. `wide` is how much room there is. Nothing where nothing is known.
pub fn cards(app: &App, look: &Look, wide: f32) -> Option<El> {
    if !app.settings.glance {
        return None;
    }
    let glance = app.glance();
    let mut cards: Vec<El> = glance.courses.iter().map(|it| course_card(app, it, look)).collect();
    if glance.days.iter().any(|it| *it > 0) {
        cards.push(activity(&glance, look));
        cards.extend((!glance.agents.is_empty()).then(|| agents(&glance, look)));
    }
    if cards.is_empty() {
        return None;
    }
    let across = if wide >= TWO { 2 } else { 1 };
    let mut rows = Vec::new();
    let mut cards = cards.into_iter().peekable();
    while cards.peek().is_some() {
        let some: Vec<_> = cards.by_ref().take(across).map(|it| it.w(0.0).grow(1.0)).collect();
        rows.push(row().key(format!("row-{}", rows.len())).w_full().gap(GAP).children(some));
    }
    Some(col().key("glance").w_full().gap(GAP).children(rows))
}

/// A card that leads to the page with everything.
fn card(key: String, label: String, look: &Look) -> El {
    let t = &look.theme.t;
    col()
        .key(key)
        .min_w(0.0)
        .padding(PAD)
        .gap(6.0)
        .radius(size::CARD_RADIUS)
        .fill(t.background.alpha(0.55))
        .border(1.0, t.border)
        .hover(look.theme.calm.rest)
        .cursor(Cursor::Pointer)
        .role("button")
        .label(label)
        .focusable(true)
        .focus_ring(2.0, 0.0, look.focus)
        .on_press(|app: &mut App| app.show_page(Page::Usage))
}

/// What a card is about, and at its end what there is to say in short.
fn head(sign: El, name: String, end: El, look: &Look) -> El {
    let name = text(name).key("name").font(font::SMALL_MEDIUM).color(look.theme.t.muted_foreground);
    row()
        .key("head")
        .w_full()
        .gap(6.0)
        .center_y()
        .a11y_hidden()
        .child(row().size(14.0, 14.0).center().child(sign))
        .child(name.truncate().shrink())
        .child(spacer())
        .child(end)
}

fn quiet(said: String, look: &Look) -> El {
    text(said).font(font::even(font::SMALL)).color(look.theme.t.muted_foreground)
}

fn sign(glyph: &'static Icon, look: &Look) -> El {
    icon(glyph, 13.0).color(look.theme.t.muted_foreground)
}

/// Whether it lasts, if that is known, and whether that is a warning.
fn verdict(course: &Course, now: Time, texts: &Texts) -> Option<(String, bool)> {
    if let Some(out) = course.out {
        return Some((texts.course_out.replacen("{}", &span(out.saturating_sub(now), texts), 1), true));
    }
    (!course.will.is_empty()).then(|| (texts.course_lasts.to_owned(), false))
}

fn verdict_line(course: &Course, now: Time, look: &Look) -> El {
    match verdict(course, now, look.texts) {
        Some((said, true)) => quiet(said, look).color(look.theme.t.warning_foreground),
        Some((said, false)) => quiet(said, look),
        None => el(),
    }
    .key("lasts")
}

/// When something comes back next, and how much.
fn back(course: &Course, now: Time, texts: &Texts) -> Option<String> {
    let (at, much) = course.back.first()?;
    let much = whole_percent(*much, texts);
    Some(texts.limit_refill.replacen("{}", &much, 1).replacen("{}", &span(at - now, texts), 1))
}

/// All of it: whose it is, what is left, whether it lasts and the course itself.
fn about_course(app: &App, course: &Course, high: f32, look: &Look) -> ([El; 3], String) {
    let (t, texts, now) = (&look.theme.t, look.texts, (app.clock)());
    let used = app.settings.shows_used;
    let name = provider_name(&course.provider, look);
    let percent = whole_percent(shown(course.left.round(), used), texts);
    let words = if used { texts.limits_used } else { texts.limits_left };
    let back = back(course, now, texts);
    let lasts = verdict(course, now, texts).map(|it| it.0);
    let label = [Some(format!("{name}: {percent} {words}")), lasts, back.clone()];
    let label = label.into_iter().flatten().collect::<Vec<_>>().join(", ");
    let head = head(emblem::agent(&course.provider, look, 14.0), name, verdict_line(course, now, look), look);
    let left = row()
        .key("left")
        .w_full()
        .items_end()
        .gap(5.0)
        .a11y_hidden()
        .child(text(percent).key("percent").font(font::FIGURE).color(t.foreground))
        .child(quiet(words.to_owned(), look).pb(3.0))
        .child(spacer())
        .children(back.map(|it| quiet(it, look).key("back").pb(3.0)));
    ([head, left, graph(app, course, high, look)], label)
}

fn course_card(app: &App, course: &Course, look: &Look) -> El {
    let (parts, label) = about_course(app, course, DRAWN - LABELS, look);
    card(format!("course-{}", course.provider), label, look).children(parts)
}

/// The same as a line of the details of a thread, for the agent that works in it.
pub fn in_details(app: &App, look: &Look) -> Option<El> {
    // Below the field of a new thread it is there already.
    if app.open.is_none() && app.settings.glance {
        return None;
    }
    let provider = &app.account()?.provider;
    let glance = app.glance();
    let course = glance.courses.iter().find(|it| it.provider == *provider)?;
    let ([head, left, graph], label) = about_course(app, course, 44.0, look);
    // The line of the week above it says already how much is left.
    let left = (!app.settings.details.has(Item::Usage)).then_some(left);
    let line = col()
        .key("course")
        .w_full()
        .px(10.0)
        .py(6.0)
        .gap(4.0)
        .radius(size::CONTROL_RADIUS)
        .hover(look.theme.calm.rest)
        .cursor(Cursor::Pointer)
        .role("button")
        .label(label)
        .focusable(true)
        .focus_ring(2.0, -2.0, look.focus)
        .child(head)
        .children(left)
        .child(graph);
    Some(line.on_press(|app: &mut App| {
        app.info = false;
        app.show_page(Page::Usage);
    }))
}

/// On the page of the usage, where what is left stands below it.
pub fn on_page(app: &App, provider: &str, look: &Look) -> Option<El> {
    let glance = app.glance();
    let course = glance.courses.iter().find(|it| it.provider == provider)?;
    let now = (app.clock)();
    let lasts = verdict(course, now, look.texts).map(|it| it.0);
    let label = [Some(look.texts.show_course.to_owned()), lasts, back(course, now, look.texts)];
    let label = label.into_iter().flatten().collect::<Vec<_>>().join(", ");
    let end = back(course, now, look.texts).map(|it| quiet(it, look).key("back"));
    let head = row().key("head").w_full().a11y_hidden().child(verdict_line(course, now, look));
    let it = col()
        .key("course")
        .w_full()
        .px(14.0)
        .py(10.0)
        .gap(6.0)
        .radius(size::CARD_RADIUS)
        .border(1.0, look.theme.t.border)
        .role("img")
        .label(label)
        .child(head.child(spacer()).children(end));
    Some(it.child(graph(app, course, 110.0, look)))
}

/// Something in the middle of `at`, which is a part of the width.
fn centred(at: f32, it: El) -> El {
    let half = at.min(1.0 - at).max(0.001);
    let place = row().absolute(0.0, 0.0).w_full().h(LABELS);
    let room = |wide: f32| el().w(0.0).grow(wide.max(0.0));
    let middle = row().w(0.0).grow(2.0 * half).justify_center().child(it);
    place.child(room(at - half)).child(middle).child(room(1.0 - at - half))
}

/// What was left during the last days and what will be, with the days below it.
fn graph(app: &App, course: &Course, high: f32, look: &Look) -> El {
    let (t, texts, now) = (&look.theme.t, look.texts, (app.clock)());
    let used = app.settings.shows_used;
    let (from, whole) = (now.saturating_sub(BEFORE), (BEFORE + AFTER) as f64);
    let along = |at: Time| (at.saturating_sub(from) as f64 / whole).clamp(0.0, 1.0) as f32;
    let points = |points: &[(Time, f64)]| {
        points.iter().map(|it| [along(it.0), shown(it.1, used) as f32 / 100.0]).collect::<Vec<_>>()
    };
    let color = provider_color(&course.provider, look);
    let will = color.alpha(color.a * 0.5);
    let areas = vec![
        Area { color, points: points(&course.was), open: false },
        Area { color: will, points: points(&course.will), open: true },
    ];
    let here = along(now);
    let (line, mark) = (t.border, t.foreground.alpha(t.foreground.a * 0.55));
    let lines = canvas_with(move |[wide, high], _| {
        let half = (high / 2.0).round() + 0.5;
        let shape = Shape::new().line([0.0, half], [wide, half], 1.0, LineCap::Butt, line);
        let shape = shape.line([0.0, high - 0.5], [wide, high - 0.5], 1.0, LineCap::Butt, line);
        let at = (here * wide).round() + 0.5;
        shape.line([at, 0.0], [at, high], 1.0, LineCap::Butt, mark)
    });
    let fills = |it: El| it.absolute(0.0, 0.0).w_full().h_full();
    let plot =
        el().key("plot").w_full().h(high).child(fills(dithered(areas))).child(fills(lines).a11y_hidden());

    let tiny = |said: String, color: Color| text(said).font(font::even(font::LEAST)).color(color);
    let mut last = here;
    let mut above = vec![centred(here, tiny(texts.now_short.to_owned(), t.muted_foreground)).key("now")];
    for (at, (time, much)) in course.back.iter().enumerate() {
        let place = along(*time);
        if *time < now + AFTER && place - last >= APART && place <= 0.95 {
            let said = tiny(format!("+{}", whole_percent(*much, texts)), t.foreground);
            above.push(centred(place, said).key(format!("back-{at}")));
            last = place;
        }
    }
    let above = el().key("above").w_full().h(LABELS).children(above);
    col()
        .key("graph")
        .w_full()
        .a11y_hidden()
        .child(above)
        .child(plot)
        .child(days(from, now + AFTER, look).pt(3.0))
}

/// The names of the days, each below its day. One of which little is seen has none.
fn days(from: Time, to: Time, look: &Look) -> El {
    let names: Vec<_> = look.texts.weekdays_short.split(' ').collect();
    let mut parts = Vec::new();
    let mut begin = from;
    while begin < to {
        let number = day(begin, LocalTime::at);
        // The hour may change on the way, so the end of the day is looked for.
        let mut end = begin + MINUTE - begin % MINUTE;
        while end < to && day(end, LocalTime::at) == number {
            end += 15 * MINUTE;
        }
        let end = end.min(to);
        let part = (end - begin) as f32 / DAY as f32;
        let name = names.get((number + 4).rem_euclid(WEEK as i64) as usize).copied().unwrap_or_default();
        let name = text(name).font(font::LEAST).color(look.theme.t.muted_foreground);
        let place = row().key(format!("day-{number}")).w(0.0).grow(part).justify_center();
        parts.push(place.children((part > 0.6).then_some(name)));
        begin = end;
    }
    row().key("days").w_full().children(parts)
}

/// The tokens of every day of the last weeks.
fn activity(glance: &Glance, look: &Look) -> El {
    let (t, texts) = (&look.theme.t, look.texts);
    let total = texts.goal_tokens.replacen("{}", &count(glance.days.iter().sum(), texts), 1);
    let mut busy: Vec<_> = glance.days.iter().copied().filter(|it| *it > 0).collect();
    busy.sort_unstable();
    // By rank, as on GitHub: one wild day does not make the others pale.
    let steps = [1, 2, 3].map(|it| busy.get(busy.len() * it / 4).copied().unwrap_or(u64::MAX));
    let before = (glance.first + 4).rem_euclid(WEEK as i64) as usize;
    let weeks = (before + glance.days.len()).div_ceil(WEEK);
    let full: Vec<Option<f32>> = glance
        .days
        .iter()
        .map(|day| (*day > 0).then(|| FULL[steps.iter().filter(|it| day > *it).count()]))
        .collect();
    let (ink, empty) = (t.primary, t.foreground.alpha(0.07));
    let drawn = canvas_with(move |[wide, high], scale| {
        let pitch = [wide / weeks as f32, high / WEEK as f32];
        full.iter().enumerate().fold(Shape::new(), |shape, (at, full)| {
            let (column, row) = ((before + at) / WEEK, (before + at) % WEEK);
            // On whole pixels, or the patterns would differ.
            let whole = |it: f32| (it * scale).round() / scale;
            let (x, y) = (whole(column as f32 * pitch[0]), whole(row as f32 * pitch[1]));
            let size = [whole(pitch[0] - 2.0), whole(pitch[1] - 2.0)];
            let shape = shape.rounded_rect([x, y, size[0], size[1]], 0.0, empty);
            match full {
                Some(full) => speckled(shape, [x, y, size[0], size[1]], *full, ink, scale),
                None => shape,
            }
        })
    });
    let end = quiet(total.clone(), look);
    let label = format!("{}: {total}", texts.activity);
    let last = glance.first + glance.days.len() as i64 - 1;
    card("activity".into(), label, look)
        .child(head(sign(&icons::CALENDAR, look), texts.activity.to_owned(), end, look))
        .child(drawn.key("drawn").w_full().h(DRAWN + LABELS + 10.0).a11y_hidden())
        .child(ends(glance.first, last, look))
}

/// The first and the last day of what stands above.
fn ends(first: i64, last: i64, look: &Look) -> El {
    let name = |day: i64| {
        let said = super::figures::named_days([day, day], look.texts);
        text(said).font(font::LEAST).color(look.theme.t.muted_foreground)
    };
    row().key("ends").w_full().justify_between().a11y_hidden().child(name(first)).child(name(last))
}

/// What each agent used on the last days.
fn agents(glance: &Glance, look: &Look) -> El {
    let (t, texts) = (&look.theme.t, look.texts);
    let peak = glance.agents.iter().flat_map(|it| &it.1).copied().max().unwrap_or(1).max(1) as f32;
    let mut areas: Vec<(u64, Area)> = Vec::new();
    let mut names = Vec::new();
    let mut said = vec![texts.usage.to_owned()];
    for (provider, days) in &glance.agents {
        let (color, sum) = (provider_color(provider, look), days.iter().sum::<u64>());
        let along = |at: usize| at as f32 / (days.len().max(2) - 1) as f32;
        let points = days.iter().enumerate().map(|(at, it)| [along(at), *it as f32 / peak * 0.96]);
        areas.push((sum, Area { color, points: points.collect(), open: false }));
        let name = format!("{} {}", provider_name(provider, look), count(sum, texts));
        said.push(name.clone());
        let dot = el().size(6.0, 6.0).fill(color);
        let name = quiet(name, look).font(font::even(font::LEAST));
        names.push(row().key(format!("of-{provider}")).gap(5.0).center_y().child(dot).child(name));
    }
    // The one with the most stands at the back.
    areas.sort_by_key(|it| std::cmp::Reverse(it.0));
    let areas = areas.into_iter().map(|it| it.1).collect();
    let cost = texts.cost_of_month.replacen("{}", &money(glance.cost, texts), 1);
    let end = if glance.cost > 0.0 { quiet(cost.clone(), look) } else { el() };
    let ground = el().w_full().h(1.0).fill(t.border);
    let last = glance.first + glance.days.len() as i64 - 1;
    said.extend((glance.cost > 0.0).then_some(cost));
    card("by-agent".into(), said.join(", "), look)
        .child(head(sign(&icons::USAGE, look), texts.usage.to_owned(), end, look))
        .child(col().key("drawn").w_full().child(dithered(areas).w_full().h(DRAWN)).child(ground))
        .child(ends(last + 1 - DAYS as i64, last, look))
        .child(row().key("names").w_full().flex_wrap().gaps(2.0, 12.0).a11y_hidden().children(names))
}
