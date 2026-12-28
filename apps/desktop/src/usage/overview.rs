//! What was used in all: the sum, each agent's part of it, and what kinds of tokens it was.

use crucible_kit::{Button, Kind, Look, Size, Texts};
use crucible_theme::{font, icons};
use rune::{Color, El, TextStyle, col, el, row, spacer, text};

use super::figures::{Slots, count, grouped, money, share};
use super::sums::{Sum, Used, caused, sessions};
use super::{Measure, NAME, chart, pressable};
use crate::app::App;
use crate::emblem;

/// The sums above the chart.
const LINE: TextStyle = font::even(font::LINE);
/// The columns of a line behind its bar.
const PART: f32 = 50.0;
const COST: f32 = 96.0;
const TOKENS: f32 = 76.0;
/// What stands for every agent together, which no agent is called.
const ALL: &str = "*";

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

/// What was used in all, on one line. Pressing the cost or the tokens shows them in the chart.
pub fn stats(app: &App, used: &[Used], look: &Look) -> El {
    let (t, texts) = (&look.theme.t, look.texts);
    let total = Sum::of(used);
    let figure = |said: String, about: String, strong: bool| {
        let color = if strong { t.foreground } else { t.muted_foreground };
        [
            text(said).key("figure").font(font::FIGURE).color(color),
            text(about).key("about").font(font::LINE).color(t.muted_foreground).pb(3.0),
        ]
    };
    let pick = |key: &'static str, measure: Measure, said: String, name: &str, about: String| {
        let chosen = app.spending.shown.measure == measure;
        let label = format!("{name}: {said}");
        pressable(row().key(key), look)
            .role("radio")
            .label(label)
            .a11y_selected(chosen)
            .items_end()
            .gap(7.0)
            .px(6.0)
            .py(2.0)
            .ml(-6.0)
            .children(figure(said, about, chosen))
            .on_press(move |app: &mut App| app.measure(measure))
    };
    let without = (total.unpriced > 0).then(|| {
        let part = share(total.unpriced as f64 / total.turns.max(1) as f64, texts);
        let why = texts.without_unpriced.replacen("{}", &part, 1);
        let sign = Button::sign(&icons::INFO, &why).kind(Kind::GhostMuted).size(Size::Xs).sign_size(12.0);
        sign.face(look).key("unpriced").mb(2.0)
    });
    // It is no bill, so it says what it is.
    let cost = format!("{} · {}", texts.cost, texts.api_estimate);
    let cost = pick("cost", Measure::Cost, money(total.cost, texts), texts.cost, cost);
    let tokens = count(total.tokens(), texts);
    let tokens = pick("tokens", Measure::Tokens, tokens, texts.tokens, texts.tokens.to_owned());
    let saved = saved(&total, texts).map(|it| {
        let saved = figure(it, texts.cache_savings.to_owned(), true);
        row().key("saved").py(2.0).items_end().gap(7.0).children(saved)
    });
    row()
        .key("stats")
        .w_full()
        .flex_wrap()
        .gaps(8.0, 26.0)
        .items_end()
        .child(row().key("costs").items_end().gap(2.0).child(cost).children(without))
        .child(tokens)
        .children(saved)
}

/// The curves of the agents, over the hours or days of the period.
pub fn curves(app: &App, used: &[Used], slots: &Slots, look: &Look, layer: &mut Vec<El>) -> El {
    let active = active(used);
    let providers: Vec<_> = active.iter().map(|it| it.0.as_str()).collect();
    chart::chart(app, "chart", used, &providers, slots, app.spending.shown.measure, look, layer)
}

/// A line for each agent with its part of the whole, and one for all of them. Each opens what it is made of.
pub fn agents(app: &App, used: &[Used], look: &Look, room: f32) -> El {
    let (t, texts) = (&look.theme.t, look.texts);
    let measure = app.spending.shown.measure;
    let total = Sum::of(used);
    let mut ranked = active(used);
    ranked.sort_by(|one, other| other.1.amount(measure).total_cmp(&one.1.amount(measure)));
    let several = ranked.len() > 1;
    let line = |of: &str, sum: &Sum, own: &[Used]| {
        let every = of == ALL;
        let open = app.spending.agent.as_deref() == Some(of);
        let name = if every { texts.all_providers.to_owned() } else { provider_name(of, look) };
        let costs = if sum.unknown_cost() { texts.price_unknown.to_owned() } else { money(sum.cost, texts) };
        let tokens = count(sum.tokens(), texts);
        // Where nothing has a price, the tokens say who used how much.
        let part = match measure {
            Measure::Cost if total.cost > 0.0 => sum.cost / total.cost,
            _ => sum.tokens() as f64 / total.tokens().max(1) as f64,
        };
        let sign = if every { el() } else { emblem::agent(of, look, 14.0) };
        // What has no price is unknown and not nothing.
        let unknown = sum.unknown_cost() && total.cost > 0.0 && measure == Measure::Cost;
        let shown = (!every && !unknown).then(|| share(part, texts));
        let label = [Some(name.clone()), shown.clone(), Some(costs.clone()), Some(tokens.clone())];
        let label = label.into_iter().flatten().collect::<Vec<_>>().join(", ");
        let pressed = of.to_owned();
        let about = pressable(row().key("name"), look)
            .role("button")
            .label(label)
            .expanded(open)
            .min_h(26.0)
            .gap(6.0)
            .px(6.0)
            .ml(-6.0)
            .center_y()
            .shrink()
            .child(row().size(16.0, 16.0).center().child(sign).a11y_hidden())
            .child(text(name).font(font::LINE).color(t.muted_foreground).truncate().shrink())
            .on_press(move |app: &mut App| {
                let open = app.spending.agent.as_deref() == Some(&*pressed);
                app.spending.agent = (!open).then(|| pressed.clone());
            });
        let bar = (!every).then(|| {
            let least = if unknown { 0.0 } else { 0.005 };
            let full = el().h_full().w(0.0).grow(part.max(least) as f32).radius(1.5);
            row()
                .w_full()
                .h(3.0)
                .clip_rounded(1.5)
                .fill(t.foreground.alpha(0.07))
                .child(full.fill(provider_color(of, look)))
                .child(el().w(0.0).grow((1.0 - part).max(0.0) as f32))
                .a11y_hidden()
        });
        let value = |key: &str, said: String, wide: f32, color: Color| {
            let said = text(said).font(LINE).color(color);
            row().key(key.to_owned()).w(wide).justify_end().child(said)
        };
        let priced = if sum.unknown_cost() { t.muted_foreground } else { t.foreground };
        let head = row()
            .key("line")
            .w_full()
            .min_h(30.0)
            .gap(16.0)
            .center_y()
            .child(row().key("who").w(NAME).child(about))
            .child(row().key("bar").w(0.0).grow(1.0).children(bar))
            .child(value("part", shown.unwrap_or_default(), PART, t.muted_foreground))
            .child(value("cost", costs, COST, priced))
            .child(value("tokens", tokens, TOKENS, t.muted_foreground));
        let key = if every { "every".to_owned() } else { format!("agent-{of}") };
        let it = col().key(key).w_full().child(head).children(open.then(|| parts(sum, own, look, room)));
        if every {
            it.mt(4.0).pt(4.0).border_sides([1.0, 0.0, 0.0, 0.0], t.foreground.alpha(0.08))
        } else {
            it
        }
    };
    let mut lines: Vec<El> = Vec::new();
    for (provider, sum) in &ranked {
        let own: Vec<_> = used.iter().filter(|it| it.provider() == provider).copied().collect();
        lines.push(line(provider, sum, &own));
    }
    lines.extend(several.then(|| line(ALL, &total, used)));
    col().key("agents").w_full().children(lines)
}

/// What the use of an agent is made of: kinds of tokens, what each cost, and what was paid for speed.
fn parts(sum: &Sum, own: &[Used], look: &Look, room: f32) -> El {
    let (t, texts) = (&look.theme.t, look.texts);
    let kinds = [Measure::Cost, Measure::Tokens].into_iter().enumerate();
    let kinds = kinds.filter_map(|(at, it)| Some(kinds_of(sum, it, look)?.key(format!("kinds-{at}"))));
    let mut bars: Vec<El> = kinds.chain(speeds(sum, look)).collect();
    let sessions = sessions(own.iter());
    let said =
        (texts.sessions)(sessions).replacen(&sessions.to_string(), &grouped(sessions as u64, texts), 1);
    let said = text(said).key("sessions").font(font::SMALL).color(t.muted_foreground);
    let wide = (room - 22.0 - 24.0) / 2.0;
    let mut rows: Vec<El> = Vec::new();
    while !bars.is_empty() {
        let two = bars.drain(..bars.len().min(2)).map(|it| it.w(wide)).collect::<Vec<_>>();
        rows.push(row().key(format!("bars-{}", rows.len())).w_full().gap(24.0).items_start().children(two));
    }
    col().key("parts").w_full().pl(22.0).pt(4.0).pb(12.0).gap(12.0).children(rows).child(said)
}

/// What the cache saved, as far as the prices are known.
/// `None` where nothing is known about it.
fn saved(sum: &Sum, texts: &Texts) -> Option<String> {
    let amount = money(sum.kinds.saved.max(0.0), texts);
    match (sum.saved_known, sum.saved_unknown) {
        (true, true) => Some(texts.partial_amount.replacen("{}", &amount, 1)),
        (false, true) => None,
        _ => (sum.turns > 0).then_some(amount),
    }
}

fn quiet(look: &Look, words: &str) -> El {
    text(words.to_owned()).key("heading").font(font::SMALL).color(look.theme.t.muted_foreground)
}

/// A part of a bar: how much, what it is, and how strong its ink is.
pub type Part = (f64, &'static str, u8);

/// How strong the ink of what went in is.
const INPUT: u8 = 60;
const READ: u8 = 30;
const WRITE: u8 = 72;

/// How many tokens of each kind there were.
pub fn token_kinds(sum: &Sum, texts: &Texts) -> [Part; 5] {
    let thinking = sum.thinking.min(sum.output);
    let said = if thinking > 0 { texts.tokens_other_output } else { texts.tokens_output };
    [
        (sum.input as f64, texts.tokens_input, INPUT),
        (sum.cache_read as f64, texts.tokens_cache_read, READ),
        (sum.cache_write as f64, texts.tokens_cache_write, WRITE),
        (thinking as f64, texts.tokens_thinking, 44),
        ((sum.output - thinking) as f64, said, 100),
    ]
}

/// One bar with a part for each kind of token. Nothing where nothing was used.
pub fn kinds_of(sum: &Sum, measure: Measure, look: &Look) -> Option<El> {
    let texts = look.texts;
    let kinds = &sum.kinds;
    // Less than half a cent is not worth a part of its own.
    let other = if sum.unsplit >= 0.005 { sum.unsplit } else { 0.0 };
    let (title, amounts) = match measure {
        Measure::Cost => {
            let output = (kinds.output, texts.tokens_output, 100);
            let other = (other, texts.other_costs, 44);
            let all = [
                (kinds.input, texts.tokens_input, INPUT),
                (kinds.cache_read, texts.tokens_cache_read, READ),
                (kinds.cache_write, texts.tokens_cache_write, WRITE),
                output,
                other,
            ];
            (texts.cost_by_type, all)
        }
        Measure::Tokens => (texts.tokens_by_type, token_kinds(sum, texts)),
    };
    bar("kinds", quiet(look, title), &amounts, measure, look)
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
        .child(quiet(look, texts.cost_by_speed))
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
            .min_w(3.0)
            .radius(1.0)
            .fill(*color)
            .help(help)
    });
    let legend = parts.iter().enumerate().map(|(at, ((amount, name), color))| {
        row()
            .key(format!("kind-{at}"))
            .gap(5.0)
            .center_y()
            .child(el().size(6.0, 6.0).radius(2.0).fill(*color).a11y_hidden())
            .child(text(*name).font(font::SMALL).color(t.muted_foreground))
            .child(text(said(*amount)).font(font::even(font::SMALL)).color(t.foreground))
    });
    Some(
        col()
            .key(key)
            .min_w(0.0)
            .gap(6.0)
            .child(head)
            .child(row().key("bar").w_full().h(4.0).gap(2.0).clip_rounded(2.0).children(bar))
            .child(row().key("legend").w_full().flex_wrap().gaps(2.0, 12.0).children(legend)),
    )
}
