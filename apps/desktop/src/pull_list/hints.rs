//! What opens over a line of the list: what its lines are for, and its checks.

use crucible_diff::Kinds;
use crucible_kit::{Button, Kind, Look, Size, spinner};
use crucible_proto::{Check, Pull};
use crucible_theme::{font, icons, size};
use rune::{Cursor, Drag, El, ScrollSpec, TextStyle, Tx, col, row, text};
use rune_kit::{HoverCard, Placement, Popover};

use super::need::Need;
use super::order::outcome;
use super::quick::{Deed, Of, Peek, Place};
use super::row::check_sign;
use crate::app::App;
use crate::desk::panel::small;
use crate::pull_page::{Stand, ordered};
use crate::reason;
use crate::usage::grouped;

/// A kind of file, and the lines that came and went in it.
pub type Part = (&'static str, (u64, u64));

const HINT: TextStyle = TextStyle::new(12.0, 400.0).lh(16.5);
/// How high the words of a line are.
const WORDS: f32 = 16.5;
/// How high a line of the checks is with the gap below it, and how high all of them get.
const CHECK: f32 = 20.0;
const HIGHEST: f32 = 256.0;

fn lines_key(place: Place, of: Of) -> String {
    format!("lines-{place:?}-{}-{}", of.0, of.1).to_lowercase()
}

fn checks_key(of: Of) -> String {
    format!("checks-{}-{}", of.0, of.1)
}

/// Lets the number of changed lines say what they are for.
pub fn counted(lines: El, place: Place, of: Of, pull: &Pull) -> El {
    let pull = pull.clone();
    lines.key(lines_key(place, of)).on_hover_change(move |app: &mut App, inside, _: &mut Tx| {
        app.point_at_lines(place, &pull, of.0, inside);
    })
}

/// Lets what a line says of the checks list them.
pub fn listing(words: El, of: Of, said: &str, look: &Look) -> El {
    // Easier to hit than it looks.
    row()
        .key(checks_key(of))
        .h(size::TARGET)
        .my(-0.5 * (size::TARGET - WORDS))
        .min_w(size::TARGET)
        .mx(-0.5 * (size::TARGET - 14.0))
        .justify_center()
        .center_y()
        .radius(size::SMALL_RADIUS)
        .cursor(Cursor::Pointer)
        .role("button")
        .label(format!("{}: {said}", look.texts.checks))
        .focusable(true)
        .focus_ring(1.0, 1.0, look.focus)
        .child(words.a11y_hidden())
        .on_press(move |app: &mut App| app.peek_at_checks(of))
}

/// What can be done at once with the pull request of a line, while Shift is held.
pub fn deeds(app: &App, of: Of, pull: &Pull, look: &Look) -> Option<El> {
    let (texts, quick) = (look.texts, &app.pull_list.quick);
    let (all, busy) = (Deed::all(pull.state), quick.does(of) || quick.sweeps(of));
    // The button of the line itself says so then.
    let own = !quick.held && quick.merges(of) && Need::of(pull) == Some(Need::Merge);
    if own || all.is_empty() || !(quick.held || busy) {
        return None;
    }
    // A button that cannot be pressed would let go of the pointer that goes over the lines.
    let holds = quick.sweep.as_ref().is_some_and(|it| it.from == of);
    let queued = app.merges.waiting(of).is_some();
    let all = all.iter().filter(|it| !queued || **it != Deed::Queue);
    let buttons = all.map(|deed| {
        let deed = *deed;
        let (name, why, glyph) = match deed {
            Deed::Close => (texts.close, texts.close_at_once, &icons::GIT_PULL_REQUEST_CLOSED),
            Deed::Merge => (texts.merge, texts.merge_at_once, &icons::GIT_MERGE),
            Deed::Queue => (texts.queue_short, texts.queue_add, &icons::LIST_END),
            Deed::Ready => (texts.pull_ready, texts.ready_at_once, &icons::GIT_PULL_REQUEST_ARROW),
            Deed::Reopen => (texts.reopen, texts.reopen_at_once, &icons::GIT_PULL_REQUEST_ARROW),
        };
        let button = Button::new(name).size(Size::Xs).help(why).enabled(!busy || holds);
        let button = button.kind(if deed == Deed::Close { Kind::DestructiveOutline } else { Kind::Outline });
        let button = if busy {
            button.before(spinner(look, 12.0, look.theme.t.muted_foreground))
        } else {
            button.glyph(glyph).sign_size(12.0)
        };
        let button = button.build(look, move |app: &mut App| app.do_quickly(of, deed));
        let button = button.key(format!("{deed:?}").to_lowercase());
        if deed != Deed::Close {
            return button;
        }
        button.on_drag(move |app: &mut App, drag: &mut Drag, tx: &mut Tx| app.sweep(of, drag, tx))
    });
    let said = format!("{} #{}", texts.quick_actions, of.1);
    // Between the button of the line and these there is a little more room than between its parts.
    Some(row().key("deeds").h(36.0).ml(4.0).gap(4.0).center_y().role("group").label(said).children(buttons))
}

pub fn overlays(app: &App, look: &Look, layer: &mut Vec<El>) {
    let quick = &app.pull_list.quick;
    if let Some((place, of)) = quick.pointed {
        lines_hint(app, place, of, look, layer);
    }
    if let Some(peek) = &quick.peek {
        checks_card(app, peek, look, layer);
    }
}

fn lines_hint(app: &App, place: Place, of: Of, look: &Look, layer: &mut Vec<El>) {
    let page = app.pulls.viewing.filter(|it| *it == of).and_then(|_| app.viewed_pull());
    let pull = page.or_else(|| app.pull_list.pull(of.0, of.1));
    let (Some(pull), Some(kinds)) = (pull, app.pull_list.quick.kinds(of)) else { return };
    let ink = look.theme.t.foreground;
    let said = match kinds {
        Some(kinds) => split(&kinds, (pull.added, pull.removed), look),
        None => text(look.texts.loading_split).font(HINT).color(ink),
    };
    HoverCard::new("lines-hint")
        .anchor_key(lines_key(place, of))
        .placement(Placement::Bottom)
        .gutter(4.0)
        .min_width(0.0)
        .open(true)
        // A border takes room of its own in the reference.
        .child(row().px(9.0).py(5.0).child(said))
        .build_overlay(&look.theme.kit, layer);
}

/// The kinds of files that it changes, by their names.
pub fn parts(kinds: &Kinds, look: &Look) -> impl Iterator<Item = Part> {
    let texts = look.texts;
    let names = [texts.kind_code, texts.kind_tests, texts.kind_mocks, texts.kind_made, texts.kind_docs];
    names.into_iter().zip(*kinds).filter(|(_, lines)| *lines != (0, 0))
}

/// Three columns, each as wide as its widest words.
fn split(kinds: &Kinds, total: (u64, u64), look: &Look) -> El {
    let (theme, texts) = (&look.theme, look.texts);
    let rows: Vec<_> = parts(kinds, look).chain([(texts.lines_total, total)]).collect();
    let last = rows.len() - 1;
    let column = |key: &'static str, cell: &dyn Fn(&Part) -> El| {
        let cells = rows.iter().enumerate().map(|(at, it)| {
            let cell = cell(it).key(format!("cell-{at}"));
            // The sum stands below a line.
            if at == last { cell.mt(5.0) } else { cell }
        });
        col().key(key).gap(4.0).children(cells)
    };
    let count = |sign: &str, lines: u64, color| {
        text(format!("{sign}{}", grouped(lines, texts))).font(HINT.mono()).color(color)
    };
    let columns = row()
        .gap(16.0)
        .child(column("names", &|it| text(it.0).font(HINT).color(theme.t.foreground)))
        .child(column("added", &|it| count("+", it.1.0, theme.added)).items_end())
        .child(column("removed", &|it| count("-", it.1.1, theme.diff_dots.1)).items_end());
    let above = last as f32 * (16.5 + 4.0);
    let line = row().absolute(0.0, above).w_full().h(1.0).fill(theme.t.border);
    col().key("split").py(2.0).child(col().child(columns).child(line))
}

fn checks_card(app: &App, peek: &Peek, look: &Look, layer: &mut Vec<El>) {
    let (t, texts, of) = (&look.theme.t, look.texts, peek.of);
    let pull = app.pull_list.pull(of.0, of.1);
    let Some(state) = pull.and_then(|it| outcome(it.checks)) else { return };
    let title = text(check_sign(look, state).2).key("title").font(font::UI_MEDIUM).color(t.foreground);
    let note = |said: String| small(said, t.muted_foreground).key("note").wrap();
    let card = col().key("checks-peek").w_full().gap(8.0).child(title);
    let card = match &peek.detail {
        None => card.child(note(texts.loading_checks.into())),
        Some(Err(failure)) => card.child(note(reason::said(failure, texts))),
        Some(Ok(detail)) if detail.checks.is_empty() => card.child(note(texts.checks_none_said.into())),
        Some(Ok(detail)) => {
            let all = ordered(&detail.checks);
            let open = all.iter().filter(|it| !Stand::of(it).is_done()).count();
            let cuts = open > 0 && open < all.len();
            let shown = if cuts && !peek.all { open } else { all.len() };
            let high = (shown as f32 * CHECK - 4.0).min(HIGHEST);
            let lines = all[..shown].iter().enumerate().map(|(at, it)| check(at, it, of, look));
            let list = col().w_full().gap(4.0).role("list").label(texts.checks).children(lines);
            let list = col().key("list").w_full().h(high).scroll(ScrollSpec::default()).child(list);
            let more = cuts.then(|| {
                let said = if peek.all { texts.show_less } else { texts.show_all };
                let more = Button::new(said).kind(Kind::Ghost).size(Size::Xs);
                let more = more.build(look, |app: &mut App| {
                    if let Some(peek) = &mut app.pull_list.quick.peek {
                        peek.all = !peek.all;
                    }
                });
                row().key("more").mt(-8.0).child(more.expanded(peek.all))
            });
            card.child(list).children(more)
        }
    };
    Popover::new("checks-peek-card")
        .anchor_key(checks_key(of))
        .exclude_anchor_press(true)
        .label(texts.checks)
        .open(true)
        .placement(Placement::BottomStart)
        .gutter(4.0)
        .padding(17.0)
        .width(320.0)
        .on_close(|app: &mut App| app.pull_list.quick.peek = None)
        .child(card)
        .build_overlay(&look.theme.kit, layer);
}

fn check(at: usize, it: &Check, of: Of, look: &Look) -> El {
    let (t, texts, stand, name) = (&look.theme.t, look.texts, Stand::of(it), it.name.clone());
    let details = row()
        .key("details")
        .h(size::TARGET)
        .my(-0.5 * (size::TARGET - 16.0))
        .center_y()
        .cursor(Cursor::Pointer)
        .role("button")
        .label(format!("{}: {name}", texts.details))
        .focusable(true)
        .focus_ring(1.0, 1.0, look.focus)
        .child(small(texts.details, t.primary))
        .on_press({
            let name = name.clone();
            move |app: &mut App| {
                app.pull_list.quick.peek = None;
                app.visit_pull(of.0, of.1);
                app.show_check(name.clone());
            }
        });
    row()
        .key(format!("check-{at}"))
        .w_full()
        .h(16.0)
        .gap(8.0)
        .center_y()
        .role("listitem")
        .child(stand.sign(look))
        .child(small(name.clone(), t.foreground).key("name").truncate().w(0.0).grow(1.0).help(name))
        .child(small(stand.words(look), t.muted_foreground).key("stand"))
        .child(details)
}
