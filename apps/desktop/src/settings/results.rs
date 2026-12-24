//! What the search of the settings found: the lines themselves by the page they are on, so that they are set right
//! there.

use crucible_kit::{Look, Texts};
use crucible_theme::{font, icons, size};
use rune::{El, Tx, col, icon, row, text};

use super::lines::ruled;
use super::search::{Found, Place, by_page, jump};
use crate::app::App;

pub fn count(app: &App, texts: &Texts) -> String {
    match by_page(app, texts).iter().map(Found::stops).sum() {
        0 => texts.no_settings.to_owned(),
        count => (texts.results_count)(count),
    }
}

pub fn none(look: &Look) -> El {
    let words = text(look.texts.no_settings).key("nothing").font(font::SMALL);
    let words = words.color(look.theme.t.muted_foreground).wrap();
    row().key("hits").w_full().px(10.0).py(24.0).justify_center().child(words)
}

/// `None` where nothing was found.
pub fn hits(app: &App, look: &Look, room: (f32, f32), layer: &mut Vec<El>) -> Option<El> {
    let found = by_page(app, look.texts);
    let stops: usize = found.iter().map(Found::stops).sum();
    let chosen = app.page_hit.min(stops.checked_sub(1)?);
    let mut at = 0;
    let groups = found.into_iter().map(|it| {
        let first = at;
        at += it.stops();
        group(app, it, (first, chosen), look, room, layer)
    });
    let groups: Vec<_> = groups.collect();
    Some(col().key("hits").w(room.0).gap(16.0).label(look.texts.search_settings).children(groups))
}

/// A page with what was found on it. `first` is the place of its first stop among all of them.
fn group(
    app: &App,
    found: Found,
    (first, chosen): (usize, usize),
    look: &Look,
    room: (f32, f32),
    layer: &mut Vec<El>,
) -> El {
    let page = found.page;
    // A line that is on the page right now is taken from there, with all that it does.
    let rows = found.lines.iter().any(is_row);
    let mut whole = rows.then(|| col().children(page.rows(app, look, room, layer)));
    let start = first + usize::from(found.whole);
    let lines = found.lines.into_iter().enumerate().map(|(at, place)| {
        let at = start + at;
        let line = place.line.as_deref().filter(|_| is_row(&place));
        let own = line.zip(whole.as_mut()).and_then(|(line, whole)| jump::take(whole, line));
        stop(own.unwrap_or_else(|| leading(&place, look)), at, at == chosen, place, look)
    });
    let lines = ruled(look, lines.collect());
    let head = heading(found.whole.then_some(first), page.name(look.texts), lines.len().div_ceil(2), look);
    let head = if found.whole && first == chosen { marked(head, look) } else { head };
    let head = head.on_press(move |app: &mut App| {
        app.stop_searching_settings();
        app.show_page(page);
    });
    let lines = (!lines.is_empty()).then(|| col().key("lines").w_full().children(lines));
    let head = row().key("head").w_full().px(8.0).child(head);
    col().key(format!("on-{page:?}")).w_full().gap(4.0).child(head).children(lines)
}

/// Whether it is one row of a page, and not a part of it or something behind it.
fn is_row(place: &Place) -> bool {
    place.line.as_ref().is_some_and(|it| it.contains("/rows/") && !it.starts_with("hosts/"))
}

/// The name of a page and how much was found there. It leads to the page.
fn heading(stop: Option<usize>, name: &str, count: usize, look: &Look) -> El {
    let t = &look.theme.t;
    let small = |words: String| text(words).font(font::SMALL_MEDIUM).color(t.muted_foreground);
    let counted = (count > 0).then(|| small(count.to_string()).opacity(0.7).key("count"));
    let sign = icon(&icons::CHEVRON_RIGHT, 14.0).color(t.muted_foreground).a11y_hidden();
    let label = if count > 0 { format!("{name}, {count}") } else { name.to_owned() };
    row()
        .key(stop.map_or_else(|| "page".to_owned(), |it| format!("hit-{it}")))
        .min_h(28.0)
        .px(8.0)
        .gap(6.0)
        .center_y()
        .radius(size::SMALL_RADIUS)
        .hover(t.foreground.alpha(0.05))
        .role("button")
        .label(label)
        .focusable(true)
        .focus_ring(2.0, -2.0, look.focus)
        .child(small(name.to_owned()).key("name").truncate().shrink())
        .children(counted)
        .child(sign)
}

/// A line that leads to what it names, because that is not there right now or more than a line.
fn leading(place: &Place, look: &Look) -> El {
    let t = &look.theme.t;
    let name = text(place.name.clone()).key("name").font(font::UI_MEDIUM).color(t.foreground);
    row()
        .key("leads")
        .w_full()
        .min_h(44.0)
        .px(16.0)
        .gap(12.0)
        .center_y()
        .child(name.truncate().w(0.0).grow(1.0))
        .child(icon(&icons::CHEVRON_RIGHT, 14.0).color(t.muted_foreground).a11y_hidden())
}

/// Something that was found. Beside what is set there, a press leads to where it is.
fn stop(line: El, at: usize, chosen: bool, place: Place, look: &Look) -> El {
    let it = row()
        .key(format!("hit-{at}"))
        .w_full()
        .radius(size::CONTROL_RADIUS)
        .hover(look.theme.t.foreground.alpha(0.03))
        .role("group")
        .label(place.name.clone())
        .child(line)
        .on_press(move |app: &mut App, tx: &mut Tx| app.go_to_setting(place.clone(), tx));
    if chosen { marked(it, look) } else { it }
}

/// Where Enter leads to.
fn marked(it: El, look: &Look) -> El {
    it.fill(look.theme.t.foreground.alpha(0.08)).a11y_selected(true)
}
