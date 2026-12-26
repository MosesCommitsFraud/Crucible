//! The row above the page: whose use is shown, and of which time.

use crucible_kit::{Button, Kind, Look, Size, spinner};
use crucible_theme::{font, icons, size};
use rune::{Color, El, icon, row, spacer, text};
use rune_kit::{Menu, MenuCheckPlacement, MenuItem, MenuState, Placement};

use super::figures::{Slots, named_days};
use super::overview::{provider_name, providers};
use super::{Computer, Period};
use crate::app::App;
use crate::emblem;
use crate::others::Reach;
use crate::shortcuts::Shortcut;

/// From this width on the days are named.
const ROOMY: f32 = 896.0;

/// `room` is how wide the row is.
pub fn header(app: &App, look: &Look, room: f32, layer: &mut Vec<El>) -> El {
    let (t, texts) = (&look.theme.t, look.texts);
    let shown = &app.spending.shown;
    let slash =
        |key: &str| text("/").key(key.to_owned()).font(font::UI).color(t.muted_foreground).a11y_hidden();
    let name = text(texts.usage).key("name").font(font::UI_MEDIUM).color(t.muted_foreground);
    // Days of the user's own stand on the button already.
    let days = (room >= ROOMY && shown.days.is_none()).then(|| {
        let words = Slots::shown(shown, app.counted_at()).whole(texts);
        text(words).key("days").font(font::SMALL).color(t.muted_foreground).truncate()
    });
    let refreshing = app.spending.refreshing;
    let said = texts.refresh;
    let again = Button::sign(&icons::REFRESH, said).sign_size(14.0).enabled(!refreshing);
    let again = if refreshing {
        // It turns until everything is there.
        row().size(28.0, 28.0).center().child(spinner(look, 14.0, t.muted_foreground)).label(said)
    } else {
        again.build(look, App::refresh_usage)
    };
    let period = periods(app, look, layer);
    row()
        .key("usage")
        .w(0.0)
        .grow(1.0)
        .gap(12.0)
        .center_y()
        .child(name)
        .child(slash("first"))
        .child(computers(app, look, layer).min_w(0.0).shrink())
        .child(slash("second"))
        .child(agents(app, look, layer).min_w(0.0).shrink())
        .children(days)
        .child(spacer())
        .child(row().key("end").gap(4.0).center_y().child(period).child(again.key("again")))
}

/// The period, with the keys that lead to each.
fn periods(app: &App, look: &Look, layer: &mut Vec<El>) -> El {
    let texts = look.texts;
    let own = app.spending.shown.days;
    let shown = own.is_none().then_some(app.spending.shown.period);
    let keys = [Shortcut::UsageDay, Shortcut::UsageWeek, Shortcut::UsageMonth, Shortcut::UsageQuarter];
    let said = own.map(|it| named_days(it, texts));
    let said = said.unwrap_or_else(|| app.spending.shown.period.name(texts).to_owned());
    let face = Button::new(&said).kind(Kind::Ghost).size(Size::Compact);
    let face = face.after(&icons::CHEVRON_DOWN).face(look).key("period");
    let menu = menu(app, "period", texts.usage_period, face).placement(Placement::BottomEnd);
    let menu = Period::ALL.into_iter().zip(keys).enumerate().fold(menu, |menu, (at, (it, keys))| {
        let item = MenuItem::new(it.name(texts)).key(at.to_string()).radio(Some(it) == shown);
        let item = match app.shortcuts.said(keys, texts) {
            Some(keys) => item.shortcut(keys),
            None => item,
        };
        menu.item(item.on_select(move |app: &mut App| app.show_period(it)))
    });
    let days = MenuItem::new(texts.own_days).key("own").radio(own.is_some());
    let menu = menu.separator().item(days.on_select(App::choose_days));
    menu.build(&look.theme.kit, layer)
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
    let trouble = shown.iter().any(|it| state(it, look).1);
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
            .close_on_select(false)
            .shortcut(state(it, look).0);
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
    if app.has_year() {
        let year = MenuItem::new(texts.github_year).key("year").checked(!app.spending.shown.without_year);
        menu = menu.item(year.on_select(App::toggle_year));
    }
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
