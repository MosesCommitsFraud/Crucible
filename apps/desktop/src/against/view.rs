//! The branches beside the menu of the changes: which one is compared to which, and the list to choose another.

use crucible_kit::{Button, KeepsFocus, Kind, Look, Size};
use crucible_theme::{font, icons, size};
use rune::{Color, Cursor, El, Key, KeyEvent, ScrollSpec, TextStyle, Tx, col, el, icon, row, text};
use rune_kit::{Placement, Popover, Switch, TextInput};

use super::{Ref, SEARCH};
use crate::app::App;
use crate::choice::search;

const WIDE: f32 = 288.0;
/// The sign before a name, and the switch after it.
const SIGN: f32 = 16.0;
const SERVER: f32 = 32.0;
/// More lines than this nobody looks through. The search finds the rest.
const MOST: usize = 100;

/// `None` where nothing is compared to a branch. `shared` says that a repository is chosen beside it.
pub fn bar(app: &App, look: &Look, shared: bool, layer: &mut Vec<El>) -> Option<El> {
    let (t, texts) = (&look.theme.t, look.texts);
    if app.review.source() != &crucible_diff::Source::Thread {
        return None;
    }
    let found = app.compared()?;
    let head = found.head.as_deref().unwrap_or("HEAD");
    let chosen = app.against().map(String::as_str);
    let base = found.base.as_deref().or(chosen).unwrap_or(texts.base_automatic);
    let both = format!("{head} → {base}");
    let ink = t.muted_foreground;
    // Too narrow for both, the target stays readable. The other one is the thread's own branch.
    let head = if app.review.names_both() {
        head_and_arrow(head, ink)
    } else {
        text(texts.against).key("head").font(font::SMALL).color(ink)
    };
    let head = head.help(both);
    let trigger = Button::new(base)
        .kind(Kind::GhostMuted)
        .size(Size::Xs)
        .after(&icons::CHEVRON_DOWN)
        .face(look)
        .min_w(36.0)
        .shrink()
        .max_w(192.0)
        .label(texts.change_base.replacen("{}", base, 1))
        .expanded(app.against.choosing.is_some())
        .on_press(App::toggle_against);
    let mut popover = Popover::new("against")
        .trigger(trigger)
        .label(texts.search_refs.trim_end_matches('.'))
        .open(app.against.choosing.is_some())
        .placement(Placement::BottomStart)
        .boundary(crate::view::BELOW_BAR)
        .padding(0.0)
        .width(WIDE)
        .on_key(App::against_key)
        .on_close(|app: &mut App| app.against.choosing = None);
    if app.against.choosing.is_some() {
        popover = popover.child(list(app, look));
    }
    Some(
        row()
            .key("against")
            .min_w(0.0)
            .shrink()
            .gap(8.0)
            .center_y()
            .children((!shared || !app.review.names_neither()).then_some(head))
            .child(popover.build(&look.theme.kit, layer).min_w(36.0).shrink()),
    )
}

pub(crate) fn head_and_arrow(head: &str, ink: Color) -> El {
    row()
        .key("head")
        .min_w(48.0)
        .shrink()
        .gap(8.0)
        .center_y()
        .child(text(head.to_owned()).font(font::SMALL).color(ink).truncate().min_w(0.0).shrink().max_w(192.0))
        .child(icon(&icons::ARROW_RIGHT, 14.0).color(ink).opacity(0.7).a11y_hidden())
}

fn list(app: &App, look: &Look) -> El {
    let (t, texts) = (&look.theme.t, look.texts);
    let Some(shown) = &app.against.choosing else { return el() };
    let label = texts.search_refs.trim_end_matches('.');
    let field = TextInput::new(&shown.search)
        .label(label)
        .placeholder(texts.search_refs)
        .on_edit(|app: &mut App| &mut app.against.choosing.get_or_insert_default().search)
        .on_key_preview(App::against_key);
    let small = TextStyle::new(10.0, 500.0).lh(14.0);
    let name = |words: &str| text(words.to_uppercase()).font(small).color(t.muted_foreground);
    let head = row()
        .key("columns")
        .w_full()
        .pl(12.0 + SIGN + 8.0)
        .pr(12.0)
        .pt(8.0)
        .pb(6.0)
        .center_y()
        .border_sides([0.0, 0.0, 1.0, 0.0], t.border.alpha(t.border.a * 0.7))
        .child(name(texts.base_branch).grow(1.0))
        .child(name(texts.base_remote));
    let refs = app.refs();
    let automatic = app.offers_automatic();
    let none = (refs.is_empty() && !automatic).then(|| {
        let said = text(texts.no_such_ref).font(font::UI).color(t.muted_foreground);
        row().key("none").w_full().padding(8.0).justify_center().child(said)
    });
    let chosen = app.against().map(String::as_str);
    let mut lines = Vec::new();
    if automatic {
        let name = texts.base_automatic;
        lines.push(line(app, 0, name, chosen.is_none(), look));
    }
    let first = lines.len();
    for (at, it) in refs.iter().take(MOST).enumerate() {
        let on = chosen.is_some() && (chosen == it.here.as_deref() || chosen == it.there.as_deref());
        lines.push(line(app, first + at, &it.label, on, look).children(server(it, chosen, look)));
    }
    let list = col()
        .key("list")
        .w_full()
        .max_h(256.0)
        .min_h(0.0)
        .shrink()
        .padding(if none.is_some() { 0.0 } else { 4.0 })
        .role("listbox")
        .label(label)
        .scroll(ScrollSpec::default())
        .children(lines);
    col()
        .w_full()
        .min_h(0.0)
        .shrink()
        .child(search(field, SEARCH, true, look).px(12.0).pt(9.0))
        .child(head)
        .children(none)
        .child(list)
}

fn line(app: &App, at: usize, name: &str, chosen: bool, look: &Look) -> El {
    let t = &look.theme.t;
    let pointed = app.against.choosing.as_ref().is_some_and(|it| it.line == at);
    let tick = chosen.then(|| icon(&icons::CHECK, SIGN).color(t.foreground).a11y_hidden());
    let line = row()
        .key(line_key(at))
        .w_full()
        .h(size::STEP)
        .px(8.0)
        .gap(8.0)
        .center_y()
        .radius(4.0)
        .hover(t.foreground.alpha(0.09))
        .cursor(Cursor::Pointer)
        .role("option")
        .label(name.to_owned())
        .a11y_selected(chosen)
        .keeps_focus()
        .on_press(move |app: &mut App| app.take_ref(at))
        .child(row().w(SIGN).children(tick))
        .child(
            text(name.to_owned()).font(font::UI).color(t.foreground).truncate().min_w(0.0).shrink().grow(1.0),
        );
    if pointed { line.fill(t.foreground.alpha(0.09)) } else { line }
}

/// Whether what the server has is meant: a switch where there are both, else only a sign.
fn server(it: &Ref, chosen: Option<&str>, look: &Look) -> Option<El> {
    let (t, texts) = (&look.theme.t, look.texts);
    let there = it.there.clone()?;
    let place = row().key("server").w(SERVER).justify_end().center_y();
    let Some(here) = it.here.clone() else {
        let sign = icon(&icons::CHECK, 12.0).color(t.muted_foreground);
        return Some(
            place.help(texts.base_remote_only).role("img").label(texts.base_remote_only).child(sign),
        );
    };
    let on = chosen == Some(there.as_str());
    let switch = Switch::new(on)
        .key("switch")
        .label(texts.base_use_remote.replacen("{}", &it.label, 1))
        .hide_label()
        .on_toggle(move |app: &mut App| {
            app.compare_with(Some(if on { here.clone() } else { there.clone() }));
        })
        .build(&look.theme.kit)
        .min_h(size::TARGET);
    Some(place.child(switch))
}

fn line_key(line: usize) -> String {
    format!("ref-{line}")
}

impl App {
    fn against_key(&mut self, key: &KeyEvent, tx: &mut Tx) -> bool {
        let last = (self.refs().len().min(MOST) + usize::from(self.offers_automatic())).saturating_sub(1);
        let Some(shown) = &mut self.against.choosing else { return false };
        // A search may have fewer lines than the one before.
        shown.line = shown.line.min(last);
        let line = shown.line;
        match key.key {
            Key::Escape => self.against.choosing = None,
            Key::Up | Key::Down => {
                shown.line = if key.key == Key::Up { line.saturating_sub(1) } else { (line + 1).min(last) };
                tx.scroll_into_view(line_key(shown.line));
            }
            Key::Enter => self.take_ref(line),
            _ => return false,
        }
        true
    }
}
