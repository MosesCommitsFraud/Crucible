//! The row above the page: whose use is shown, of which time, and what is counted.

use crucible_kit::{Button, Kind, Look, Segments, Size, spinner};
use crucible_theme::{font, icons, size};
use rune::{Color, El, icon, row, spacer, text};
use rune_kit::{Menu, MenuCheckPlacement, MenuItem, MenuState, Placement};

use super::figures::Slots;
use super::overview::{provider_name, providers};
use super::{Computer, Period, Topic};
use crate::app::App;
use crate::emblem;
use crate::others::Reach;
use crate::shortcuts::Shortcut;

/// From these widths on the choices stand side by side, and the days are named.
const ROOMY: f32 = 896.0;
const WIDEST: f32 = 1280.0;

/// `room` is how wide the row is.
pub fn header(app: &App, look: &Look, room: f32, layer: &mut Vec<El>) -> El {
    let (t, texts) = (&look.theme.t, look.texts);
    let shown = &app.spending.shown;
    let limits = shown.topic == Topic::Limits;
    let slash =
        |key: &str| text("/").key(key.to_owned()).font(font::UI).color(t.muted_foreground).a11y_hidden();
    let name = text(texts.usage).key("name").font(font::UI_MEDIUM).color(t.muted_foreground);
    let days = (room >= WIDEST && !limits).then(|| {
        let words = Slots::of(shown.period, app.counted_at()).whole(texts);
        text(words).key("days").font(font::SMALL).color(t.muted_foreground).truncate()
    });
    let refreshing = app.spending.refreshing;
    let said = if limits { texts.refresh_limits } else { texts.refresh };
    let again = Button::sign(&icons::REFRESH, said).sign_size(14.0).enabled(!refreshing);
    let again = if refreshing {
        // It turns until everything is there.
        row().size(28.0, 28.0).center().child(spinner(look, 14.0, t.muted_foreground)).label(said)
    } else {
        again.build(look, App::refresh_usage)
    };
    // Its place stays free for the limits, which have no period. Otherwise it would come sliding from behind the topics.
    let place = (!limits || room >= side_by_side(app, look, true)).then(|| {
        let periods = periods(app, look);
        if limits { periods.opacity(0.0).inert().a11y_hidden() } else { periods }
    });
    let choices = if room >= ROOMY.max(side_by_side(app, look, !limits)) {
        row().key("choices").gap(8.0).center_y().children(place).child(topics(app, look))
    } else {
        let period = (!limits).then(|| {
            let names = Period::ALL.map(|it| it.name(texts));
            let at = Period::ALL.iter().position(|it| *it == shown.period);
            pick(
                app,
                look,
                "period",
                texts.usage_period,
                &names,
                at,
                |app, at| app.show_period(Period::ALL[at]),
                layer,
            )
        });
        let names = Topic::ALL.map(|it| it.name(texts));
        let at = Topic::ALL.iter().position(|it| *it == shown.topic);
        let topic = pick(
            app,
            look,
            "topic",
            texts.usage_topic,
            &names,
            at,
            |app, at| app.show_usage(Topic::ALL[at]),
            layer,
        );
        row().key("choices").gap(4.0).center_y().children(period).child(topic)
    };
    row()
        .key("usage")
        .w(0.0)
        .grow(1.0)
        .gap(12.0)
        .center_y()
        .child(name)
        .child(slash("first"))
        .child(computers(app, look, layer))
        .child(slash("second"))
        .child(agents(app, look, layer))
        .children(days)
        .child(spacer())
        .child(row().key("end").gap(8.0).center_y().child(choices).child(again.key("again")))
}

/// How much room everything needs in the language of the window, with the choices side by side, also those of the
/// period if they are among them.
fn side_by_side(app: &App, look: &Look, period: bool) -> f32 {
    let texts = look.texts;
    let mut words = vec![texts.usage.to_owned(), named_computers(app, look), named_agents(app, look)];
    words.extend(Topic::ALL.map(|it| it.name(texts).to_owned()));
    let mut around = 284.0;
    if period {
        words.extend(Period::ALL.map(|it| it.name(texts).to_owned()));
        around += 106.0;
    }
    let wide = |it: &String| rune::text::measure(it, &[], font::UI_MEDIUM, None).0;
    around + words.iter().map(wide).sum::<f32>()
}

fn periods(app: &App, look: &Look) -> El {
    let texts = look.texts;
    let names = Period::ALL.map(|it| it.name(texts));
    let shown = app.spending.shown.period;
    let keys = [Shortcut::UsageDay, Shortcut::UsageWeek, Shortcut::UsageMonth, Shortcut::UsageQuarter];
    Segments::new("period", texts.usage_period, &names, Period::ALL.iter().position(|it| *it == shown))
        .help(with_keys(app, look, &names, &keys))
        .build(look, |app: &mut App, at, _| app.show_period(Period::ALL[at]))
}

fn topics(app: &App, look: &Look) -> El {
    let texts = look.texts;
    let names = Topic::ALL.map(|it| it.name(texts));
    let shown = app.spending.shown.topic;
    let keys = [Shortcut::UsageCost, Shortcut::UsageTokens, Shortcut::UsageLimits];
    Segments::new("topic", texts.usage_topic, &names, Topic::ALL.iter().position(|it| *it == shown))
        .help(with_keys(app, look, &names, &keys))
        .build(look, |app: &mut App, at, _| app.show_usage(Topic::ALL[at]))
}

/// Each choice says which keys lead to it.
fn with_keys(app: &App, look: &Look, names: &[&str], keys: &[Shortcut]) -> Vec<String> {
    let said = |(name, of): (&&str, &Shortcut)| {
        let keys = app.shortcuts.said(*of, look.texts).map(|it| format!(" ({it})")).unwrap_or_default();
        format!("{name}{keys}")
    };
    names.iter().zip(keys).map(said).collect()
}

/// A menu and whether it is open.
fn menu(app: &App, key: &'static str, label: &str, trigger: El) -> Menu {
    let state = app.spending.menus.get(key).cloned().unwrap_or_default();
    Menu::new(format!("usage-{key}"))
        .label(label)
        .trigger(trigger)
        .check_placement(MenuCheckPlacement::Leading)
        .open_state(&state, move |app: &mut App| -> &mut MenuState {
            app.spending.menus.entry(key).or_default()
        })
}

/// One of several where there is no room to show them all.
#[expect(clippy::too_many_arguments, reason = "each of them is something else")]
fn pick(
    app: &App,
    look: &Look,
    key: &'static str,
    label: &str,
    names: &[&str],
    chosen: Option<usize>,
    choose: fn(&mut App, usize),
    layer: &mut Vec<El>,
) -> El {
    let name = chosen.and_then(|it| names.get(it)).copied().unwrap_or_default();
    let face = Button::new(name).kind(Kind::Ghost).size(Size::Compact).after(&icons::CHEVRON_DOWN);
    let menu = names.iter().enumerate().fold(
        menu(app, key, label, face.face(look).key(key)).placement(Placement::BottomEnd),
        |menu, (at, name)| {
            let item = MenuItem::new(*name).key(at.to_string()).radio(chosen == Some(at));
            menu.item(item.on_select(move |app: &mut App| choose(app, at)))
        },
    );
    menu.build(&look.theme.kit, layer)
}

/// What opens a menu: the words with an arrow behind them.
fn opener(look: &Look, key: &str, words: &str, sign: Option<Color>) -> El {
    let t = &look.theme.t;
    let sign = match sign {
        Some(color) => icon(&icons::CIRCLE_ALERT, 14.0).color(color),
        None => icon(&icons::CHEVRON_DOWN, 14.0).color(t.muted_foreground.alpha(t.muted_foreground.a * 0.6)),
    };
    row()
        .key(key.to_owned())
        .min_w(40.0)
        .min_h(size::TARGET)
        .shrink()
        .gap(2.0)
        .center_y()
        .role("button")
        .label(words.to_owned())
        .focusable(true)
        .focus_ring(2.0, 2.0, look.focus)
        .radius(size::SMALL_RADIUS)
        .child(text(words.to_owned()).font(font::UI_MEDIUM).color(t.foreground).truncate().shrink())
        .child(sign.a11y_hidden())
}

/// How far a computer is with its answer, and whether it cannot give one.
fn state(it: &Computer, look: &Look) -> (&'static str, bool) {
    let texts = look.texts;
    let counted = it.counted;
    match it.reach {
        Some(Reach::Lost(_) | Reach::Off) => (texts.unavailable, true),
        Some(Reach::Connecting) => (texts.machine_connecting, false),
        _ if counted.is_some_and(|it| it.failed.is_some()) => (texts.unavailable, true),
        _ if counted.is_none_or(|it| it.known.is_none()) => (texts.scanning, false),
        _ if counted.is_some_and(|it| it.asking || it.reading) => (texts.refreshing, false),
        _ => (texts.ready, false),
    }
}

fn named_computers(app: &App, look: &Look) -> String {
    let texts = look.texts;
    let shown: Vec<_> = app.shown_places().collect();
    match shown.as_slice() {
        it if it.len() == app.places().count() => texts.all_environments.to_owned(),
        [one] => one.name(texts).to_owned(),
        it => (texts.environments_many)(it.len()),
    }
}

fn named_agents(app: &App, look: &Look) -> String {
    let texts = look.texts;
    let all = providers(app);
    let hidden = &app.spending.shown.hidden;
    let shown: Vec<_> = all.iter().copied().filter(|it| !hidden.contains(*it)).collect();
    match shown.as_slice() {
        it if it.len() == all.len() => texts.all_providers.to_owned(),
        [] => texts.no_providers.to_owned(),
        [one] => provider_name(one, look),
        it => (texts.providers_many)(it.len()),
    }
}

fn computers(app: &App, look: &Look, layer: &mut Vec<El>) -> El {
    let (t, texts) = (&look.theme.t, look.texts);
    let all: Vec<_> = app.places().collect();
    let shown: Vec<_> = app.shown_places().collect();
    let counts = app.spending.shown.topic != Topic::Limits;
    let trouble = counts && shown.iter().any(|it| state(it, look).1);
    let whole = shown.len() == all.len();
    let face =
        opener(look, "computers", &named_computers(app, look), trouble.then_some(t.warning_foreground));
    let homes: Vec<_> = all.iter().map(Computer::home).collect();
    let every = MenuItem::new(texts.all_environments).key("all").checked(whole).close_on_select(false);
    let mut menu = menu(app, "computers", texts.environments, face)
        .placement(Placement::BottomStart)
        .item(every.on_select(move |app: &mut App| {
            app.spending.away = if whole { homes.iter().cloned().collect() } else { Default::default() };
        }))
        .separator();
    for (at, it) in all.iter().enumerate() {
        let home = it.home();
        let item = MenuItem::new(it.name(texts))
            .key(format!("computer-{at}"))
            .checked(!app.spending.away.contains(&home))
            .close_on_select(false);
        let item = if counts { item.shortcut(state(it, look).0) } else { item };
        menu = menu.item(item.on_select(move |app: &mut App| {
            if !app.spending.away.remove(&home) {
                app.spending.away.insert(home.clone());
            }
        }));
    }
    let prices = MenuItem::new(texts.model_prices)
        .key("prices")
        .lead(crate::pull_list::filters::sign(look, &icons::SLIDERS_HORIZONTAL));
    menu = menu.separator().item(prices.on_select(|app: &mut App| app.edit_prices(None)));
    menu.build(&look.theme.kit, layer)
}

fn agents(app: &App, look: &Look, layer: &mut Vec<El>) -> El {
    let texts = look.texts;
    let all: Vec<String> = providers(app).into_iter().map(str::to_owned).collect();
    let hidden = &app.spending.shown.hidden;
    let whole = !all.iter().any(|it| hidden.contains(it));
    let every = MenuItem::new(texts.all_providers).key("all").checked(whole).close_on_select(false);
    let mut menu =
        menu(app, "agents", texts.providers, opener(look, "agents", &named_agents(app, look), None))
            .placement(Placement::BottomStart)
            .item({
                let all = all.clone();
                every.on_select(move |app: &mut App| {
                    app.spending.shown.hidden =
                        if whole { all.iter().cloned().collect() } else { Default::default() };
                })
            })
            .separator();
    for it in all {
        let item = MenuItem::new(provider_name(&it, look))
            .key(format!("agent-{it}"))
            .lead(emblem::agent(&it, look, 14.0))
            .checked(!hidden.contains(&it))
            .close_on_select(false);
        menu = menu.item(item.on_select(move |app: &mut App| {
            if !app.spending.shown.hidden.remove(&it) {
                app.spending.shown.hidden.insert(it.clone());
            }
        }));
    }
    menu.build(&look.theme.kit, layer)
}
