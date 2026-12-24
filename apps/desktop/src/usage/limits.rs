//! What is left of each subscription, and whether it lasts until it starts over.

use crucible_kit::{Look, Texts};
use crucible_proto::{Limit, ResetCredits, Time};
use crucible_theme::{font, icons, size};
use rune::{Color, El, Shape, TextStyle, canvas_with, col, el, icon, row, text};
use rune_kit::{HoverCard, Placement};

use super::credits;
use super::figures::{span, whole_percent};
use super::overview::{provider_color, provider_name, providers};
use super::reported::{Reported, used};
use super::{DAY, HOUR, MINUTE, NAME, pressable};
use crate::app::App;
use crate::emblem;

const LEFT: TextStyle = font::even(TextStyle::new(24.0, 500.0).lh(30.0));
const LINE: TextStyle = font::even(font::LINE);
const TINY: TextStyle = font::even(font::TINY);
/// When it starts over, behind the bar.
const AGAIN: f32 = 96.0;
/// How far the line of an even use goes beyond the bar.
const BEYOND: f32 = 4.0;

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

/// The window that a model runs into first. One that is for some models alone counts only for those.
pub fn limit_for<'a>(limits: &'a [Limit], model: &str) -> Option<&'a Limit> {
    let model = model.to_lowercase();
    let counts = |it: &&Limit| {
        let window = it.window.as_str();
        let known = ["five_hour_", "seven_day_"].iter().find_map(|it| window.strip_prefix(it));
        let alone = known.or_else(|| window.split_once("_minutes_").map(|it| it.1));
        alone.is_none_or(|it| it.split('_').all(|it| model.contains(it)))
    };
    let known = limits.iter().filter(counts).filter(|it| it.used.is_some() || it.reached);
    known.max_by(|a, b| used(a).total_cmp(&used(b)))
}

/// What is left of a window, or what is `spent` of it, with a colour once it is little.
pub fn remaining(limit: &Limit, spent: bool, now: Time, look: &Look) -> (String, Option<Color>) {
    let left = left(limit, now);
    (whole_percent(shown(left, spent), look.texts), tone(left, look).map(|it| it.0))
}

pub fn is_weekly(limit: &Limit) -> bool {
    length(limit) == Some(7 * DAY)
}

/// Whether it is used up faster than its time goes by.
pub fn is_ahead(limit: &Limit, now: Time) -> bool {
    elapsed(limit, now).is_some_and(|it| Pace::of(1.0 - left(limit, now) / 100.0, it) == Pace::Ahead)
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
}

/// One window of the subscriptions to one kind of agent, with every account that has it.
struct Pool<'a> {
    name: String,
    members: Vec<(&'a Reported<'a>, &'a Limit)>,
}

impl Pool<'_> {
    /// What all accounts have left together, in percent.
    fn left(&self, now: Time) -> f64 {
        let all = self.members.iter().map(|it| left(it.1, now)).sum::<f64>();
        (all / self.members.len() as f64).round()
    }

    /// Whether it is for some models alone, and so stops no others.
    fn is_for_some(&self) -> bool {
        self.name.contains(" · ")
    }

    /// How long until the first account starts over.
    fn again(&self, now: Time) -> Option<Time> {
        self.members.iter().filter_map(|it| it.1.resets).filter(|it| *it > now).min().map(|it| it - now)
    }

    /// With several accounts the first one to start over gives some of the whole back.
    fn refill(&self, now: Time, texts: &Texts) -> Option<String> {
        let spent =
            self.members.iter().filter(|it| it.1.resets.is_some_and(|it| it > now) && used(it.1) > 0.0);
        let (_, next) = spent.min_by_key(|it| it.1.resets).filter(|_| self.members.len() > 1)?;
        let back = whole_percent((100.0 - left(next, now)) / self.members.len() as f64, texts);
        let words = texts.limit_refill.replacen("{}", &back, 1);
        Some(words.replacen("{}", &span(next.resets? - now, texts), 1))
    }
}

/// The window that runs out first. Of two alike the longer one, which is what holds the other back.
fn tightest(pools: &[Pool], now: Time) -> Option<usize> {
    let some = pools.iter().all(Pool::is_for_some);
    let mut best: Option<(usize, f64)> = None;
    for (at, pool) in pools.iter().enumerate().filter(|it| some || !it.1.is_for_some()) {
        let left = pool.left(now);
        if best.is_none_or(|it| left <= it.1) {
            best = Some((at, left));
        }
    }
    best.map(|it| it.0)
}

/// What little is left stands out.
fn tone(left: f64, look: &Look) -> Option<(Color, Color)> {
    let t = &look.theme.t;
    match left {
        it if it <= 10.0 => Some((t.destructive_foreground, t.destructive)),
        it if it <= 20.0 => Some((t.warning_foreground, t.warning)),
        _ => None,
    }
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

/// A line for each agent with the window that runs out first. It opens the others.
pub fn section(app: &App, look: &Look, layer: &mut Vec<El>) -> El {
    let (t, texts) = (&look.theme.t, look.texts);
    let now = (app.clock)();
    let reported = app.reported();
    let shown = |it: &&Reported| !app.spending.shown.hidden.contains(it.provider);
    let mut lines: Vec<El> = Vec::new();
    for provider in providers(app) {
        let accounts: Vec<_> = reported.iter().filter(shown).filter(|it| it.provider == provider).collect();
        let pools = pools(&accounts, texts);
        let Some(first) = tightest(&pools, now) else { continue };
        let several = accounts.len() > 1;
        let credits = accounts.iter().enumerate().filter_map(|(at, it)| {
            Some(credits::line(app, it, several, now, look)?.key(format!("credits-{at}")).pb(8.0))
        });
        let open = app.spending.windows.as_deref() == Some(provider);
        let others = open.then(|| others(&pools, first, provider, (now, app.settings.shows_used), look));
        lines.push(
            col()
                .key(format!("limits-{provider}"))
                .w_full()
                .child(meter(app, &pools[first], provider, open, now, look, layer))
                .children(others)
                .children(credits.collect::<Vec<_>>()),
        );
    }
    credits::dialog(app, look, layer);
    lines.extend(super::quotas::lines(app, look));
    lines.extend(super::quotas::notes(app, look));
    let empty = lines.is_empty().then(|| {
        text(texts.limits_unknown).key("note").font(font::LINE).color(t.muted_foreground).wrap().w_full()
    });
    col().key("limits").w_full().children(lines).children(empty)
}

fn meter(
    app: &App,
    pool: &Pool,
    provider: &str,
    open: bool,
    now: Time,
    look: &Look,
    layer: &mut Vec<El>,
) -> El {
    let (t, texts) = (&look.theme.t, look.texts);
    let taken = app.settings.shows_used;
    let whole = pool.left(now);
    let percent = whole_percent(shown(whole, taken), texts);
    let words = if taken { texts.limits_used } else { texts.limits_left };
    let name = provider_name(provider, look);
    let label = format!("{name}, {}: {percent} {words}", pool.name);
    let of = provider.to_owned();
    let about = pressable(col().key("about"), look)
        .role("button")
        .label(label)
        .expanded(open)
        .px(6.0)
        .py(4.0)
        .ml(-6.0)
        .child(
            row()
                .key("name")
                .gap(6.0)
                .center_y()
                .child(row().size(16.0, 16.0).center().child(emblem::agent(provider, look, 14.0)))
                .child(text(name).font(font::LINE).color(t.muted_foreground)),
        )
        .child(
            row()
                .key("left")
                .items_end()
                .gap(5.0)
                .child(
                    text(percent)
                        .key("percent")
                        .font(LEFT)
                        .color(tone(whole, look).map_or(t.foreground, |it| it.0)),
                )
                .child(text(words).font(font::LINE).color(t.muted_foreground).pb(3.0)),
        )
        .on_press(move |app: &mut App| {
            let open = app.spending.windows.as_deref() == Some(&*of);
            app.spending.windows = (!open).then(|| of.clone());
        });
    let many = pool.members.len() > 1;
    let bars = pool.members.iter().enumerate().map(|(at, (account, limit))| {
        let name = many.then_some(account.name);
        let color = account.color.unwrap_or(provider_color(provider, look));
        let bar = bar(limit, (name, credits::left(account)), color, (now, taken), 30.0, look);
        let key = format!("{provider}-{at}");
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
            .gutter(8.0)
            .width(322.0)
            .open(open);
        let card = if open { card.child(details(account, limit, (now, taken), look)) } else { card };
        col().key(format!("bar-{at}")).w(0.0).grow(1.0).child(card.build(&look.theme.kit, layer))
    });
    let bars = row().key("bars").w(0.0).grow(1.0).gap(3.0).children(bars.collect::<Vec<_>>());
    let again = pool.again(now).map(|it| {
        row()
            .key("resets")
            .gap(4.0)
            .center_y()
            .label(texts.limit_resets_in.replacen("{}", &span(it, texts), 1))
            .child(icon(&icons::ROTATE_CCW, 12.0).color(t.muted_foreground))
            .child(text(span(it, texts)).font(LINE).color(t.foreground))
    });
    let window = text(pool.name.clone()).key("window").font(font::TINY).color(t.muted_foreground);
    let end = col().key("end").w(AGAIN).items_end().children(again).child(window);
    let row = row().key("meter").w_full().min_h(56.0).py(3.0).gap(16.0).center_y();
    row.child(col().key("who").w(NAME).items_start().child(about)).child(bars).child(end)
}

/// The windows of an agent that do not run out first, and when some of the first comes back.
fn others(pools: &[Pool], first: usize, provider: &str, (now, taken): (Time, bool), look: &Look) -> El {
    let (t, texts) = (&look.theme.t, look.texts);
    let lines = pools.iter().enumerate().filter(|it| it.0 != first).map(|(at, pool)| {
        let whole = pool.left(now);
        let said = if taken { texts.limit_used } else { texts.limit_left };
        let said = said.replacen("{}", &whole_percent(shown(whole, taken), texts), 1);
        let again = pool.again(now).map(|it| text(span(it, texts)).font(TINY).color(t.muted_foreground));
        let name = text(pool.name.clone()).font(font::LINE).color(t.foreground).truncate().shrink();
        let bars = pool.members.iter().enumerate().map(|(at, (account, limit))| {
            let color = account.color.unwrap_or(provider_color(provider, look));
            let name = (pool.members.len() > 1).then_some(account.name);
            bar(limit, (name, None), color, (now, taken), 10.0, look)
                .key(format!("bar-{at}"))
                .w(0.0)
                .grow(1.0)
        });
        row()
            .key(format!("window-{at}"))
            .w_full()
            .min_h(28.0)
            .gap(16.0)
            .center_y()
            .child(row().w(NAME).gap(8.0).justify_between().items_end().child(name).children(again))
            .child(row().key("bars").w(0.0).grow(1.0).gap(3.0).children(bars.collect::<Vec<_>>()))
            .child(
                row()
                    .w(AGAIN)
                    .justify_end()
                    .child(text(said).font(LINE).color(tone(whole, look).map_or(t.foreground, |it| it.0))),
            )
    });
    let lines: Vec<_> = lines.collect();
    let quiet = |key: &str, words: String| {
        row()
            .key(key.to_owned())
            .min_h(28.0)
            .center_y()
            .child(text(words).font(LINE).color(t.muted_foreground))
    };
    let refill = pools[first].refill(now, texts).map(|it| quiet("refill", it));
    let none =
        (lines.is_empty() && refill.is_none()).then(|| quiet("none", texts.no_other_windows.to_owned()));
    col().key("others").w_full().pt(2.0).pb(12.0).children(lines).children(refill).children(none)
}

/// A bar as full as what is left, or what is `used`, with a line where it would be if it were used evenly. A high one
/// names its account, if there are several.
fn bar(
    limit: &Limit,
    (name, credits): (Option<&str>, Option<ResetCredits>),
    color: Color,
    (now, used): (Time, bool),
    high: f32,
    look: &Look,
) -> El {
    let (t, texts) = (&look.theme.t, look.texts);
    let left = left(limit, now);
    let part = shown(left, used) as f32 / 100.0;
    // In whole percent, as it is said.
    let time_left = elapsed(limit, now).map(|it| (100.0 - it as f32 * 100.0).round() / 100.0);
    let even = time_left.map(|it| if used { 1.0 - it } else { it });
    let (ground, tick) = (t.foreground.alpha(0.07), t.foreground.alpha(0.55));
    let fill = tone(left, look).map_or(color.alpha(color.a * 0.35), |it| it.1.alpha(0.45));
    let drawn = canvas_with(move |[wide, high], _| {
        let shape = Shape::new().rect([0.0, 0.0, wide, high], ground);
        if part > 0.0 { shape.rect([0.0, 0.0, part * wide, high], fill) } else { shape }
    });
    let mark = even.map(|it| {
        let line = canvas_with(move |[wide, high], _| {
            let at = (it * wide).clamp(1.0, (wide - 1.0).max(1.0));
            Shape::new().rounded_rect([at - 1.0, 0.0, 2.0, high], 1.0, tick)
        });
        line.key("even").absolute(0.0, -BEYOND).w_full().h(high + 2.0 * BEYOND).a11y_hidden()
    });
    let again = limit.resets.filter(|it| *it > now).map(|it| span(it - now, texts));
    let percent = whole_percent(shown(left, used), texts);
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
    let tall = high >= 30.0;
    let words = name.filter(|_| tall).map(|name| {
        let small = |words: String| text(words).font(font::even(font::SMALL)).color(t.foreground);
        row()
            .key("words")
            .absolute(0.0, 0.0)
            .w_full()
            .h_full()
            .px(8.0)
            .gap(6.0)
            .center_y()
            .child(small(name.to_owned()).truncate().shrink())
            .child(small(percent))
    });
    let round = if tall { 8.0 } else { high / 2.0 };
    let parts = row().key("parts").absolute(0.0, 0.0).w_full().h_full().clip_rounded(round);
    let it = el().h(high).role("img").label(label).radius(round);
    // The small ones say nothing under the pointer, so the keyboard passes them.
    let it = if tall { it.focusable(true).focus_ring(2.0, 2.0, look.focus) } else { it };
    it.child(parts.child(drawn.w_full().h_full()).a11y_hidden()).children(mark).children(words)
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

    fn limit(window: &str, used: Option<f64>, resets: Option<Time>) -> Limit {
        Limit { window: window.into(), lasts: None, used, resets, warned: false, reached: false }
    }

    #[test]
    fn a_model_runs_into_the_limits_that_are_for_it() {
        let used = |window, used| limit(window, Some(used), None);
        let limits = [used("five_hour", 0.2), used("seven_day", 0.5), used("seven_day_opus", 0.9)];
        let of = |model: &str| limit_for(&limits, model).map(|it| it.window.as_str());
        assert_eq!(of("Claude Opus 5.5"), Some("seven_day_opus"));
        assert_eq!(of("Claude Sonnet 5.5"), Some("seven_day"));
        assert_eq!(limit_for(&[], "Claude Opus 5.5"), None);
    }

    #[test]
    fn how_much_of_a_window_is_over_is_known_and_nothing_is_guessed() {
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
