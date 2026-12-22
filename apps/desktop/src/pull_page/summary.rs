//! The first tab: who reviews it, what it says, how its checks went, and what was said about it.

use crucible_kit::{Button, Kind, Look, Size};
use crucible_proto::{Check, Pull, PullDetail};
use crucible_theme::{font, icons};
use rune::{Cursor, El, Icon, Tx, col, icon, row, spacer, text};
use rune_kit::{Menu, MenuItem, Placement};

use super::remarks::{self, Said};
use super::{SIDE, Stand, actions, asks, ordered, people, quiet, scrolls, small};
use crate::app::App;
use crate::pulls::{Field, Start};
use crate::views::GAP;

/// How many comments are shown at first, and with each press more.
const SHOWN: usize = 10;
const DESCRIPTION: &str = "description";
const CHECKS: &str = "checks";
const COMMENTS: &str = "comments";

pub fn summary(app: &App, pull: &Pull, detail: &PullDetail, look: &Look, layer: &mut Vec<El>) -> El {
    let about = col()
        .key("about")
        .w_full()
        .px(SIDE)
        .pt(10.0)
        .pb(4.0)
        .gap(8.0)
        .children(people::rows(app, pull, detail, look, layer));
    let checks = checks(app, detail, look);
    let parts = [about, description(app, detail, look), checks, comments(app, detail, look, layer)];
    scrolls("summary", parts)
}

/// A part that folds, under a head that stays in sight.
fn section(
    app: &App,
    part: &'static str,
    at_first: bool,
    name: &str,
    look: &Look,
    acts: Vec<El>,
    body: impl FnOnce() -> Vec<El>,
) -> El {
    let muted = look.theme.t.muted_foreground;
    let open = app.pulls.is_open(part, at_first);
    let arrow = if open { &icons::CHEVRON_DOWN } else { &icons::CHEVRON_RIGHT };
    let arrow = icon(arrow, 14.0).color(muted.alpha(muted.a * 0.6)).a11y_hidden();
    let words = text(name.to_owned()).key("name").font(font::SMALL_MEDIUM).color(muted);
    let turn = row()
        .key("turn")
        .h_full()
        .grow(1.0)
        .min_w(0.0)
        .pl(SIDE)
        .gap(6.0)
        .center_y()
        .cursor(Cursor::Pointer)
        .role("button")
        .label(name.to_owned())
        .expanded(open)
        .focusable(true)
        .focus_ring(2.0, -2.0, look.focus)
        .child(words)
        .child(arrow)
        .on_press(move |app: &mut App| app.pulls.turn(part));
    let head = row()
        .key("head")
        .w_full()
        .h(40.0)
        .pr(SIDE)
        .gap(4.0)
        .center_y()
        .sticky_top(0.0)
        .fill(look.theme.card)
        .hover_group()
        .child(turn)
        .children(acts);
    let body = open.then(|| col().key("body").w_full().px(SIDE).pb(SIDE).children(body()));
    col().key(part).w_full().child(head).children(body)
}

fn description(app: &App, detail: &PullDetail, look: &Look) -> El {
    let texts = look.texts;
    let writing = remarks::is_writing(app, &Field::Body);
    let now = detail.body.clone();
    let edit = (detail.can.edit && !writing).then(|| {
        remarks::pencil(look, texts.edit_description, move |app: &mut App, tx: &mut Tx| {
            if !app.pulls.is_open(DESCRIPTION, true) {
                app.pulls.turn(DESCRIPTION);
            }
            remarks::write(app, Field::Body, &now, tx);
        })
    });
    section(app, DESCRIPTION, true, texts.pull_body, look, edit.into_iter().collect(), || {
        if writing {
            return vec![remarks::editor(app, look, texts.edit_description, texts.describe_pull)];
        }
        let said = detail.body.trim();
        let said = if said.is_empty() { format!("_{}_", texts.pull_no_description) } else { said.to_owned() };
        vec![col().w_full().min_h(24.0).child(remarks::body(app, "description", &said, look))]
    })
}

fn checks(app: &App, detail: &PullDetail, look: &Look) -> El {
    let texts = look.texts;
    let checks = ordered(&detail.checks);
    section(app, CHECKS, false, texts.checks, look, Vec::new(), || {
        if checks.is_empty() {
            return vec![small(texts.checks_none_said, look.theme.t.muted_foreground)];
        }
        checks.into_iter().enumerate().map(|(at, it)| check(app, at, it, look)).collect()
    })
}

fn check(app: &App, at: usize, it: &Check, look: &Look) -> El {
    let (t, stand) = (&look.theme.t, Stand::of(it));
    let name = it.name.clone();
    let show = row()
        .key("show")
        .grow(1.0)
        .min_w(0.0)
        .min_h(36.0)
        .px(8.0)
        .py(8.0)
        .gap(8.0)
        .center_y()
        .cursor(Cursor::Pointer)
        .role("button")
        .label(format!("{}: {}", it.name, stand.words(look)))
        .radius(6.0)
        .focusable(true)
        .focus_ring(2.0, -2.0, look.focus)
        .child(stand.sign(look))
        .child(small(it.name.clone(), t.foreground).key("name").truncate().shrink())
        .child(spacer())
        .child(small(stand.words(look), t.muted_foreground).key("stand"))
        .on_press(move |app: &mut App| app.show_check(name.clone()));
    let fix = stand.failed().then(|| {
        let (it, busy) = (it.clone(), app.pulls.starting.is_some());
        let fix = quiet(look.texts.fix_it, &icons::HAMMER).enabled(!busy);
        fix.build(look, move |app: &mut App, tx: &mut Tx| {
            app.hand_pull_over(Start::Work, |about| asks::check(about, &it, None), tx);
        })
        .key("fix")
    });
    row()
        .key(format!("check-{at}"))
        .w_full()
        .pr(4.0)
        .gap(8.0)
        .center_y()
        .radius(6.0)
        .hover(t.foreground.alpha(0.06))
        .child(show)
        .children(fix)
}

/// The menu for which comments are shown.
fn filter(app: &App, hidden: usize, look: &Look, layer: &mut Vec<El>) -> El {
    let texts = look.texts;
    let state = &app.pulls.menus[actions::SHOWN];
    let words = if hidden > 0 { (texts.hidden)(hidden) } else { texts.filter_name.to_owned() };
    let face = quiet(&words, &icons::LIST_FILTER).kind(Kind::GhostMuted).on(state.is_open()).face(look);
    let item = |name: &'static str, key: &str, on: bool, turn: fn(&mut App)| {
        MenuItem::new(name).key(key.to_owned()).checked(on).close_on_select(false).on_select(turn)
    };
    Menu::new("pull-comments")
        .label(texts.filter_comments)
        .trigger(face)
        .gutter(GAP)
        .placement(Placement::BottomEnd)
        .open_state(state, |app: &mut App| &mut app.pulls.menus[actions::SHOWN])
        .group_label(texts.show_name)
        .item(item(texts.bot_comments, "bots", !app.pulls.no_bots, |app| {
            app.pulls.no_bots = !app.pulls.no_bots;
        }))
        .item(item(texts.settled_comments, "settled", !app.pulls.no_settled, |app| {
            app.pulls.no_settled = !app.pulls.no_settled;
        }))
        .build(&look.theme.kit, layer)
}

fn order_words(oldest: bool, look: &Look) -> &'static str {
    if oldest { look.texts.oldest_first } else { look.texts.newest_first }
}

/// How wide the button for the order gets with its words.
pub fn order_wide(oldest: bool, look: &Look) -> f32 {
    rune::text::measure(order_words(oldest, look), &[], font::SMALL_MEDIUM, None).0 + 31.0
}

/// The button that turns an order around. Without a name only its sign is seen.
pub fn order(oldest: bool, named: bool, said: [&str; 2], look: &Look, turn: fn(&mut App)) -> El {
    let said = said[usize::from(oldest)];
    let turned = if named {
        quiet(order_words(oldest, look), &icons::ARROW_DOWN_UP).said(said)
    } else {
        Button::sign(&icons::ARROW_DOWN_UP, said).sign_size(12.0).size(Size::Xs)
    };
    let turned = turned.kind(Kind::GhostMuted);
    turned.build(look, turn).key("order")
}

fn comments(app: &App, detail: &PullDetail, look: &Look, layer: &mut Vec<El>) -> El {
    let texts = look.texts;
    let all = Said::all(detail);
    let count = all.len();
    let mut shown: Vec<_> =
        all.into_iter().filter(|it| it.is_shown(!app.pulls.no_bots, !app.pulls.no_settled)).collect();
    let hidden = count - shown.len();
    let name = format!("{} ({count})", texts.comments_name);
    let acts = if count == 0 {
        Vec::new()
    } else {
        let said = [texts.show_oldest_comments, texts.show_newest_comments];
        let order = order(app.pulls.oldest, true, said, look, |app| app.pulls.oldest = !app.pulls.oldest);
        vec![filter(app, hidden, look, layer), order]
    };
    section(app, COMMENTS, true, &name, look, acts, || {
        let muted = look.theme.t.muted_foreground;
        if shown.is_empty() {
            return vec![small(
                match count {
                    0 => texts.no_comments.to_owned(),
                    1 => texts.only_comment_hidden.to_owned(),
                    _ => (texts.comments_hidden)(count),
                },
                muted,
            )];
        }
        let most = SHOWN * (app.pulls.further + 1);
        let older = shown.len().saturating_sub(most);
        shown.truncate(most);
        let more = older_ones(app, older, look);
        let mut rows: Vec<El> = shown.iter().map(|it| it.draw(app, look, layer)).collect();
        if app.pulls.oldest {
            rows.reverse();
        }
        let list = col().key("list").w_full().gap(12.0);
        vec![if app.pulls.oldest {
            list.children(more).children(rows)
        } else {
            list.children(rows).children(more)
        }]
    })
}

fn older_ones(app: &App, older: usize, look: &Look) -> Option<El> {
    let texts = look.texts;
    let show = (older > 0).then(|| {
        let some = older.min(SHOWN);
        let words =
            texts.show_older.replacen("{}", &some.to_string(), 1).replacen("{}", &older.to_string(), 1);
        let show = Button::new(&words).kind(Kind::Outline).size(Size::Sm);
        show.build(look, |app: &mut App| app.pulls.further += 1).key("older").w_full()
    });
    let less = (app.pulls.further > 0).then(|| {
        let less = Button::new(texts.show_recent_only).kind(Kind::Ghost).size(Size::Sm);
        less.build(look, |app: &mut App| app.pulls.further = 0).key("less").w_full()
    });
    (show.is_some() || less.is_some())
        .then(|| col().key("older-ones").w_full().gap(4.0).children(show).children(less))
}

/// What stands there without anything to list.
pub fn nothing(glyph: &'static Icon, said: &str, look: &Look) -> El {
    let muted = look.theme.t.muted_foreground;
    col()
        .key("nothing")
        .w_full()
        .py(64.0)
        .gap(8.0)
        .items_center()
        .child(icon(glyph, 20.0).color(muted).a11y_hidden())
        .child(small(said.to_owned(), muted))
}
