//! The part of the dialog that searches, with the measures of DevBench, see THIRD_PARTY_NOTICES.md.

use crucible_kit::{Button, Kind, Look, Size, spinner, well};
use crucible_theme::{font, icons, size};
use rune::{Color, El, Key, KeyEvent, SurfaceFit, TextEdit, Tx, col, el, icon, row, text};
use rune_kit::TextInput;

use super::market::{Extension, Sort};
use super::{ICON, Search};
use crate::app::App;
use crate::confirm::Confirm;
use crate::settings::Pick;
use crate::usage::count;

/// The field has the keyboard when the dialog opens.
pub const FIELD: &str = "theme-search";
const OFTEN: [&str; 4] = ["Dracula", "Catppuccin", "Nord", "Tokyo Night"];
const SORT: &str = "theme-sort";
/// Below this the parts of a line stand below each other, and the cards too.
const NARROW: f32 = 560.0;

pub fn section(app: &App, search: &Search, look: &Look, room: f32, layer: &mut Vec<El>) -> El {
    let (t, texts) = (&look.theme.t, look.texts);
    let title = text(texts.search_market).font(font::UI_MEDIUM).color(t.foreground).role("heading");
    let about = text(texts.search_market_detail).font(font::SMALL).color(t.muted_foreground).wrap();
    let busy = search.searching;
    let waiting = (busy && search.found.is_none()).then(|| {
        row()
            .key("waiting")
            .w_full()
            .min_h(80.0)
            .gap(8.0)
            .center()
            .child(spinner(look, 16.0, t.muted_foreground))
            .child(text(texts.searching_themes).font(font::UI).color(t.muted_foreground))
    });
    let offers = waiting.is_none().then(|| offers(app, search, look, room, layer));
    let fault = search.fault.as_ref().map(|it| fault(&it.said(texts), look));
    let found = search.found.as_ref().map(|it| match it.as_slice() {
        [] => nothing(look),
        found => cards(app, search, found, look, room),
    });
    let status = match &search.found {
        _ if busy => texts.searching_themes.to_owned(),
        Some(found) if found.len() == 1 => texts.theme_found.to_owned(),
        Some(found) => texts.themes_found.replace("{}", &found.len().to_string()),
        None => String::new(),
    };
    col()
        .key("market")
        .w_full()
        .gap(12.0)
        .child(col().w_full().gap(2.0).child(title).child(about))
        .child(field(search, look))
        .children(offers)
        .child(el().key("status").absolute(0.0, 0.0).size(1.0, 1.0).role("status").label(status))
        .children(fault)
        .children(waiting)
        .children(found)
}

fn field(search: &Search, look: &Look) -> El {
    let (theme, t, texts) = (&look.theme, &look.theme.t, look.texts);
    let field = TextInput::new(&search.words)
        .plain()
        .text_style(font::UI)
        .label(texts.search_market_field)
        .placeholder(texts.search_themes)
        .width(None)
        .on_edit_opt(|app: &mut App| app.themes.adding.as_mut().map(|it| &mut it.search.words))
        .on_change(|app: &mut App, tx| app.write_theme_search(tx))
        .on_key_preview(|app: &mut App, key: &KeyEvent, tx: &mut Tx| match key.key {
            Key::Escape => {
                let Some((search, _)) = app.searching().filter(|it| !it.0.words.text.is_empty()) else {
                    return false;
                };
                search.words = TextEdit::default();
                search.write(tx);
                true
            }
            Key::Enter => {
                app.search_themes_now();
                true
            }
            _ => false,
        })
        .build(&theme.kit)
        .key(FIELD);
    let ink = t.foreground.alpha(t.foreground.a * 0.8);
    let sign = if search.searching {
        spinner(look, 16.0, ink)
    } else {
        icon(&icons::SEARCH, 16.0).color(ink).a11y_hidden()
    };
    well(look)
        .key("field")
        .w_full()
        .h(36.0)
        .pl(11.0)
        .focus_within_ring(3.0, 0.0, t.ring.alpha(t.ring.a * 0.24))
        .child(sign)
        .child(row().key("text").grow(1.0).min_w(0.0).ml(-4.0).child(field))
}

/// Words many look for, and the order of what was found.
fn offers(app: &App, search: &Search, look: &Look, room: f32, layer: &mut Vec<El>) -> El {
    let (t, texts) = (&look.theme.t, look.texts);
    let free = search.installing.is_none();
    let small = |said| text(said).font(font::SMALL).color(t.muted_foreground);
    let often = OFTEN.map(|it| {
        Button::new(it)
            .kind(Kind::Ghost)
            .size(Size::Xs)
            .enabled(free)
            .build(look, move |app: &mut App, tx: &mut Tx| app.suggest_themes(it, tx))
            .key(it)
    });
    let often =
        row().key("often").gap(6.0).center_y().flex_wrap().child(small(texts.often_searched)).children(often);
    let sort = search.found.as_ref().filter(|it| !it.is_empty()).map(|_| {
        let choices = [texts.most_loaded, texts.best_rated, texts.newest, texts.most_fitting];
        let chosen = Sort::ALL.iter().position(|it| *it == search.sort);
        let pick = Pick {
            key: SORT,
            name: texts.sort_themes,
            detail: None,
            choices: &choices,
            chosen,
            usual: 0,
            wide: 160.0,
            picture: None,
        };
        let field = pick.field(app, look, layer, |app: &mut App, at, _: &mut Tx| app.sort_themes(at));
        row().key("sort").gap(8.0).center_y().justify_end().child(small(texts.sort)).child(field)
    });
    let line = if room < NARROW { col().gap(8.0) } else { row().gap(8.0).center_y().justify_between() };
    line.key("offers").w_full().child(often).children(sort)
}

/// What went wrong, in the same box as with files.
pub fn fault(said: &str, look: &Look) -> El {
    let t = &look.theme.t;
    row()
        .w_full()
        .px(14.0)
        .py(12.0)
        .radius(size::CARD_RADIUS)
        .fill(t.destructive_surface)
        .border(1.0, t.destructive.alpha(t.destructive.a * 0.32))
        .role("alert")
        .child(text(said.to_owned()).font(font::UI).color(t.destructive_foreground).wrap().wrap_anywhere())
}

fn nothing(look: &Look) -> El {
    let (t, texts) = (&look.theme.t, look.texts);
    col()
        .key("nothing")
        .w_full()
        .min_h(160.0)
        .gap(4.0)
        .center()
        .radius(size::DIALOG_RADIUS)
        .border(1.0, t.border)
        .border_dash(3.0, 3.0)
        .child(text(texts.no_themes_found).font(font::UI_MEDIUM).color(t.foreground))
        .child(text(texts.search_broader).font(font::SMALL).color(t.muted_foreground))
}

fn cards(app: &App, search: &Search, found: &[Extension], look: &Look, room: f32) -> El {
    let columns = if room < NARROW { 1 } else { 2 };
    let rows = found.chunks(columns).enumerate().map(|(at, line)| {
        let cards = line.iter().map(|it| card(app, search, it, look).w(0.0).grow(1.0));
        let rest = (line.len()..columns).map(|_| el().w(0.0).grow(1.0));
        row().key(format!("row-{at}")).w_full().gap(8.0).children(cards.chain(rest))
    });
    col().key("found").w_full().gap(8.0).children(rows)
}

fn card(app: &App, search: &Search, it: &Extension, look: &Look) -> El {
    let (t, texts) = (&look.theme.t, look.texts);
    let share = |it: Color, share: f32| it.alpha(it.a * share);
    let small = |said: String| text(said).font(font::SMALL).color(t.muted_foreground);
    let picture = row().key("picture").size(ICON, ICON);
    let picture = match search.icons.get(&it.id).filter(|it| it.is_ready() && it.error().is_none()) {
        Some(image) => {
            picture.clip_rounded(size::CONTROL_RADIUS).pixels_fit(image.pixels(), SurfaceFit::Fill)
        }
        None => picture
            .radius(size::CONTROL_RADIUS)
            .fill(t.muted)
            .center()
            .child(icon(&icons::PALETTE, 16.0).color(t.muted_foreground)),
    };
    let loads = if it.downloads == 1 { texts.one_download } else { texts.downloads };
    let loads = loads.replace("{}", &count(it.downloads, texts));
    let words = col()
        .key("words")
        .grow(1.0)
        .min_w(0.0)
        .child(text(it.name.clone()).font(font::UI_MEDIUM).color(t.foreground).truncate())
        .child(small(format!("{} · {loads}", it.publisher)).truncate());
    let about = if it.about.is_empty() { texts.theme_of_others.to_owned() } else { it.about.clone() };
    let there =
        app.themes.own.iter().any(|own| {
            own.theme.collection.as_ref().is_some_and(|collection| collection.id == it.collection())
        });
    let source = it.source.clone().map(|url| {
        Button::sign(&icons::EXTERNAL_LINK, &texts.source_of.replace("{}", &it.name))
            .kind(Kind::GhostMuted)
            .size(Size::Xs)
            .build(look, move |_: &mut App, tx: &mut Tx| drop(tx.open_url(&url)))
            .key("source")
    });
    let busy = search.is_installing(&it.id);
    let (said, named) = match (there, busy) {
        (false, false) => (texts.install, texts.install_named),
        (false, true) => (texts.installing, texts.installing_named),
        (true, false) => (texts.update, texts.update_named),
        (true, true) => (texts.updating, texts.updating_named),
    };
    let glyph = if there { &icons::REFRESH } else { &icons::PACKAGE_PLUS };
    let extension = it.clone();
    let named = named.replace("{}", &it.name);
    let install = Button::new(said)
        .said(&named)
        .kind(Kind::Outline)
        .size(Size::Xs)
        .enabled(search.installing.is_none());
    let install = match busy {
        true => install.before(spinner(look, 14.0, t.muted_foreground)),
        false => install.glyph(glyph),
    };
    let install =
        install.build(look, move |app: &mut App| app.install_themes(extension.clone(), false)).key("install");
    col()
        .key(it.id.clone())
        .padding(12.0)
        .gap(12.0)
        .radius(size::CARD_RADIUS)
        .fill(share(t.card, 0.6))
        .border(1.0, share(t.border, 0.7))
        .hover_fill(share(t.accent, 0.2))
        .child(row().w_full().gap(12.0).child(picture.a11y_hidden()).child(words))
        .child(small(about).key("about").min_h(32.0).wrap().max_lines(2))
        .child(
            row()
                .key("foot")
                .w_full()
                .h(24.0)
                .center_y()
                .justify_between()
                .child(row().children(source))
                .child(install),
        )
}

/// Asks before what the user may have changed is lost. It comes after the dialog, so that it lies above it.
pub fn question(search: &Search, look: &Look, layer: &mut Vec<El>) {
    let (texts, Some(it)) = (look.texts, &search.updating) else { return };
    Confirm {
        key: "update-themes",
        title: &texts.update_themes_asked.replace("{}", &it.name),
        why: texts.update_themes_why,
        lines: Vec::new(),
        cancel: (texts.cancel, |app: &mut App| {
            if let Some((search, _)) = app.searching() {
                search.updating = None;
            }
        }),
        act: Some((texts.update_theme, |app: &mut App| {
            if let Some(it) = app.searching().and_then(|it| it.0.updating.take()) {
                app.install_themes(it, true);
            }
        })),
        harmless: true,
    }
    .show(look, layer);
}

/// Between the search and the files.
pub fn or_a_file(look: &Look) -> El {
    let (t, texts) = (&look.theme.t, look.texts);
    let style = font::TINY.tracking(0.55);
    let line = || el().h(1.0).grow(1.0).fill(t.border);
    let words = text(texts.or_import_a_file.to_uppercase()).font(style).color(t.muted_foreground);
    row().key("or").w_full().gap(12.0).center_y().child(line()).child(words).child(line()).a11y_hidden()
}
