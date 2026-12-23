//! What is left of each subscription, and whether it lasts until it starts over.

use crucible_kit::{Look, Texts};
use crucible_proto::{Limit, ResetCredits, Time};
use crucible_theme::{font, icons, size};
use rune::{Color, El, LineCap, Path, Shape, TextStyle, canvas_with, col, el, icon, row, text};
use rune_kit::{HoverCard, Placement};

use super::credits;
use super::figures::{span, whole_percent};
use super::overview::{provider_color, provider_name, providers};
use super::reported::{Reported, used};
use super::{DAY, HOUR, MINUTE, NARROW};
use crate::app::App;
use crate::emblem;

const LEFT: TextStyle = TextStyle::new(30.0, 600.0).lh(36.0);
/// The number beside the bar.
const NUMBER: f32 = 176.0;
/// Below this width a bar has no room for words.
const WORDS: f32 = 672.0;
const ROUND: f32 = 6.0;

/// How long a window lasts, as the agent said or its name says.
fn length(limit: &Limit) -> Option<Time> {
    limit.lasts.or(if limit.window.starts_with("five_hour") {
        Some(5 * HOUR)
    } else if limit.window.starts_with("seven_day") {
        Some(7 * DAY)
    } else {
        None
    })
}

/// A window as the page names it: by how long it lasts, then what it is for alone, such as "Weekly · Opus".
pub fn named(limit: &Limit, texts: &Texts) -> String {
    let window = limit.window.as_str();
    let (base, rest) = if let Some(rest) = window.strip_prefix("five_hour") {
        (texts.limit_five_hours.to_owned(), rest)
    } else if let Some(rest) = window.strip_prefix("seven_day") {
        (texts.limit_week.to_owned(), rest)
    } else {
        let rest = window.split_once("_minutes").map_or("", |it| it.1);
        let base = match limit.lasts.map(|it| it / HOUR) {
            Some(168) => texts.limit_week.to_owned(),
            Some(5) => texts.limit_five_hours.to_owned(),
            Some(hours) if hours > 0 && hours % 24 == 0 => (texts.limit_days)(hours as usize / 24),
            Some(hours) if hours > 0 => (texts.limit_hours)(hours as usize),
            _ => return window.to_owned(),
        };
        (base, rest)
    };
    let mut letters = rest.trim_start_matches('_').chars();
    match letters.next() {
        Some(first) => format!("{base} · {}", first.to_uppercase().chain(letters).collect::<String>()),
        None => base,
    }
}

/// Which part of a window is over.
pub fn elapsed(limit: &Limit, now: Time) -> Option<f64> {
    let (resets, length) = (limit.resets.filter(|it| *it > now)?, length(limit)?);
    Some((1.0 - (resets - now) as f64 / length as f64).clamp(0.0, 1.0))
}

/// How the use of a window goes with the time that is over of it.
pub fn pace(limit: &Limit, now: Time, texts: &Texts) -> Option<&'static str> {
    Some(match Pace::of(1.0 - left(limit, now) / 100.0, elapsed(limit, now)?) {
        Pace::Ahead => texts.ahead_of_pace,
        Pace::On => texts.at_pace,
        Pace::Under => texts.under_pace,
    })
}

pub fn from_now(time: Time, texts: &Texts) -> String {
    let minutes = time.div_ceil(MINUTE).max(1) as usize;
    if minutes < 60 {
        (texts.in_minutes)(minutes)
    } else if minutes < 2880 {
        (texts.in_hours)((minutes + 30) / 60)
    } else {
        (texts.in_days)((minutes + 720) / 1440)
    }
}

/// What is left of a window, in percent. One that has started over since it was reported is whole again.
pub fn left(limit: &Limit, now: Time) -> f64 {
    let over = limit.resets.is_some_and(|it| it <= now);
    if over { 100.0 } else { (100.0 - used(limit) * 100.0).round().clamp(0.0, 100.0) }
}

/// How full a bar is that shows what is left, or what is `used`.
pub fn shown(left: f64, used: bool) -> f64 {
    if used { 100.0 - left } else { left }
}

/// How the use compares with the time that is over.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Pace {
    Under,
    On,
    Ahead,
}

impl Pace {
    fn of(used: f64, elapsed: f64) -> Self {
        match (used - elapsed) * 100.0 {
            gap if gap > 5.0 => Self::Ahead,
            gap if gap < -5.0 => Self::Under,
            _ => Self::On,
        }
    }

    fn sign(self, look: &Look) -> El {
        let texts = look.texts;
        let (glyph, said) = match self {
            Self::Under => (&icons::TRENDING_DOWN, texts.pace_under),
            Self::On => (&icons::GAUGE, texts.pace_on),
            Self::Ahead => (&icons::TRENDING_UP, texts.pace_ahead),
        };
        let sign = icon(glyph, 14.0).color(look.theme.t.muted_foreground);
        row().key("pace").role("img").label(said).help(said).child(sign)
    }
}

/// One window of the subscriptions to one kind of agent, with every account that has it.
struct Pool<'a> {
    name: String,
    members: Vec<(&'a Reported<'a>, &'a Limit)>,
}

/// The windows of accounts, those that start over soonest first.
fn pools<'a>(accounts: &'a [&'a Reported<'a>], texts: &Texts) -> Vec<Pool<'a>> {
    let mut pools: Vec<(Time, Pool)> = Vec::new();
    for account in accounts {
        for limit in &account.limits {
            let name = named(limit, texts);
            match pools.iter_mut().find(|it| it.1.name == name) {
                Some(it) => it.1.members.push((account, limit)),
                None => {
                    let members = vec![(*account, limit)];
                    pools.push((length(limit).unwrap_or(Time::MAX), Pool { name, members }));
                }
            }
        }
    }
    pools.sort_by_key(|it| it.0);
    pools.into_iter().map(|it| it.1).collect()
}

pub fn section(app: &App, look: &Look, room: f32, layer: &mut Vec<El>) -> El {
    let (t, texts) = (&look.theme.t, look.texts);
    let now = (app.clock)();
    let reported = app.reported();
    let shown = |it: &&Reported| !app.spending.shown.hidden.contains(it.provider);
    let sections = providers(app).into_iter().filter_map(|provider| {
        let accounts: Vec<_> = reported.iter().filter(shown).filter(|it| it.provider == provider).collect();
        let pools = pools(&accounts, texts);
        if pools.is_empty() {
            return None;
        }
        let name = row()
            .key("name")
            .h(20.0)
            .gap(8.0)
            .center_y()
            .child(row().size(20.0, 20.0).center().child(emblem::agent(provider, look, size::ICON)))
            .child(text(provider_name(provider, look)).font(font::UI_MEDIUM).color(t.foreground));
        let cards: Vec<_> = pools
            .iter()
            .enumerate()
            .map(|(at, it)| {
                let key = format!("{provider}-{at}");
                card(app, it, &key, provider_color(provider, look), now, look, room, layer).key(key)
            })
            .collect();
        let several = accounts.len() > 1;
        let credits = accounts.iter().enumerate().filter_map(|(at, it)| {
            Some(credits::line(app, it, several, now, look)?.key(format!("credits-{at}")))
        });
        let credits: Vec<_> = credits.collect();
        let all = col().key(format!("limits-{provider}")).w_full().gap(12.0);
        Some(all.child(name).children(cards).children(credits))
    });
    let mut sections: Vec<_> = sections.collect();
    credits::dialog(app, look, layer);
    sections.extend(super::quotas::cards(app, look));
    sections.extend(super::quotas::notes(app, look));
    let empty = sections.is_empty().then(|| {
        text(texts.limits_unknown).key("note").font(font::UI).color(t.muted_foreground).wrap().w_full()
    });
    col().key("limits").w_full().gap(32.0).children(sections).children(empty)
}

#[expect(clippy::too_many_arguments, reason = "each of them is something else")]
fn card(
    app: &App,
    pool: &Pool,
    key: &str,
    color: Color,
    now: Time,
    look: &Look,
    room: f32,
    layer: &mut Vec<El>,
) -> El {
    let (t, texts) = (&look.theme.t, look.texts);
    let (many, taken) = (pool.members.len() as f64, app.settings.shows_used);
    let whole = (pool.members.iter().map(|it| left(it.1, now)).sum::<f64>() / many).round();
    let timed: Vec<_> = pool
        .members
        .iter()
        .filter_map(|it| Some((1.0 - left(it.1, now) / 100.0, elapsed(it.1, now)?)))
        .collect();
    let pace = (!timed.is_empty()).then(|| {
        let mean = |of: fn(&(f64, f64)) -> f64| timed.iter().map(of).sum::<f64>() / timed.len() as f64;
        Pace::of(mean(|it| it.0), mean(|it| it.1))
    });
    // With several accounts the first one to start over gives some of the whole back.
    let next = pool.members.iter().filter(|it| it.1.resets.is_some_and(|it| it > now) && used(it.1) > 0.0);
    let next = next.min_by_key(|it| it.1.resets).filter(|_| pool.members.len() > 1).map(|it| {
        let back = whole_percent((100.0 - left(it.1, now)) / many, texts);
        let words = texts.limit_refill.replacen("{}", &back, 1);
        let words = words.replacen("{}", &span(it.1.resets.unwrap_or(now) - now, texts), 1);
        text(words).key("next").font(font::even(font::SMALL)).color(t.muted_foreground)
    });
    let number = row()
        .key("left")
        .items_end()
        .gap(8.0)
        .child(
            text(whole_percent(shown(whole, taken), texts))
                .key("percent")
                .font(font::even(LEFT))
                .color(t.foreground),
        )
        .child(
            row()
                .pb(2.0)
                .gap(8.0)
                .center_y()
                .child(
                    text(if taken { texts.limits_used } else { texts.limits_left })
                        .font(font::UI)
                        .color(t.muted_foreground),
                )
                .children(pace.map(|it| it.sign(look))),
        );
    let about = col()
        .key("about")
        .gap(4.0)
        .child(text(pool.name.clone()).key("window").font(font::UI_MEDIUM).color(t.foreground))
        .child(number)
        .children(next);
    let narrow = room < NARROW;
    let inside = room - 34.0;
    let wide = if narrow { inside } else { inside - NUMBER - 24.0 };
    let roomy = wide >= WORDS;
    let bars = pool.members.iter().enumerate().map(|(at, (account, limit))| {
        let name = (many > 1.0).then_some(account.name);
        let high = if roomy { 32.0 } else { 20.0 };
        let color = account.color.unwrap_or(color);
        let bar = bar(limit, (name, credits::left(account)), color, (now, taken), high, roomy, look);
        let key = format!("{key}-{at}");
        let open = app.spending.limit.as_deref() == Some(&key);
        let hovered = key.clone();
        let bar = bar.w_full().on_hover_change(move |app: &mut App, inside, _| {
            if inside {
                app.spending.limit = Some(hovered.clone());
            } else if app.spending.limit.as_deref() == Some(&hovered) {
                app.spending.limit = None;
            }
        });
        let card = HoverCard::new(format!("limit-{key}"))
            .trigger(bar)
            .placement(Placement::Top)
            .gutter(6.0)
            .width(322.0)
            .open(open);
        let card = if open { card.child(details(account, limit, (now, taken), look)) } else { card };
        col().key(format!("bar-{at}")).w(0.0).grow(1.0).child(card.build(&look.theme.kit, layer))
    });
    let bars = row().key("bars").gap(4.0).children(bars.collect::<Vec<_>>());
    // A border takes room of its own in the reference.
    let it = if narrow { col().gap(12.0) } else { row().gap(24.0).center_y() };
    it.w_full()
        .padding(17.0)
        .radius(size::CONTROL_RADIUS)
        .border(1.0, t.border.alpha(t.border.a * 0.6))
        .child(if narrow { about } else { about.w(NUMBER) })
        .child(if narrow { bars.w_full() } else { bars.w(0.0).grow(1.0) })
}

/// A bar as full as what is left, or what is `used`, with a line where it would be if it were used evenly.
fn bar(
    limit: &Limit,
    (name, credits): (Option<&str>, Option<ResetCredits>),
    color: Color,
    (now, used): (Time, bool),
    high: f32,
    roomy: bool,
    look: &Look,
) -> El {
    let (t, texts) = (&look.theme.t, look.texts);
    let part = shown(left(limit, now), used) as f32 / 100.0;
    // In whole percent, as it is said.
    let time_left = elapsed(limit, now).map(|it| (100.0 - it as f32 * 100.0).round() / 100.0);
    let even = time_left.map(|it| if used { 1.0 - it } else { it });
    let resets = limit.resets.filter(|it| *it > now);
    // Not even once it starts over does a bar without an end get fuller.
    let stripes = resets.is_some();
    let (ground, tick) = (t.muted, t.foreground);
    let drawn = canvas_with(move |[wide, high], _| {
        // The line stands in a gap of its own.
        let at = even.map(|it| (it * wide).clamp(3.0, wide - 3.0));
        let pieces = match at {
            Some(at) => vec![(0.0, at - 3.0), (at + 3.0, wide)],
            None => vec![(0.0, wide)],
        };
        let mut shape = Shape::new();
        let full = part * wide;
        for (from, to) in pieces {
            shape = shape.rect([from, 0.0, to - from, high], ground);
            if stripes {
                // They are where it will be fuller, or emptier.
                let again = if used { (from, to.min(full)) } else { (from.max(full), to) };
                shape = striped(shape, again, high, color.alpha(color.a * 0.2));
            }
            let fill = color.alpha(color.a * 0.35);
            if full > to {
                shape = shape.rect([from, 0.0, to - from, high], fill);
            } else if full > from {
                shape = shape.fill_path(&round_ended(from, full, high), fill);
            }
        }
        shape
    });
    let mark = even.map(|it| {
        let line = canvas_with(move |[wide, high], _| {
            let at = (it * wide).clamp(3.0, wide - 3.0);
            Shape::new().rounded_rect([at - 1.0, 2.0, 2.0, high - 4.0], 1.0, tick)
        });
        line.key("even").absolute(0.0, 0.0).w_full().h_full().a11y_hidden()
    });
    let again = resets.map(|it| span(it - now, texts));
    let percent = whole_percent(shown(left(limit, now), used), texts);
    let said = if used { texts.limit_used } else { texts.limit_left };
    let said = said.replacen("{}", &percent, 1);
    let label = [
        Some(match name {
            Some(name) => format!("{name}: {said}"),
            None => said,
        }),
        again.as_ref().map(|it| texts.limit_resets_in.replacen("{}", it, 1)),
        time_left
            .map(|it| texts.limit_time_left.replacen("{}", &whole_percent(f64::from(it) * 100.0, texts), 1)),
        credits.map(|it| (texts.reset_credits)(it.left as usize)),
    ];
    let label = label.into_iter().flatten().collect::<Vec<_>>().join(", ");
    let words = roomy.then(|| {
        let strong =
            |words: &str| text(words.to_owned()).font(font::even(font::SMALL_MEDIUM)).color(t.foreground);
        let small = |words: String| text(words).font(font::even(font::TINY)).color(t.foreground);
        let ticket = credits.map(|it| {
            row()
                .key("credits")
                .gap(2.0)
                .center_y()
                .child(icon(&icons::TICKET, 12.0).color(t.foreground))
                .child(small(it.left.to_string()))
        });
        let between = again.is_some() && ticket.is_some();
        let pill = (again.is_some() || ticket.is_some()).then(|| {
            row()
                .key("again")
                .px(6.0)
                .py(2.0)
                .gap(6.0)
                .center_y()
                .radius(size::SMALL_RADIUS)
                .fill(t.background.alpha(0.85))
                .children(again.map(|it| small(format!("↻ {it}"))))
                .children(between.then(|| small("·".to_owned()).color(t.muted_foreground)))
                .children(ticket)
        });
        row()
            .key("words")
            .absolute(0.0, 0.0)
            .w_full()
            .h_full()
            .px(8.0)
            .gap(6.0)
            .center_y()
            .children(name.map(|it| strong(it).truncate().shrink()))
            .children(name.map(|_| strong(&percent)))
            .child(rune::spacer())
            .children(pill)
    });
    el().h(high)
        .role("img")
        .label(label)
        .focusable(true)
        .focus_ring(2.0, 2.0, look.focus)
        .radius(ROUND)
        .child(
            row()
                .key("parts")
                .absolute(0.0, 0.0)
                .w_full()
                .h_full()
                .clip_rounded(ROUND)
                .child(drawn.w_full().h_full())
                .a11y_hidden(),
        )
        .children(mark)
        .children(words)
}

/// An area with round corners at its right end.
fn round_ended(from: f32, to: f32, high: f32) -> Path {
    let radius = ROUND.min(to - from);
    // How far the handles of a curve are from its ends to look like a quarter of a circle.
    let near = radius * 0.448;
    Path::new()
        .move_to([from, 0.0])
        .line_to([to - radius, 0.0])
        .cubic_to([to - near, 0.0], [to, near], [to, radius])
        .line_to([to, high - radius])
        .cubic_to([to, high - near], [to - near, high], [to - radius, high])
        .line_to([from, high])
        .close()
}

/// Thin lines from the lower left to the upper right, seven points apart.
fn striped(shape: Shape, (from, to): (f32, f32), high: f32, color: Color) -> Shape {
    const APART: f32 = 7.0;
    if to <= from {
        return shape;
    }
    let mut path = Path::new();
    let mut at = (from / APART).floor() * APART - high - 1.0;
    while at < to {
        // Each is cut where the piece ends.
        let (start, end) = (at.max(from), (at + high).min(to));
        if end > start {
            path = path.move_to([start, high - (start - at)]).line_to([end, high - (end - at)]);
        }
        at += APART;
    }
    shape.stroke_path(&path, 0.7, LineCap::Butt, color)
}

/// What a bar says while the pointer rests on it.
fn details(account: &Reported, limit: &Limit, (now, used): (Time, bool), look: &Look) -> El {
    let (t, texts) = (&look.theme.t, look.texts);
    let line = |key: &str, name: &str, said: String| {
        let name = text(name.to_owned()).font(font::SMALL).color(t.muted_foreground).w(72.0);
        let said = text(said).font(font::even(font::SMALL)).color(t.foreground).wrap().w(0.0).grow(1.0);
        row().key(key.to_owned()).w_full().gap(12.0).items_start().child(name).child(said)
    };
    let edge = || t.border.alpha(t.border.a * 0.6);
    let part = |key: &str, lines: Vec<El>| {
        let it = col().key(key.to_owned()).w_full().gap(4.0).pt(11.0);
        it.border_sides([1.0, 0.0, 0.0, 0.0], edge()).children(lines)
    };
    let name = row()
        .key("name")
        .w_full()
        .gap(8.0)
        .center_y()
        .child(row().size(20.0, 20.0).center().child(emblem::agent(account.provider, look, size::ICON)))
        .child(text(account.name.to_owned()).font(font::UI_MEDIUM).color(t.foreground).truncate().shrink());
    let place = line("place", texts.signed_in, account.home.unwrap_or(texts.this_machine).to_owned());
    let mut lines = vec![line(
        "left",
        if used { texts.limits_used_title } else { texts.limits_left_title },
        whole_percent(shown(left(limit, now), used), texts),
    )];
    lines.extend(limit.resets.map(|it| {
        let when = if it > now {
            let when = crucible_kit::clock(texts, it, now);
            format!("{when} · {}", texts.in_time.replacen("{}", &span(it - now, texts), 1))
        } else {
            texts.limit_old.to_owned()
        };
        line("again", texts.limit_resets, when)
    }));
    lines.extend(elapsed(limit, now).map(|it| {
        let even = whole_percent(shown((1.0 - it) * 100.0, used), texts);
        let said = if used { texts.used_by_now } else { texts.left_by_now };
        line("even", texts.even_pace, said.replacen("{}", &even, 1))
    }));
    let parts = col().w_full().padding(16.0).gap(10.0).child(name);
    parts.child(part("who", vec![place])).child(part("window", lines))
}

#[cfg(test)]
mod tests {
    use crucible_kit::{ENGLISH, GERMAN};

    use super::*;

    #[test]
    fn how_much_of_a_window_is_over_is_known_and_nothing_is_guessed() {
        let limit = |window: &str, used: Option<f64>, resets: Option<Time>| Limit {
            window: window.into(),
            lasts: None,
            used,
            resets,
            warned: false,
            reached: false,
        };
        let now = 100 * HOUR;
        // The part that is over follows from how long the window lasts and when it starts over.
        assert_eq!(elapsed(&limit("five_hour", None, Some(now + 5 * HOUR / 2)), now), Some(0.5));
        // Without a known length or the time it starts over, nothing is made up.
        assert_eq!(elapsed(&limit("five_hour", None, None), now), None);
        assert_eq!(elapsed(&limit("monthly", None, Some(now + HOUR)), now), None);

        // Codex says how long a window lasts, whatever it is called.
        let day = Limit { lasts: Some(DAY), ..limit("1440_minutes", Some(0.9), Some(now + 12 * HOUR)) };
        assert_eq!(elapsed(&day, now), Some(0.5));
        // Once it has started over it is whole again.
        assert_eq!((left(&day, now), left(&day, now + DAY)), (10.0, 100.0));

        assert_eq!(named(&limit("seven_day_opus", None, None), &GERMAN), "Woche · Opus");
        assert_eq!(named(&limit("five_hour", None, None), &ENGLISH), "Session");
        assert_eq!(named(&day, &GERMAN), "1 Tag");
        let model = Limit { lasts: Some(3 * HOUR), ..limit("180_minutes_gpt-6", None, None) };
        assert_eq!(named(&model, &ENGLISH), "3 hours · Gpt-6");
        assert_eq!(named(&limit("monthly", None, None), &ENGLISH), "monthly");

        assert_eq!(from_now(30_000, &GERMAN), "in 1 Minute");
        assert_eq!(from_now(45 * MINUTE, &ENGLISH), "in 45 minutes");
        assert_eq!(from_now(150 * MINUTE, &ENGLISH), "in 3 hours");
        assert_eq!(from_now(3 * DAY, &GERMAN), "in 3 Tagen");
    }

    #[test]
    fn the_use_is_held_against_the_time_that_is_over() {
        assert_eq!(Pace::of(0.24, 0.4), Pace::Under);
        assert_eq!(Pace::of(0.44, 0.4), Pace::On);
        assert_eq!(Pace::of(0.46, 0.4), Pace::Ahead);
        let limit = |used, resets| Limit {
            window: "five_hour".into(),
            lasts: None,
            used: Some(used),
            resets,
            warned: false,
            reached: false,
        };
        let now = 10 * DAY;
        let half = Some(now + 150 * MINUTE);
        assert_eq!(pace(&limit(0.9, half), now, &ENGLISH), Some("Ahead of pace"));
        assert_eq!(pace(&limit(0.1, half), now, &ENGLISH), Some("Under pace"));
        assert_eq!(pace(&limit(0.5, None), now, &ENGLISH), None);
    }
}
