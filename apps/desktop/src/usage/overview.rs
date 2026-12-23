//! What was used in all: the sum, each agent's part of it, and what kinds of tokens it was.

use crucible_kit::{Button, Kind, Look, Size, Texts};
use crucible_theme::{font, icons, size};
use rune::{Color, El, TextStyle, col, el, row, spacer, text};

use super::figures::{Slots, count, grouped, money, share};
use super::sums::{Sum, Used, caused, sessions};
use super::{Measure, NARROW, chart};
use crate::app::App;
use crate::emblem;

const TOTAL: TextStyle = TextStyle::new(36.0, 600.0).lh(40.0);
/// The agents beside the chart.
const AGENTS: f32 = 288.0;
const GAP: f32 = 24.0;

/// The agents in the order the page names them, with what it calls each.
const PROVIDERS: [(&str, &str); 10] = [
    ("codex", "Codex"),
    ("claude", "Claude Code"),
    ("grok", "Grok Build"),
    ("cursor", "Cursor"),
    ("opencode", "OpenCode"),
    ("antigravity", "Antigravity"),
    ("pi", "Pi"),
    ("muse", "Muse Code"),
    ("fx", "fx"),
    ("kiro", "Kiro"),
];

/// The kinds of agents there are on any computer, in their order.
pub fn providers(app: &App) -> Vec<&str> {
    let mut found: Vec<&str> = Vec::new();
    for it in app.places().flat_map(|it| it.accounts) {
        if !found.contains(&it.provider.as_str()) {
            found.push(&it.provider);
        }
    }
    found.sort_by_key(|it| rank(it));
    found
}

fn rank(provider: &str) -> usize {
    PROVIDERS.iter().position(|it| it.0 == provider).unwrap_or(PROVIDERS.len())
}

/// What an agent is called, whatever its accounts are.
pub fn known_name(provider: &str) -> Option<&'static str> {
    PROVIDERS.iter().find(|it| it.0 == provider).map(|it| it.1)
}

pub fn provider_name(provider: &str, look: &Look) -> String {
    match known_name(provider) {
        Some(it) => it.to_owned(),
        None if provider.is_empty() => look.texts.deleted_threads.to_owned(),
        None => provider.to_owned(),
    }
}

/// What an agent is drawn in.
pub fn provider_color(provider: &str, look: &Look) -> Color {
    let t = &look.theme.t;
    match provider {
        "codex" => t.foreground,
        "claude" => Color::srgb(0xd97757),
        "grok" => ink(look, 72),
        "opencode" => Color::srgb(0x5b9bbd),
        "antigravity" => Color::srgb(0x8c7bd1),
        "pi" => Color::srgb(0x4d9f8a),
        "muse" => Color::srgb(0x0866ff),
        _ => Color::srgb(0x8b8b8b),
    }
}

/// The colour of the text, thinned with that of the ground.
fn ink(look: &Look, percent: u8) -> Color {
    let (from, to) = (look.theme.t.background.to_oklab(), look.theme.t.foreground.to_oklab());
    Color::from_oklab(std::array::from_fn(|at| from[at] + (to[at] - from[at]) * f32::from(percent) / 100.0))
}

/// The agents that used anything, as they stand in the chart, each with its sum.
pub fn active(used: &[Used]) -> Vec<(String, Sum)> {
    let mut sums = caused(used, Measure::Tokens, |it| it.provider().to_owned());
    sums.retain(|(_, sum)| sum.tokens() > 0 || sum.cost > 0.0);
    sums.sort_by_key(|it| rank(&it.0));
    sums
}

pub fn heading(look: &Look, words: &str) -> El {
    text(words.to_owned()).key("heading").font(font::UI_MEDIUM).color(look.theme.t.foreground)
}

/// Two parts side by side, the first of a fixed width, or below each other where there is little room.
pub fn beside(left: El, right: El, room: f32) -> El {
    if room < NARROW {
        return col().key("top").w_full().gap(GAP).child(left.w_full()).child(right.w_full());
    }
    row().key("top").w_full().gap(GAP).child(left.w(AGENTS)).child(right.w(0.0).grow(1.0))
}

/// The sum with each agent's part of it, and the chart.
pub fn top(app: &App, used: &[Used], slots: &Slots, measure: Measure, look: &Look, room: f32) -> El {
    let (t, texts) = (&look.theme.t, look.texts);
    let total = Sum::of(used);
    let small =
        |key: &str, said: String| text(said).key(key.to_owned()).font(font::SMALL).color(t.muted_foreground);
    let of = |sum: &Sum| match measure {
        Measure::Cost => money(sum.cost, texts),
        Measure::Tokens => count(sum.tokens(), texts),
    };
    let how_many = |sessions: usize| {
        (texts.sessions)(sessions).replacen(&sessions.to_string(), &grouped(sessions as u64, texts), 1)
    };
    let estimate = match measure {
        Measure::Cost => format!(" · {}", texts.api_estimate),
        Measure::Tokens => String::new(),
    };
    let without = (measure == Measure::Cost && total.unpriced > 0).then(|| {
        let part = share(total.unpriced as f64 / total.turns.max(1) as f64, texts);
        let why = texts.without_unpriced.replacen("{}", &part, 1);
        Button::sign(&icons::INFO, &why)
            .kind(Kind::GhostMuted)
            .size(Size::Xs)
            .sign_size(12.0)
            .face(look)
            .ml(-2.0)
    });
    let sum = col()
        .key("sum")
        .gap(4.0)
        .child(text(of(&total)).key("total").font(font::even(TOTAL)).color(t.foreground))
        .child(
            row()
                .key("about")
                .h(16.0)
                .center_y()
                .child(small("sessions", format!("{}{estimate}", how_many(sessions(used)))))
                .children(without.map(|it| it.key("unpriced"))),
        );
    let active = active(used);
    let whole = total.amount(measure);
    let mut ranked: Vec<_> = active.iter().collect();
    ranked.sort_by(|one, other| other.1.amount(measure).total_cmp(&one.1.amount(measure)));
    let agents = ranked.into_iter().map(|(provider, sum)| {
        let own = used.iter().filter(|it| it.provider() == provider);
        let name = row()
            .key("name")
            .grow(1.0)
            .min_w(0.0)
            .gap(8.0)
            .center_y()
            .child(el().size(8.0, 8.0).radius(4.0).fill(provider_color(provider, look)).a11y_hidden())
            .child(emblem::agent(provider, look, size::ICON))
            .child(
                row()
                    .gap(6.0)
                    .min_w(0.0)
                    .child(
                        text(provider_name(provider, look))
                            .font(font::UI)
                            .color(t.foreground)
                            .truncate()
                            .shrink(),
                    )
                    // On the line the name stands on.
                    .child(
                        text(how_many(sessions(own)))
                            .font(font::even(font::TINY))
                            .color(t.muted_foreground)
                            .mt(3.0),
                    ),
            );
        let value = text(of(sum)).key("value").font(font::even(font::UI_MEDIUM)).color(t.foreground);
        let part = share(if whole > 0.0 { sum.amount(measure) / whole } else { 0.0 }, texts);
        let about = match measure {
            Measure::Cost => {
                let tokens = count(sum.tokens(), texts);
                texts.share_of_cost.replacen("{}", &part, 1).replacen("{}", &tokens, 1)
            }
            Measure::Tokens => {
                texts.share_of_tokens.replacen("{}", &part, 1).replacen("{}", &money(sum.cost, texts), 1)
            }
        };
        col()
            .key(format!("agent-{provider}"))
            .w_full()
            .gap(4.0)
            .child(row().w_full().gap(16.0).child(name.pt(1.0)).child(value))
            .child(small("about", about))
    });
    let left = col().key("left").min_w(0.0).gap(20.0).child(sum).children(agents);
    let title = match (measure, slots.hours) {
        (Measure::Cost, false) => texts.daily_cost,
        (Measure::Cost, true) => texts.hourly_cost,
        (Measure::Tokens, false) => texts.daily_tokens,
        (Measure::Tokens, true) => texts.hourly_tokens,
    };
    let providers: Vec<_> = active.iter().map(|it| it.0.as_str()).collect();
    let right = col().key("right").min_w(0.0).gap(12.0).child(heading(look, title));
    let right = right.child(chart::chart(app, "chart", used, &providers, slots, measure, look));
    beside(left, right, room)
}

/// The five sums below the chart, with what `value` puts below each name.
pub fn five(look: &Look, room: f32, value: impl Fn(usize) -> El) -> El {
    let (t, texts) = (&look.theme.t, look.texts);
    let names = [
        texts.processed_tokens,
        texts.cached_input,
        texts.uncached_input,
        texts.tokens_output,
        texts.cache_savings,
    ];
    let many = if room < NARROW { 2 } else { names.len() };
    let wide = (room - GAP * (many - 1) as f32) / many as f32;
    let cells = names.into_iter().enumerate().map(|(at, name)| {
        let name = text(name).key("name").font(font::SMALL).color(t.muted_foreground);
        col().key(format!("total-{at}")).w(wide).gap(2.0).child(name).child(value(at))
    });
    let cells: Vec<El> = cells.collect();
    let mut rows: Vec<El> = Vec::new();
    let mut cells = cells.into_iter().peekable();
    while cells.peek().is_some() {
        rows.push(row().w_full().gap(GAP).children(cells.by_ref().take(many).collect::<Vec<_>>()));
    }
    let table = col().key("table").w_full().py(4.0).gap(16.0).children(rows);
    col().key("totals").w_full().gap(8.0).child(heading(look, texts.totals)).child(table)
}

pub fn totals(used: &[Used], look: &Look, room: f32) -> El {
    let texts = look.texts;
    let sum = Sum::of(used);
    let said = [
        count(sum.tokens(), texts),
        count(sum.cache_read, texts),
        count(sum.input, texts),
        count(sum.output, texts),
        saved(&sum, texts),
    ];
    five(look, room, |at| {
        let style = font::even(TextStyle::new(16.0, 500.0).lh(24.0));
        text(said[at].clone()).key("value").font(style).color(look.theme.t.foreground)
    })
}

/// What the cache saved, as far as the prices are known.
fn saved(sum: &Sum, texts: &Texts) -> String {
    let amount = money(sum.kinds.saved.max(0.0), texts);
    match (sum.saved_known, sum.saved_unknown) {
        (true, true) => texts.partial_amount.replacen("{}", &amount, 1),
        (false, true) => texts.savings_unknown.to_owned(),
        _ if sum.turns == 0 => texts.savings_unknown.to_owned(),
        _ => amount,
    }
}

/// What kinds of tokens it was, or what each kind cost and what was paid for speed.
pub fn types(used: &[Used], measure: Measure, look: &Look, room: f32) -> El {
    let sum = Sum::of(used);
    let speeds = (measure == Measure::Cost).then(|| speeds(&sum, look)).flatten();
    let bars = [kinds(&sum, measure, look), speeds].into_iter().flatten();
    if room < NARROW {
        return col().key("types").w_full().gap(32.0).children(bars.map(|it| it.w(room)));
    }
    let wide = (room - 48.0) / 2.0;
    row().key("types").w_full().gap(48.0).items_start().children(bars.map(|it| it.w(wide)))
}

/// A part of a bar: how much, what it is, and how strong its ink is.
type Part = (f64, &'static str, u8);

/// One bar with a part for each kind of token. Nothing where nothing was used.
pub fn kinds(sum: &Sum, measure: Measure, look: &Look) -> Option<El> {
    let texts = look.texts;
    let kinds = &sum.kinds;
    // Less than half a cent is not worth a part of its own.
    let other = if sum.unsplit >= 0.005 { sum.unsplit } else { 0.0 };
    let input = |amount: f64| (amount, texts.tokens_input, 60);
    let read = |amount: f64| (amount, texts.tokens_cache_read, 30);
    let write = |amount: f64| (amount, texts.tokens_cache_write, 72);
    let (title, amounts) = match measure {
        Measure::Cost => {
            let output = (kinds.output, texts.tokens_output, 100);
            let other = (other, texts.other_costs, 44);
            let all = [input(kinds.input), read(kinds.cache_read), write(kinds.cache_write), output, other];
            (texts.cost_by_type, all)
        }
        Measure::Tokens => {
            let thinking = sum.thinking.min(sum.output);
            let said = if thinking > 0 { texts.tokens_other_output } else { texts.tokens_output };
            let all = [
                input(sum.input as f64),
                read(sum.cache_read as f64),
                write(sum.cache_write as f64),
                (thinking as f64, texts.tokens_thinking, 44),
                ((sum.output - thinking) as f64, said, 100),
            ];
            (texts.tokens_by_type, all)
        }
    };
    bar("kinds", heading(look, title), &amounts, measure, look)
}

/// One bar with what each speed cost, and beside its name how much more that was than at the usual one. Nothing where
/// no answer came faster.
pub fn speeds(sum: &Sum, look: &Look) -> Option<El> {
    let (t, texts) = (&look.theme.t, look.texts);
    let speeds = &sum.speeds;
    let faster = speeds.fast + speeds.ultrafast;
    if faster <= 0.0 {
        return None;
    }
    let amounts = [
        ((sum.cost - faster).max(0.0), texts.extra_normal, 34),
        (speeds.fast, texts.extra_fast, 66),
        (speeds.ultrafast, texts.extra_ultrafast, 100),
    ];
    let small = |words: String| text(words).font(font::even(font::SMALL));
    let premium = row()
        .key("premium")
        .gap(4.0)
        .child(small(texts.speed_premium.to_owned()).color(t.muted_foreground))
        .child(small(money(speeds.premium, texts)).color(t.foreground));
    let head = row()
        .key("head")
        .w_full()
        .gap(12.0)
        .center_y()
        .child(heading(look, texts.cost_by_speed))
        .child(spacer())
        .child(premium);
    bar("speeds", head, &amounts, Measure::Cost, look)
}

/// One bar, and what each part of it is below it. Nothing where all of them are empty.
fn bar(key: &'static str, head: El, amounts: &[Part], measure: Measure, look: &Look) -> Option<El> {
    let (t, texts) = (&look.theme.t, look.texts);
    let whole: f64 = amounts.iter().map(|it| it.0).sum();
    let parts: Vec<_> = amounts
        .iter()
        .filter(|it| it.0 > 0.0)
        .map(|&(amount, name, share)| ((amount, name), ink(look, share)))
        .collect();
    if parts.is_empty() {
        return None;
    }
    let said = |amount: f64| match measure {
        Measure::Cost => money(amount, texts),
        Measure::Tokens => count(amount as u64, texts),
    };
    let bar = parts.iter().enumerate().map(|(at, ((amount, name), color))| {
        let help = format!("{name} · {} · {}", said(*amount), share(amount / whole, texts));
        el().key(format!("part-{at}"))
            .h_full()
            .w(0.0)
            .grow((amount / whole) as f32)
            .min_w(4.0)
            .radius(2.0)
            .fill(*color)
            .help(help)
    });
    let legend = parts.iter().enumerate().map(|(at, ((amount, name), color))| {
        row()
            .key(format!("kind-{at}"))
            .gap(6.0)
            .center_y()
            .child(el().size(8.0, 8.0).radius(2.0).fill(*color).a11y_hidden())
            .child(text(*name).font(font::SMALL).color(t.muted_foreground))
            .child(text(said(*amount)).font(font::even(font::SMALL)).color(t.foreground))
    });
    Some(
        col()
            .key(key)
            .min_w(0.0)
            .gap(10.0)
            .child(head)
            .child(row().key("bar").w_full().h(8.0).gap(2.0).clip_rounded(4.0).children(bar))
            .child(row().key("legend").w_full().flex_wrap().gaps(4.0, 16.0).children(legend)),
    )
}
