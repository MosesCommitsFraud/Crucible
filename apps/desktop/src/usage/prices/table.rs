//! The window in which the user says what models cost.

use std::collections::BTreeMap;

use crucible_kit::{Button, Kind, Look, Size, Sunk, Texts};
use crucible_theme::{font, icons, size};
use rune::{El, TextStyle, Tx, col, row, text};
use rune_kit::{Menu, MenuItem, MenuState, Placement, TextInput};

use super::{Cell, Editing, Field, RATES, Row, Told, Wrong};
use crate::app::App;
use crate::reason;
use crate::sheet::Sheet;

/// How wide the window is, the table in it without its border, and the parts of that.
const WIDE: f32 = 896.0;
/// How the room is shared. In a small window all columns but the last are narrower.
const TABLE: f32 = WIDE - 2.0 * 24.0 - 2.0;
const MODEL: f32 = TABLE * 0.22;
const COUNTS_AS: f32 = TABLE * 0.18;
const LAST: f32 = 40.0;
const RATE: f32 = (TABLE - MODEL - COUNTS_AS - LAST) / RATES as f32;
const RATES_WIDE: f32 = RATE * RATES as f32;
/// From how many lines on they scroll below their heads.
const MOST: f32 = 360.0;
const NUMBER: TextStyle = font::SMALL.mono();

/// Several columns in one, so that they stand below each other whatever is in them.
fn shared(wide: f32) -> El {
    row().w(0.0).grow(wide)
}

pub(super) fn model_key(key: usize) -> String {
    format!("price-model-{key}")
}

fn rate_names(texts: &Texts) -> [&'static str; RATES] {
    [texts.tokens_input, texts.tokens_output, texts.tokens_cache_read, texts.tokens_cache_write]
}

pub fn dialog(app: &App, look: &Look, layer: &mut Vec<El>) {
    let Some(editing) = &app.spending.prices else { return };
    let (t, texts) = (&look.theme.t, look.texts);
    let small = |said: &str| text(said.to_owned()).font(font::SMALL).color(t.muted_foreground);
    let above = row()
        .key("above")
        .w_full()
        .gap(8.0)
        .center_y()
        .child(text(texts.prices_apply).font(font::UI_MEDIUM).color(t.foreground))
        .child(places(app, editing, look, layer))
        .child(row().grow(1.0).justify_end().child(small(texts.prices_unit)));
    let none = editing.chosen.as_ref().is_some_and(|it| it.is_empty());
    let known = editing.known().len();
    let wrong = editing.wrong();
    let body = col().w_full().gap(16.0).child(above);
    let body = if none {
        body.child(text(texts.prices_nowhere).font(font::UI).color(t.muted_foreground).wrap())
    } else {
        let mixed = if known > 1 { format!(" {}", texts.prices_mixed_why) } else { String::new() };
        body.child(table(app, editing, &wrong, look))
            .child(small(&format!("{}{mixed}", texts.prices_why)).wrap().w_full())
    };
    let told = editing.told.iter().map(|(home, it)| {
        let (said, ink) = match it {
            Told::Saving => (texts.saving.to_owned(), t.muted_foreground),
            Told::Saved => (texts.prices_saved.to_owned(), t.muted_foreground),
            Told::Failed(why) => {
                let why = reason::said(why, texts);
                (texts.not_saved.replacen("{}", &why, 1), t.destructive_foreground)
            }
        };
        let name = small(&name_of(app, home, texts)).truncate().shrink();
        let said = text(said).font(font::SMALL).color(ink);
        row().w_full().gap(12.0).justify_between().child(name).child(said)
    });
    let told = (!editing.told.is_empty())
        .then(|| col().key("told").w_full().gap(4.0).role("status").children(told.collect::<Vec<_>>()));
    let (changed, saving, failed) = (editing.changed(), editing.saving(), editing.failed());
    let hint = if changed {
        texts.prices_for.replacen("{}", &named_places(app, editing, texts), 1)
    } else {
        String::new()
    };
    let discard = changed.then(|| {
        let said = if failed { texts.discard_pending } else { texts.discard_changes };
        let discard = Button::new(said).kind(Kind::Ghost).enabled(!saving);
        let discard = discard.build(look, |app: &mut App| {
            app.change_prices(|it| {
                it.rows.clear();
                it.told.clear();
                it.first = None;
                it.fill();
            });
        });
        discard.key("discard")
    });
    let said = match (saving, failed) {
        (true, _) => texts.saving,
        (_, true) => texts.retry_saves,
        _ => texts.save_changes,
    };
    let ready = !saving && changed && wrong.is_empty() && known > 0;
    let save = Button::new(said).kind(Kind::Main).enabled(ready).build(look, App::save_prices);
    let hint =
        col().key("hint").w(0.0).grow(1.0).min_h(32.0).justify_center().child(small(&hint).wrap().w_full());
    Sheet {
        key: "model-prices",
        title: texts.own_prices,
        why: texts.own_prices_why,
        width: WIDE,
        body: Some(body.children(told)),
        buttons: std::iter::once(hint).chain(discard).chain([save.key("save")]).collect(),
        // What is on its way is waited for.
        back: |app| {
            if app.spending.prices.as_ref().is_some_and(|it| !it.saving()) {
                app.spending.prices = None;
            }
        },
    }
    .kept(look, layer);
}

fn name_of(app: &App, home: &super::Home, texts: &Texts) -> String {
    let found = app.places().find(|it| it.home() == *home).map(|it| it.name(texts).to_owned());
    found.or_else(|| home.clone()).unwrap_or_default()
}

fn named_places(app: &App, editing: &Editing, texts: &Texts) -> String {
    let all: Vec<_> = app.places().map(|it| it.home()).filter(|it| editing.is_chosen(it)).collect();
    match all.as_slice() {
        [one] => name_of(app, one, texts),
        it => (texts.environments_many)(it.len()),
    }
}

/// The computers it is for. That stays as it is while something is written.
fn places(app: &App, editing: &Editing, look: &Look, layer: &mut Vec<El>) -> El {
    let texts = look.texts;
    let words = match &editing.chosen {
        None => texts.all_environments.to_owned(),
        Some(_) => named_places(app, editing, texts),
    };
    let face = Button::new(&words)
        .kind(Kind::Outline)
        .size(Size::Sm)
        .after(&icons::CHEVRON_DOWN)
        .enabled(!editing.saving() && !editing.changed())
        .face(look);
    let homes: Vec<_> = app.places().map(|it| it.home()).collect();
    let choose = |it: &mut Editing, chosen: Option<_>| {
        (it.chosen, it.first) = (chosen, None);
        it.told.clear();
        it.fill();
    };
    let whole = editing.chosen.is_none();
    let every = MenuItem::new(texts.all_environments).key("all").checked(whole).close_on_select(false);
    let every = every.on_select(move |app: &mut App| {
        app.change_prices(|it| choose(it, whole.then(Default::default)));
    });
    let mut menu = Menu::new("price-places")
        .label(texts.prices_apply)
        .trigger(face)
        .placement(Placement::BottomStart)
        .open_state(&editing.menu, |app: &mut App| -> &mut MenuState {
            &mut app.spending.prices.get_or_insert_default().menu
        })
        .item(every)
        .separator();
    for (at, it) in app.places().enumerate() {
        let (home, homes, on) = (it.home(), homes.clone(), editing.is_chosen(&it.home()));
        let item =
            MenuItem::new(it.name(texts)).key(format!("place-{at}")).checked(on).close_on_select(false);
        let item = match editing.kept.get(&home) {
            Some(Ok(_)) => item,
            _ => item.shortcut(texts.unavailable),
        };
        menu = menu.item(item.on_select(move |app: &mut App| {
            app.change_prices(|it| {
                let mut next: std::collections::BTreeSet<_> =
                    homes.iter().filter(|home| it.is_chosen(home)).cloned().collect();
                if !next.remove(&home) {
                    next.insert(home.clone());
                }
                choose(it, (next.len() < homes.len()).then_some(next));
            });
        }));
    }
    menu.build(&look.theme.kit, layer)
}

fn table(app: &App, editing: &Editing, wrong: &BTreeMap<usize, Wrong>, look: &Look) -> El {
    let (t, texts) = (&look.theme.t, look.texts);
    let locked = editing.saving() || editing.failed();
    let head = |said: &str, wide: f32| {
        let said = text(said.to_owned()).font(font::SMALL_MEDIUM).color(t.foreground).truncate();
        row().w(0.0).grow(wide).px(8.0).center_y().child(said)
    };
    let add = Button::sign(&icons::PLUS, texts.add_price).kind(Kind::Ghost).size(Size::Xs).enabled(!locked);
    let add = row().w(LAST).px(8.0).center_y().child(add.build(look, App::add_price).key("add-price"));
    let rates = shared(RATES_WIDE).children(rate_names(texts).map(|it| head(it, RATE)));
    let heads = row()
        .key("heads")
        .w_full()
        .h(41.0)
        .border_sides([0.0, 0.0, 1.0, 0.0], t.border)
        .child(head(texts.model_id, MODEL))
        .child(shared(COUNTS_AS + RATES_WIDE).child(head(texts.map_to, COUNTS_AS)).child(rates))
        .child(add);
    let last = editing.rows.len().saturating_sub(1);
    let rows: Vec<_> = editing
        .rows
        .iter()
        .enumerate()
        .map(|(at, it)| {
            let line = line(it, wrong.get(&it.key).copied(), locked, look);
            if at < last { line.border_sides([0.0, 0.0, 1.0, 0.0], t.border) } else { line }
        })
        .collect();
    let none = rows.is_empty().then(|| {
        let known = editing.known().len();
        let asked = app.places().filter(|it| editing.is_chosen(&it.home())).count();
        let said = if known < asked { texts.prices_unknown } else { texts.no_prices };
        let said = text(said).font(font::SMALL).color(t.muted_foreground).wrap();
        row().key("none").w_full().py(32.0).justify_center().child(said)
    });
    let list = col().w_full().children(rows).children(none);
    let list = col().key("rows").w_full().max_h(MOST).scroll(rune::ScrollSpec::default()).child(list);
    col()
        .key("prices")
        .w_full()
        .radius(size::CONTROL_RADIUS)
        .border(1.0, t.border)
        .clip_rounded(size::CONTROL_RADIUS - 1.0)
        .role("table")
        .label(texts.own_prices)
        .child(heads)
        .child(list)
}

fn line(it: &Row, wrong: Option<Wrong>, locked: bool, look: &Look) -> El {
    let (t, texts, key) = (&look.theme.t, look.texts, it.key);
    let place = |el: El, wide: f32| col().w(0.0).grow(wide).px(8.0).child(el);
    let muted = |said: &str| text(said.to_owned()).font(font::SMALL).color(t.muted_foreground);
    let bad = wrong.filter(|it| *it != Wrong::Unfinished);
    let model = if it.new {
        let hint = texts.model_id;
        input(&it.model, (texts.new_model_id, hint), (key, Field::Model), locked, look)
            .key(model_key(key))
            .border(
                1.0,
                if bad.is_some() {
                    t.destructive.alpha(t.destructive.a * 0.48)
                } else {
                    look.theme.calm.edge
                },
            )
    } else {
        let ink = if it.reset { t.muted_foreground } else { t.foreground };
        let name = text(it.name().to_owned()).font(font::SMALL).color(ink).wrap_anywhere();
        if it.reset { name.strike(0, it.name().len(), None) } else { name }
    };
    let why = bad.map(|it| {
        let said = text(said(it, texts)).key("wrong").font(font::SMALL).color(t.destructive_foreground);
        said.wrap().mt(4.0).role("alert")
    });
    let first = col().w(0.0).grow(MODEL).px(8.0).child(model).children(why);
    let named = if it.name().is_empty() { texts.new_model } else { it.name() };
    let other = it.counts_as.written();
    let line = row().key(format!("price-{key}")).w_full().py(8.0).center_y();
    let line = line.hover(t.muted.alpha(t.muted.a * 0.5)).child(first);
    let line = if it.reset {
        line.child(place(muted(texts.price_goes_back), COUNTS_AS + RATES_WIDE))
    } else {
        let label = texts.map_model.replacen("{}", named, 1);
        let hint = if it.new { texts.optional } else { hint(&it.counts_as, texts.none_mapped, texts) };
        let field = input(&it.counts_as.text, (&label, hint), (key, Field::CountsAs), locked, look);
        let rates = shared(RATES_WIDE);
        let rates = if other.is_empty() {
            rates.children(self::rates(it, named, locked, look).map(|it| place(it, RATE)))
        } else {
            let said = texts.counted_as.replacen("{}", other, 1);
            rates.child(place(muted(&said).wrap_anywhere().w_full(), RATES_WIDE))
        };
        let field = place(field.key("counts-as"), COUNTS_AS);
        line.child(shared(COUNTS_AS + RATES_WIDE).center_y().child(field).child(rates))
    };
    let (glyph, help) = match (it.new, it.reset) {
        (true, _) => (&icons::X, texts.remove_row),
        (_, true) => (&icons::ROTATE_CCW, texts.undo_reset),
        _ => (&icons::ROTATE_CCW, texts.reset_price),
    };
    let away = Button::sign(glyph, help).kind(Kind::Ghost).size(Size::Xs).enabled(!locked);
    let away = away.build(look, move |app: &mut App| {
        app.change_prices(|editing| {
            editing.first = None;
            editing.told.clear();
            editing.rows.retain(|it| it.key != key || !it.new);
            if let Some(row) = editing.rows.iter_mut().find(|it| it.key == key) {
                row.reset = !row.reset;
            }
        });
    });
    line.child(col().w(LAST).px(8.0).child(away.key("away")))
}

fn hint(cell: &Cell, otherwise: &'static str, texts: &Texts) -> &'static str {
    if cell.mixed { texts.mixed } else { otherwise }
}

fn rates(it: &Row, named: &str, locked: bool, look: &Look) -> [El; RATES] {
    let (texts, names) = (look.texts, rate_names(look.texts));
    // Without any price of its own, the maker's counts.
    let kept = it.new || it.rates.iter().any(|it| !it.was.is_empty() || it.mixed);
    std::array::from_fn(|at| {
        let cell = &it.rates[at];
        let usual = match at {
            _ if !kept => texts.base_automatic,
            _ if at < super::NEEDED => "0.00",
            _ => texts.input_rate,
        };
        let label = texts.price_of.replacen("{}", names[at], 1).replacen("{}", named, 1);
        let field =
            input(&cell.text, (&label, hint(cell, usual, texts)), (it.key, Field::Rate(at)), locked, look);
        field.key(format!("rate-{at}"))
    })
}

fn input(
    written: &rune::TextEdit,
    (label, hint): (&str, &str),
    (key, of): (usize, Field),
    locked: bool,
    look: &Look,
) -> El {
    let style = if matches!(of, Field::Rate(_)) { NUMBER } else { font::SMALL };
    TextInput::new(written)
        .label(label)
        .placeholder(hint)
        .disabled(locked)
        .on_edit(move |app: &mut App| app.price_cell(key, of))
        .on_submit(|app: &mut App, _: &mut Tx| app.save_prices())
        .text_style(style)
        .width(None)
        .height(30.0)
        .build(&look.theme.kit)
        .radius(size::SMALL_ROW_RADIUS)
        .sunk(look)
}

fn said(wrong: Wrong, texts: &Texts) -> String {
    match wrong {
        Wrong::Nameless => texts.enter_model_id.to_owned(),
        Wrong::Twice => texts.model_has_price.to_owned(),
        Wrong::Itself => texts.map_to_other.to_owned(),
        Wrong::Round => texts.maps_round.to_owned(),
        Wrong::Missing(at) => texts.rate_missing.replacen("{}", rate_names(texts)[at], 1),
        Wrong::Number => texts.prices_not_negative.to_owned(),
        Wrong::Unfinished => String::new(),
    }
}
